//! Shared harness of the emitter tests: a command script is run against the Rust emitter and against the original C
//! library (a small driver, `emitter_driver.c`, compiled with gcc), and the per-command results and the output bytes
//! are compared. (Superseded by the `yaml-oracle` crate once that is merged; the driver needs only gcc.)
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use yaml::*;

#[derive(Clone, Debug)]
pub struct NodeSpec {
    pub kind: char, // 'S' 'Q' 'M'
    pub tag: Option<String>,
    pub value: String,
    pub style: i32,
    pub items: Vec<i32>,        // sequence items
    pub pairs: Vec<(i32, i32)>, // mapping pairs
}

#[derive(Clone, Debug, Default)]
pub struct DocSpec {
    pub vd: Option<(i32, i32)>,
    pub tds: Vec<(String, String)>,
    pub start_implicit: bool,
    pub end_implicit: bool,
    pub nodes: Vec<NodeSpec>,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Ev(Event),
    NoEvent,
    Open,
    Close,
    Flush,
    Dump(DocSpec),
}

#[derive(Clone, Debug)]
pub struct Opts {
    pub canonical: bool,
    pub unicode: bool,
    pub width: Option<i32>,
    pub indent: Option<i32>,
    pub brk: Option<Break>,
    pub enc: Option<Encoding>,
    pub limit: usize,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            canonical: false,
            unicode: false,
            width: None,
            indent: None,
            brk: None,
            enc: None,
            limit: 1 << 22,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub ok: bool,
    pub kind: i32,
    pub problem: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub steps: Vec<Step>,
    pub out: Vec<u8>,
}

// ---------------------------------------------------------------------------------------------------------------
// Rust side
// ---------------------------------------------------------------------------------------------------------------

pub fn build_document(spec: &DocSpec) -> Document {
    let tds: Vec<TagDirective> = spec
        .tds
        .iter()
        .map(|(h, p)| TagDirective {
            handle: h.clone(),
            prefix: p.as_bytes().to_vec(),
        })
        .collect();
    let mut doc = Document::new(
        spec.vd
            .map(|(major, minor)| VersionDirective { major, minor }),
        &tds,
        spec.start_implicit,
        spec.end_implicit,
    );
    for (i, n) in spec.nodes.iter().enumerate() {
        let id = match n.kind {
            'S' => doc.add_scalar(n.tag.as_deref(), &n.value, scalar_style(n.style)),
            'Q' => doc.add_sequence(n.tag.as_deref(), seq_style(n.style)),
            _ => doc.add_mapping(n.tag.as_deref(), map_style(n.style)),
        };
        assert_eq!(id as usize, i + 1);
    }
    for (i, n) in spec.nodes.iter().enumerate() {
        let id = i as i32 + 1;
        for &it in &n.items {
            doc.append_sequence_item(id, it);
        }
        for &(k, v) in &n.pairs {
            doc.append_mapping_pair(id, k, v);
        }
    }
    doc
}

pub fn scalar_style(i: i32) -> ScalarStyle {
    [
        ScalarStyle::Any,
        ScalarStyle::Plain,
        ScalarStyle::SingleQuoted,
        ScalarStyle::DoubleQuoted,
        ScalarStyle::Literal,
        ScalarStyle::Folded,
    ][i as usize]
}
pub fn seq_style(i: i32) -> SequenceStyle {
    [
        SequenceStyle::Any,
        SequenceStyle::Block,
        SequenceStyle::Flow,
    ][i as usize]
}
pub fn map_style(i: i32) -> MappingStyle {
    [MappingStyle::Any, MappingStyle::Block, MappingStyle::Flow][i as usize]
}

pub fn run_rust(opts: &Opts, cmds: &[Cmd]) -> Outcome {
    let mut e = Emitter::new();
    e.set_output_string(opts.limit);
    if let Some(enc) = opts.enc {
        e.set_encoding(enc);
    }
    e.set_canonical(opts.canonical);
    e.set_unicode(opts.unicode);
    if let Some(w) = opts.width {
        e.set_width(w);
    }
    if let Some(i) = opts.indent {
        e.set_indent(i);
    }
    if let Some(b) = opts.brk {
        e.set_break(b);
    }
    let mut steps = Vec::new();
    for c in cmds {
        let r = match c {
            Cmd::Ev(ev) => e.emit(ev.clone()),
            Cmd::NoEvent => e.emit(Event::default()),
            Cmd::Open => e.open(),
            Cmd::Close => e.close(),
            Cmd::Flush => e.flush(),
            Cmd::Dump(d) => e.dump(build_document(d)),
        };
        let err = e.error();
        steps.push(Step {
            ok: r.is_ok(),
            kind: err.kind as i32,
            problem: err.problem.map(|p| p.as_bytes().to_vec()),
        });
    }
    Outcome {
        steps,
        out: e.output_string().to_vec(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// C side
// ---------------------------------------------------------------------------------------------------------------

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2 + 1);
    s.push('x');
    for c in b {
        s.push_str(&format!("{:02x}", c));
    }
    s
}

fn opt_hex(b: Option<&[u8]>) -> String {
    match b {
        None => "-".to_string(),
        Some(b) => hex(b),
    }
}

fn fl(b: bool) -> i32 {
    b as i32
}

pub fn serialize_case(opts: &Opts, cmds: &[Cmd], out: &mut String) {
    use std::fmt::Write as _;
    let _ = write!(
        out,
        "{} {} {} {} {} {} {} {} {} {} {}\n{}\n",
        fl(opts.canonical),
        fl(opts.unicode),
        fl(opts.width.is_some()),
        opts.width.unwrap_or(0),
        fl(opts.indent.is_some()),
        opts.indent.unwrap_or(0),
        fl(opts.brk.is_some()),
        opts.brk.map_or(0, |b| b as i32),
        fl(opts.enc.is_some()),
        opts.enc.map_or(0, |b| b as i32),
        opts.limit,
        cmds.len()
    );
    for c in cmds {
        match c {
            Cmd::Open => out.push_str("OPEN\n"),
            Cmd::Close => out.push_str("CLOSE\n"),
            Cmd::Flush => out.push_str("FLUSH\n"),
            Cmd::NoEvent => out.push_str("NOEV\n"),
            Cmd::Dump(d) => {
                let _ = write!(
                    out,
                    "DOC {} {} {} {} {} {}",
                    fl(d.vd.is_some()),
                    d.vd.map_or(0, |v| v.0),
                    d.vd.map_or(0, |v| v.1),
                    fl(d.start_implicit),
                    fl(d.end_implicit),
                    d.tds.len()
                );
                for (h, p) in &d.tds {
                    let _ = write!(out, " {} {}", hex(h.as_bytes()), hex(p.as_bytes()));
                }
                let _ = writeln!(out, " {}", d.nodes.len());
                for n in &d.nodes {
                    let tag = opt_hex(n.tag.as_ref().map(|t| t.as_bytes()));
                    match n.kind {
                        'S' => {
                            let _ =
                                writeln!(out, "S {} {} {}", tag, hex(n.value.as_bytes()), n.style);
                        }
                        'Q' => {
                            let _ = write!(out, "Q {} {} {}", tag, n.style, n.items.len());
                            for i in &n.items {
                                let _ = write!(out, " {}", i);
                            }
                            out.push('\n');
                        }
                        _ => {
                            let _ = write!(out, "M {} {} {}", tag, n.style, n.pairs.len());
                            for (k, v) in &n.pairs {
                                let _ = write!(out, " {} {}", k, v);
                            }
                            out.push('\n');
                        }
                    }
                }
            }
            Cmd::Ev(ev) => match &ev.data {
                EventData::None => out.push_str("NOEV\n"),
                EventData::StreamStart { encoding } => {
                    let _ = writeln!(out, "SS {}", *encoding as i32);
                }
                EventData::StreamEnd => out.push_str("SE\n"),
                EventData::DocumentStart {
                    version_directive,
                    tag_directives,
                    implicit,
                } => {
                    let _ = write!(
                        out,
                        "DS {} {} {} {} {}",
                        fl(version_directive.is_some()),
                        version_directive.map_or(0, |v| v.major),
                        version_directive.map_or(0, |v| v.minor),
                        fl(*implicit),
                        tag_directives.len()
                    );
                    for td in tag_directives {
                        let _ = write!(out, " {} {}", hex(td.handle.as_bytes()), hex(&td.prefix));
                    }
                    out.push('\n');
                }
                EventData::DocumentEnd { implicit } => {
                    let _ = writeln!(out, "DE {}", fl(*implicit));
                }
                EventData::Alias { anchor } => {
                    let _ = writeln!(out, "AL {}", hex(anchor.as_bytes()));
                }
                EventData::Scalar {
                    anchor,
                    tag,
                    value,
                    plain_implicit,
                    quoted_implicit,
                    style,
                } => {
                    let _ = writeln!(
                        out,
                        "SC {} {} {} {} {} {}",
                        opt_hex(anchor.as_ref().map(|a| a.as_bytes())),
                        opt_hex(tag.as_deref()),
                        hex(value.as_bytes()),
                        fl(*plain_implicit),
                        fl(*quoted_implicit),
                        *style as i32
                    );
                }
                EventData::SequenceStart {
                    anchor,
                    tag,
                    implicit,
                    style,
                } => {
                    let _ = writeln!(
                        out,
                        "SQ {} {} {} {}",
                        opt_hex(anchor.as_ref().map(|a| a.as_bytes())),
                        opt_hex(tag.as_deref()),
                        fl(*implicit),
                        *style as i32
                    );
                }
                EventData::SequenceEnd => out.push_str("SQE\n"),
                EventData::MappingStart {
                    anchor,
                    tag,
                    implicit,
                    style,
                } => {
                    let _ = writeln!(
                        out,
                        "MP {} {} {} {}",
                        opt_hex(anchor.as_ref().map(|a| a.as_bytes())),
                        opt_hex(tag.as_deref()),
                        fl(*implicit),
                        *style as i32
                    );
                }
                EventData::MappingEnd => out.push_str("MPE\n"),
            },
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Compile the C driver once (gcc against the original sources in `oracle/libyaml`).
pub fn driver_path() -> PathBuf {
    use std::sync::OnceLock;
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| {
        let root = workspace_root();
        let o = root.join("oracle/libyaml");
        let dir = root.join("target/cdriver");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("driver");
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/emitter_driver.c");
        let up_to_date = exe.exists()
            && std::fs::metadata(&exe).unwrap().modified().unwrap()
                >= std::fs::metadata(&src).unwrap().modified().unwrap();
        if !up_to_date {
            let tmp = dir.join(format!("driver.{}", std::process::id()));
            let mut cmd = Command::new("gcc");
            cmd.args([
                "-O1",
                "-DYAML_VERSION_MAJOR=0",
                "-DYAML_VERSION_MINOR=2",
                "-DYAML_VERSION_PATCH=5",
            ])
            .arg("-DYAML_VERSION_STRING=\"0.2.5\"")
            .arg("-DYAML_DECLARE_STATIC")
            .arg(format!("-I{}", o.join("include").display()))
            .arg(format!("-I{}", o.join("src").display()))
            .arg(&src);
            for f in [
                "api", "dumper", "emitter", "loader", "parser", "reader", "scanner", "writer",
            ] {
                cmd.arg(o.join(format!("src/{}.c", f)));
            }
            cmd.arg("-o").arg(&tmp);
            let st = cmd.status().expect("gcc");
            assert!(st.success(), "gcc failed");
            std::fs::rename(&tmp, &exe).unwrap();
        }
        exe
    })
    .clone()
}

fn unhex(s: &str) -> Vec<u8> {
    let s = &s[1..];
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Run many cases through one C driver process. `None` for a case whose events the C constructors reject.
pub fn run_c_batch(cases: &[(Opts, Vec<Cmd>)]) -> Vec<Option<Outcome>> {
    let mut input = String::new();
    for (o, c) in cases {
        serialize_case(o, c, &mut input);
    }
    let t0 = std::time::Instant::now();
    let input_copy = if std::env::var("EMITTER_SLOW_DIR").is_ok() {
        input.clone()
    } else {
        String::new()
    };
    let mut child = Command::new(driver_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn driver");
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut text = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    writer.join().unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "driver failed: {:?}", status);
    if let Ok(dir) = std::env::var("EMITTER_SLOW_DIR") {
        if t0.elapsed().as_secs() >= 3 {
            static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = std::fs::write(format!("{}/slow_{}.txt", dir, n), &input_copy);
        }
    }

    let mut results = Vec::new();
    let mut steps = Vec::new();
    let mut initfail = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "R" => {
                if f[2] == "INITFAIL" {
                    initfail = true;
                } else if f[2] == "DEAD" {
                    // The driver stopped running commands here (see emitter_driver.c); compare only up to this point.
                    steps.push(Step {
                        ok: true,
                        kind: -1,
                        problem: None,
                    });
                } else {
                    steps.push(Step {
                        ok: f[2] != "0",
                        kind: f[3].parse().unwrap(),
                        problem: if f[4] == "-" { None } else { Some(unhex(f[4])) },
                    });
                }
            }
            "OUT" => {
                let out = unhex(f[1]);
                results.push(if initfail {
                    None
                } else {
                    Some(Outcome {
                        steps: std::mem::take(&mut steps),
                        out,
                    })
                });
                steps.clear();
                initfail = false;
            }
            _ => {}
        }
    }
    assert_eq!(results.len(), cases.len(), "driver output truncated");
    results
}

pub struct Report {
    pub compared: usize,
    pub skipped: usize,
    pub mismatches: usize,
    pub examples: Vec<String>,
}

/// Compare Rust and C over all cases (C batches run on several threads).
pub fn compare_cases(cases: Vec<(Opts, Vec<Cmd>)>) -> Report {
    let n = cases.len();
    let chunk = 2000;
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(16);
    let cases = std::sync::Arc::new(cases);
    let next = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let report = std::sync::Arc::new(std::sync::Mutex::new(Report {
        compared: 0,
        skipped: 0,
        mismatches: 0,
        examples: vec![],
    }));
    let mut hs = vec![];
    for _ in 0..threads {
        let cases = cases.clone();
        let next = next.clone();
        let report = report.clone();
        hs.push(std::thread::spawn(move || loop {
            let start = next.fetch_add(chunk, std::sync::atomic::Ordering::SeqCst);
            if start >= n {
                break;
            }
            let end = (start + chunk).min(n);
            let slice = &cases[start..end];
            let c = run_c_batch(slice);
            let mut local = Report {
                compared: 0,
                skipped: 0,
                mismatches: 0,
                examples: vec![],
            };
            for ((o, cmds), cres) in slice.iter().zip(c) {
                let Some(mut cres) = cres else {
                    local.skipped += 1;
                    continue;
                };
                // Run the Rust side on a big stack-free path; catch panics as mismatches.
                let dead = cres.steps.iter().position(|s| s.kind == -1);
                let r = std::panic::catch_unwind(|| run_rust(o, cmds));
                let r = r.map(|mut rr| {
                    if let Some(k) = dead {
                        rr.steps.truncate(k);
                    }
                    rr
                });
                if let Some(k) = dead {
                    cres.steps.truncate(k);
                }
                local.compared += 1;
                match r {
                    Ok(rr) if rr == cres => {}
                    Ok(rr) => {
                        local.mismatches += 1;
                        if local.examples.len() < 3 {
                            local.examples.push(describe(o, cmds, &cres, &rr));
                        }
                    }
                    Err(_) => {
                        local.mismatches += 1;
                        if local.examples.len() < 3 {
                            local
                                .examples
                                .push(format!("PANIC opts={:?} cmds={:?}", o, cmds));
                        }
                    }
                }
            }
            let mut r = report.lock().unwrap();
            r.compared += local.compared;
            r.skipped += local.skipped;
            r.mismatches += local.mismatches;
            for e in local.examples {
                if r.examples.len() < 5 {
                    r.examples.push(e);
                }
            }
        }));
    }
    for h in hs {
        h.join().unwrap();
    }
    std::sync::Arc::try_unwrap(report)
        .ok()
        .unwrap()
        .into_inner()
        .unwrap()
}

fn describe(o: &Opts, cmds: &[Cmd], c: &Outcome, r: &Outcome) -> String {
    let show = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    let mut s = format!("MISMATCH opts={:?}\ncmds={:?}\n", o, cmds);
    s += &format!("C   out={:?}\nRust out={:?}\n", show(&c.out), show(&r.out));
    for (i, (a, b)) in c.steps.iter().zip(&r.steps).enumerate() {
        if a != b {
            s += &format!("step {}: C {:?}  Rust {:?}\n", i, a, b);
            break;
        }
    }
    s
}

// ---------------------------------------------------------------------------------------------------------------
// Event builders
// ---------------------------------------------------------------------------------------------------------------

pub fn ev(data: EventData) -> Cmd {
    Cmd::Ev(Event {
        data,
        start_mark: Mark::default(),
        end_mark: Mark::default(),
    })
}
pub fn ss(enc: Encoding) -> Cmd {
    ev(EventData::StreamStart { encoding: enc })
}
pub fn se() -> Cmd {
    ev(EventData::StreamEnd)
}
pub fn ds(implicit: bool) -> Cmd {
    ev(EventData::DocumentStart {
        version_directive: None,
        tag_directives: vec![],
        implicit,
    })
}
pub fn ds_full(vd: Option<(i32, i32)>, tds: &[(&str, &str)], implicit: bool) -> Cmd {
    ev(EventData::DocumentStart {
        version_directive: vd.map(|(major, minor)| VersionDirective { major, minor }),
        tag_directives: tds
            .iter()
            .map(|(h, p)| TagDirective {
                handle: h.to_string(),
                prefix: p.as_bytes().to_vec(),
            })
            .collect(),
        implicit,
    })
}
pub fn de(implicit: bool) -> Cmd {
    ev(EventData::DocumentEnd { implicit })
}
pub fn alias(a: &str) -> Cmd {
    ev(EventData::Alias {
        anchor: a.to_string(),
    })
}
pub fn scalar(v: &str, style: ScalarStyle) -> Cmd {
    scalar_full(None, None, v, true, true, style)
}
pub fn scalar_full(
    anchor: Option<&str>,
    tag: Option<&str>,
    v: &str,
    pi: bool,
    qi: bool,
    style: ScalarStyle,
) -> Cmd {
    ev(EventData::Scalar {
        anchor: anchor.map(str::to_string),
        tag: tag.map(|t| t.as_bytes().to_vec()),
        value: v.to_string(),
        plain_implicit: pi,
        quoted_implicit: qi,
        style,
    })
}
pub fn seq(style: SequenceStyle) -> Cmd {
    seq_full(None, None, true, style)
}
pub fn seq_full(
    anchor: Option<&str>,
    tag: Option<&str>,
    implicit: bool,
    style: SequenceStyle,
) -> Cmd {
    ev(EventData::SequenceStart {
        anchor: anchor.map(str::to_string),
        tag: tag.map(|t| t.as_bytes().to_vec()),
        implicit,
        style,
    })
}
pub fn seq_end() -> Cmd {
    ev(EventData::SequenceEnd)
}
pub fn map(style: MappingStyle) -> Cmd {
    map_full(None, None, true, style)
}
pub fn map_full(
    anchor: Option<&str>,
    tag: Option<&str>,
    implicit: bool,
    style: MappingStyle,
) -> Cmd {
    ev(EventData::MappingStart {
        anchor: anchor.map(str::to_string),
        tag: tag.map(|t| t.as_bytes().to_vec()),
        implicit,
        style,
    })
}
pub fn map_end() -> Cmd {
    ev(EventData::MappingEnd)
}

/// The option grid of the brief: canonical x unicode x width x indent x break x encoding.
const GRID_ENCS: [Option<Encoding>; 5] = [
    None,
    Some(Encoding::Any),
    Some(Encoding::Utf8),
    Some(Encoding::Utf16Le),
    Some(Encoding::Utf16Be),
];
const GRID_WIDTHS: [Option<i32>; 9] = [
    None,
    Some(-1),
    Some(0),
    Some(1),
    Some(2),
    Some(5),
    Some(20),
    Some(40),
    Some(80),
];
const GRID_INDENTS: [Option<i32>; 8] = [
    None,
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(5),
    Some(9),
    Some(10),
];
const GRID_BREAKS: [Option<Break>; 5] = [
    None,
    Some(Break::Any),
    Some(Break::Cr),
    Some(Break::Ln),
    Some(Break::CrLn),
];

/// The everyday option grid (288 sets): every canonical x unicode x width x indent combination, with the line break
/// and the encoding rotated through all 25 (break, encoding) pairs so each pair is paired with many width/indent
/// values. `option_grid_full` is the complete 7200-set product, used by a few small streams.
pub fn option_grid() -> Vec<Opts> {
    let mut v = Vec::new();
    let mut k = 0usize;
    for canonical in [false, true] {
        for unicode in [false, true] {
            for width in GRID_WIDTHS {
                for indent in GRID_INDENTS {
                    let brk = GRID_BREAKS[k % 5];
                    let enc = GRID_ENCS[(k / 5) % 5];
                    v.push(Opts {
                        canonical,
                        unicode,
                        width,
                        indent,
                        brk,
                        enc,
                        limit: 1 << 22,
                    });
                    k += 1;
                }
            }
        }
    }
    v
}

/// The complete product of all option values (7200 sets).
pub fn option_grid_full() -> Vec<Opts> {
    let mut v = Vec::new();
    for canonical in [false, true] {
        for unicode in [false, true] {
            for width in GRID_WIDTHS {
                for indent in GRID_INDENTS {
                    for brk in GRID_BREAKS {
                        for enc in GRID_ENCS {
                            v.push(Opts {
                                canonical,
                                unicode,
                                width,
                                indent,
                                brk,
                                enc,
                                limit: 1 << 22,
                            });
                        }
                    }
                }
            }
        }
    }
    v
}

pub fn testsuite_dir() -> PathBuf {
    workspace_root().join("third_party/yaml-test-suite")
}

/// Every `in.yaml` of the test suite (numbered sub-directories included), as (id, bytes).
pub fn suite_inputs() -> Vec<(String, Vec<u8>)> {
    let mut v = BTreeMap::new();
    let root = testsuite_dir();
    for entry in std::fs::read_dir(&root).unwrap() {
        let p = entry.unwrap().path();
        if !p.is_dir() {
            continue;
        }
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with('.') || name == "name" || name == "tags" {
            continue;
        }
        let f = p.join("in.yaml");
        if f.exists() {
            v.insert(name.clone(), std::fs::read(&f).unwrap());
        }
        for sub in std::fs::read_dir(&p).unwrap() {
            let sp = sub.unwrap().path();
            if sp.is_dir() {
                let f = sp.join("in.yaml");
                if f.exists() {
                    v.insert(
                        format!("{}/{}", name, sp.file_name().unwrap().to_string_lossy()),
                        std::fs::read(&f).unwrap(),
                    );
                }
            }
        }
    }
    v.into_iter().collect()
}

/// Event stream of a YAML input, from the Rust parser (events up to the first error or the end).
pub fn parse_events(input: &[u8]) -> Vec<Event> {
    let mut p = Parser::new();
    p.set_input_string(input);
    let mut evs = Vec::new();
    while let Ok(e) = p.parse() {
        if matches!(e.data, EventData::None) {
            break;
        }
        let end = matches!(e.data, EventData::StreamEnd);
        evs.push(e);
        if end {
            break;
        }
    }
    evs
}

/// Sampling stride for the big matrices: `n` normally, 1 (everything) when `EMITTER_FULL=1`.
pub fn stride(n: usize) -> usize {
    if std::env::var("EMITTER_FULL").is_ok_and(|v| v == "1") {
        1
    } else {
        n
    }
}

//! `cargo xtask upstream-tests [--quick]`: the libyaml test programs, three ways (original C, original C programs
//! linked to the Rust C-ABI library, Rust ports) over upstream's own test list, the yaml-test-suite runners and a
//! large corpus; every output compared byte for byte.

use crate::cbuild::{self, PROGRAMS};
use crate::corpus::{self, Rng};
use crate::proc::{self, Outcome, Status};
use crate::util::{root, run, Result};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const BLACKLIST_PARSER: &str = include_str!("../data/blacklist-libyaml-parser.txt");
const BLACKLIST_EMITTER: &str = include_str!("../data/blacklist-libyaml-emitter.txt");
const BLACKLIST_PARSER_ERROR: &str = include_str!("../data/blacklist-libyaml-parser-error.txt");

struct Impl {
    name: &'static str,
    dir: PathBuf,
}

struct Cfg {
    impls: Vec<Impl>,
    tmp: PathBuf,
    timeout: Duration,
    threads: usize,
}

fn run_impl(
    cfg: &Cfg,
    imp: &Impl,
    prog: &str,
    args: &[OsString],
    stdin: Option<&Path>,
    slot: usize,
) -> Outcome {
    let cwd = cfg.tmp.join(format!("t{slot}"));
    let _ = std::fs::create_dir_all(&cwd);
    proc::run(&imp.dir.join(prog), prog, args, stdin, &cwd, cfg.timeout)
}

fn run_all(
    cfg: &Cfg,
    prog: &str,
    args: &[OsString],
    stdin: Option<&Path>,
    slot: usize,
) -> Vec<Outcome> {
    cfg.impls
        .iter()
        .map(|i| run_impl(cfg, i, prog, args, stdin, slot))
        .collect()
}

/// Runs `f(slot, index, item)` over `items` on `threads` threads.
fn par_for<T: Sync, F: Fn(usize, usize, &T) + Sync>(items: &[T], threads: usize, f: F) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for slot in 0..threads.max(1) {
            let next = &next;
            let f = &f;
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                f(slot, i, &items[i]);
            });
        }
    });
}

fn show(b: &[u8]) -> String {
    let s: String = b
        .iter()
        .flat_map(|&c| std::ascii::escape_default(c))
        .map(|c| c as char)
        .collect();
    s
}

/// A description of the first difference between two outcomes, or `None` if they are identical.
fn first_diff(a: &Outcome, b: &Outcome) -> Option<String> {
    if a.status != b.status {
        return Some(format!(
            "status {} vs {}",
            a.status.describe(),
            b.status.describe()
        ));
    }
    for (what, x, y) in [
        ("stdout", &a.stdout, &b.stdout),
        ("stderr", &a.stderr, &b.stderr),
    ] {
        if x != y {
            let n = x.iter().zip(y.iter()).take_while(|(p, q)| p == q).count();
            let lo = n.saturating_sub(40);
            let hx = &x[lo..(n + 60).min(x.len())];
            let hy = &y[lo..(n + 60).min(y.len())];
            return Some(format!(
                "{what} differs at byte {n} (lengths {} vs {}):\n    ref: {}\n    got: {}",
                x.len(),
                y.len(),
                show(hx),
                show(hy)
            ));
        }
    }
    None
}

fn same(a: &Outcome, b: &Outcome) -> bool {
    a == b
}

// ---------------------------------------------------------------------------------------------------------------
// Section A: the library's own test list (test-version, test-reader).

fn section_library(cfg: &Cfg) -> bool {
    println!("== library tests (upstream TESTS = test-version test-reader)");
    let mut ok = true;
    for prog in ["test-version", "test-reader"] {
        let outs = run_all(cfg, prog, &[], None, 0);
        let mut line = format!("{prog}:");
        for (imp, o) in cfg.impls.iter().zip(&outs) {
            line += &format!(" {}={}", imp.name, o.status.describe());
            if o.status != Status::Exit(0) {
                ok = false;
            }
        }
        let mut identical = true;
        for (i, o) in outs.iter().enumerate().skip(1) {
            if let Some(d) = first_diff(&outs[0], o) {
                identical = false;
                println!(
                    "  {prog}: {} differs from {}: {d}",
                    cfg.impls[i].name, cfg.impls[0].name
                );
            }
        }
        ok &= identical;
        let lines = outs[0].stdout.iter().filter(|&&c| c == b'\n').count();
        println!(
            "{line}; output identical across {} implementations: {identical} ({lines} lines)",
            outs.len()
        );
    }
    ok
}

// ---------------------------------------------------------------------------------------------------------------
// Section B: the yaml-test-suite runners (upstream run-test-suite branch semantics).

struct SuiteCase {
    id: String,
    dir: PathBuf,
}

/// `ids=(data/*)` filtered by `grep '[0-9]'`, in `libyaml-*.t` order; a case without a top-level in.yaml is skipped by
/// the upstream runner, so only directories that have one count (numbered sub-cases are covered by the corpus).
fn suite_cases(suite: &Path) -> Vec<SuiteCase> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(suite) {
        for e in rd.filter_map(|e| e.ok()) {
            let id = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir()
                && id.chars().any(|c| c.is_ascii_digit())
                && e.path().join("in.yaml").exists()
            {
                v.push(SuiteCase { id, dir: e.path() });
            }
        }
    }
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

#[derive(Default, Clone)]
struct Tap {
    ok: usize,
    not_ok: usize,
    skipped: usize,
    failing: Vec<String>,
}

struct SuiteResult {
    // [impl][suite kind: parser, emitter, parser-error]
    tap: Vec<[Tap; 3]>,
    cross_total: usize,
    cross_diff: usize,
    first_diffs: Vec<String>,
    crashed: usize,
}

fn section_suite(cfg: &Cfg, label: &str, suite: &Path) -> (SuiteResult, bool) {
    let cases = suite_cases(suite);
    println!(
        "== yaml-test-suite [{label}] {} ({} cases with in.yaml)",
        suite.display(),
        cases.len()
    );
    let res = Mutex::new(SuiteResult {
        tap: cfg.impls.iter().map(|_| Default::default()).collect(),
        cross_total: 0,
        cross_diff: 0,
        first_diffs: vec![],
        crashed: 0,
    });
    par_for(&cases, cfg.threads, |slot, _i, case| {
        let in_yaml = case.dir.join("in.yaml");
        let test_event = case.dir.join("test.event");
        let has_error = case.dir.join("error").exists();
        let parser_outs = run_all(
            cfg,
            "run-parser-test-suite",
            &[in_yaml.clone().into()],
            None,
            slot,
        );
        let emit_outs = if test_event.exists() {
            Some(run_all(
                cfg,
                "run-emitter-test-suite",
                &[test_event.clone().into()],
                None,
                slot,
            ))
        } else {
            None
        };
        let want_event = std::fs::read(&test_event).ok();
        let want_yaml = std::fs::read(case.dir.join("out.yaml"))
            .or_else(|_| std::fs::read(&in_yaml))
            .ok();
        let listed = |bl: &str| bl.contains(&case.id);
        let mut r = res.lock().unwrap();
        // Cross-implementation comparison of every case, blacklisted or not.
        let mut sets: Vec<(&str, &Vec<Outcome>)> = vec![("run-parser-test-suite", &parser_outs)];
        if let Some(e) = &emit_outs {
            sets.push(("run-emitter-test-suite", e));
        }
        for (prog, outs) in sets {
            r.cross_total += 1;
            for o in outs.iter() {
                if o.crashed() {
                    r.crashed += 1;
                }
            }
            for (k, o) in outs.iter().enumerate().skip(1) {
                if let Some(d) = first_diff(&outs[0], o) {
                    r.cross_diff += 1;
                    if r.first_diffs.len() < 5 {
                        r.first_diffs.push(format!(
                            "{prog} case {}: {} vs {}: {d}",
                            case.id, cfg.impls[k].name, cfg.impls[0].name
                        ));
                    }
                    break;
                }
            }
        }
        for k in 0..cfg.impls.len() {
            let p = &parser_outs[k];
            // libyaml-parser.t
            let t = &mut r.tap[k][0];
            if listed(BLACKLIST_PARSER) || has_error {
                t.skipped += 1;
            } else if want_event.as_deref() == Some(&p.stdout[..]) {
                t.ok += 1;
            } else {
                t.not_ok += 1;
                t.failing.push(case.id.clone());
            }
            // libyaml-emitter.t
            let t = &mut r.tap[k][1];
            if listed(BLACKLIST_EMITTER) || has_error {
                t.skipped += 1;
            } else {
                match &emit_outs {
                    Some(e) if want_yaml.as_deref() == Some(&e[k].stdout[..]) => t.ok += 1,
                    _ => {
                        t.not_ok += 1;
                        t.failing.push(case.id.clone());
                    }
                }
            }
            // libyaml-parser-error.t
            let t = &mut r.tap[k][2];
            if listed(BLACKLIST_PARSER_ERROR) || !has_error {
                t.skipped += 1;
            } else if p.status != Status::Exit(0) {
                t.ok += 1;
            } else {
                t.not_ok += 1;
                t.failing.push(case.id.clone());
            }
        }
    });
    let r = res.into_inner().unwrap();
    let mut pass = r.cross_diff == 0 && r.crashed == 0;
    for (kind, name) in ["libyaml-parser", "libyaml-emitter", "libyaml-parser-error"]
        .iter()
        .enumerate()
    {
        for (k, imp) in cfg.impls.iter().enumerate() {
            let t = &r.tap[k][kind];
            let fl = if t.failing.is_empty() {
                String::new()
            } else {
                format!(
                    "  failing: {}",
                    t.failing
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            };
            println!(
                "  {name:<21} {:<6} ok {:>3}  not ok {:>3}  skipped {:>3}{fl}",
                imp.name, t.ok, t.not_ok, t.skipped
            );
            if label == "pinned" && t.not_ok > 0 {
                pass = false;
            }
        }
    }
    println!(
        "  cross-check (all cases incl. blacklisted and error cases, stdout+stderr+status): {} comparisons, {} differ, {} crashed",
        r.cross_total, r.cross_diff, r.crashed
    );
    for d in &r.first_diffs {
        println!("  DIFF {d}");
    }
    (r, pass)
}

// ---------------------------------------------------------------------------------------------------------------
// Section C: the corpus.

struct Job {
    prog: &'static str,
    args: Vec<OsString>,
    stdin: Option<PathBuf>,
    label: String,
}

#[derive(Default)]
struct Stats {
    runs: usize,
    identical: usize,
    different: usize,
    aborts: usize,
    crashed: usize,
    diffs: Vec<String>,
}

fn os(s: &str) -> OsString {
    OsString::from(s)
}

fn read(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap_or_default()
}

fn opt_sets() -> Vec<Vec<&'static str>> {
    vec![vec![], vec!["-c"], vec!["-u"], vec!["-c", "-u"]]
}

fn yaml_jobs(path: &Path, jobs: &mut Vec<Job>) {
    let p: OsString = path.into();
    let label = path.display().to_string();
    for prog in ["run-scanner", "run-parser", "run-loader"] {
        jobs.push(Job {
            prog,
            args: vec![p.clone()],
            stdin: None,
            label: label.clone(),
        });
    }
    for prog in ["run-emitter", "run-dumper"] {
        for o in opt_sets() {
            let mut args: Vec<OsString> = o.iter().map(|s| os(s)).collect();
            args.push(p.clone());
            jobs.push(Job {
                prog,
                args,
                stdin: None,
                label: label.clone(),
            });
        }
    }
    for flow in [None, Some("on"), Some("off"), Some("keep")] {
        let mut args: Vec<OsString> = vec![];
        if let Some(f) = flow {
            args.push(os("--flow"));
            args.push(os(f));
        }
        args.push(p.clone());
        jobs.push(Job {
            prog: "run-parser-test-suite",
            args,
            stdin: None,
            label: label.clone(),
        });
    }
    jobs.push(Job {
        prog: "run-parser-test-suite",
        args: vec![os("--flow"), os("keep")],
        stdin: Some(path.to_path_buf()),
        label: format!("{label} (stdin)"),
    });
    for prog in [
        "example-reformatter",
        "example-reformatter-alt",
        "example-deconstructor",
        "example-deconstructor-alt",
    ] {
        for o in opt_sets() {
            jobs.push(Job {
                prog,
                args: o.iter().map(|s| os(s)).collect(),
                stdin: Some(path.to_path_buf()),
                label: format!("{label} (stdin)"),
            });
        }
    }
}

fn event_jobs(path: &Path, jobs: &mut Vec<Job>) {
    let p: OsString = path.into();
    let label = path.display().to_string();
    let sets: Vec<Vec<&str>> = vec![
        vec![],
        vec!["--flow", "on"],
        vec!["--flow", "off"],
        vec!["--flow", "keep"],
        vec!["--directive", "1.1"],
        vec!["--directive", "1.2", "--flow", "keep"],
    ];
    for o in sets {
        let mut args: Vec<OsString> = o.iter().map(|s| os(s)).collect();
        args.push(p.clone());
        jobs.push(Job {
            prog: "run-emitter-test-suite",
            args,
            stdin: None,
            label: label.clone(),
        });
    }
    jobs.push(Job {
        prog: "run-emitter-test-suite",
        args: vec![os("--flow"), os("keep")],
        stdin: Some(path.to_path_buf()),
        label: format!("{label} (stdin)"),
    });
}

/// Argument-handling cases without input files.
fn cli_jobs(jobs: &mut Vec<Job>, some_yaml: &Path, some_event: &Path) {
    let y: OsString = some_yaml.into();
    let e: OsString = some_event.into();
    let none = |prog: &'static str, args: Vec<OsString>, jobs: &mut Vec<Job>| {
        jobs.push(Job {
            prog,
            args: args.clone(),
            stdin: None,
            label: format!("cli {args:?}"),
        });
        jobs.push(Job {
            prog,
            args: args.clone(),
            stdin: Some(some_yaml.to_path_buf()),
            label: format!("cli {args:?} (stdin yaml)"),
        });
    };
    for prog in ["run-scanner", "run-parser", "run-loader"] {
        none(prog, vec![], jobs);
        none(prog, vec![y.clone(), y.clone()], jobs);
        none(prog, vec![os("/nonexistent/file.yaml")], jobs);
        none(prog, vec![os("/")], jobs);
    }
    for prog in ["run-emitter", "run-dumper"] {
        none(prog, vec![], jobs);
        none(prog, vec![os("-c")], jobs);
        none(prog, vec![os("-x"), y.clone()], jobs);
        none(prog, vec![os("-"), y.clone()], jobs);
        none(prog, vec![y.clone(), y.clone()], jobs);
        none(prog, vec![os("/nonexistent/file.yaml")], jobs);
        none(prog, vec![os("/")], jobs);
    }
    for prog in ["run-parser-test-suite", "run-emitter-test-suite"] {
        let f = if prog == "run-parser-test-suite" {
            y.clone()
        } else {
            e.clone()
        };
        for args in [
            vec![],
            vec![os("-h")],
            vec![os("--help")],
            vec![os("--flow")],
            vec![os("--flow"), os("bogus"), f.clone()],
            vec![os("--flow"), os("keeping"), f.clone()],
            vec![f.clone(), f.clone()],
            vec![os("/nonexistent/file")],
            vec![os("/")],
            vec![os("--directive")],
            vec![os("--directive"), os("1.3"), f.clone()],
            vec![os("--directive"), os("1.1"), f.clone()],
        ] {
            none(prog, args, jobs);
        }
    }
    for prog in [
        "example-reformatter",
        "example-reformatter-alt",
        "example-deconstructor",
        "example-deconstructor-alt",
    ] {
        for args in [
            vec![os("-h")],
            vec![os("--help")],
            vec![os("--canonical"), os("--unicode")],
            vec![os("-x")],
            vec![os("-c"), os("extra")],
        ] {
            none(prog, args, jobs);
        }
    }
}

fn dedupe_by_content(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    paths.into_iter().filter(|p| seen.insert(read(p))).collect()
}

fn section_corpus(cfg: &Cfg, quick: bool, mutants: Option<usize>, seed: u64) -> Result<bool> {
    let root = root();
    let work = root.join("target/upstream-tests");
    for d in ["mutants", "events", "diffs"] {
        let _ = std::fs::remove_dir_all(work.join(d));
        std::fs::create_dir_all(work.join(d)).map_err(|e| e.to_string())?;
    }
    let n_mut = mutants.unwrap_or(if quick { 200 } else { 2000 });

    // Base inputs.
    let mut yaml: Vec<PathBuf> = Vec::new();
    let mut events: Vec<PathBuf> = Vec::new();
    for suite in [
        "third_party/yaml-test-suite",
        "third_party/yaml-test-suite-pinned",
    ] {
        let d = root.join(suite);
        yaml.extend(corpus::find_named(&d, "in.yaml"));
        events.extend(corpus::find_named(&d, "test.event"));
    }
    let lib = root.join("oracle/libyaml");
    yaml.extend(corpus::list_files(&lib.join("examples")));
    yaml.extend(corpus::list_files(&lib.join("regression-inputs")));
    let yaml = dedupe_by_content(yaml);
    let mut events = dedupe_by_content(events);
    println!(
        "== corpus: {} yaml inputs (suite + examples + regression-inputs), {} event files, {n_mut} yaml mutants, seed {seed:#x}",
        yaml.len(),
        events.len()
    );

    // Mutants of the yaml inputs.
    let mut rng = Rng(seed);
    let bases: Vec<Vec<u8>> = yaml.iter().map(|p| read(p)).collect();
    let mut mutant_paths = Vec::new();
    for i in 0..n_mut {
        let b = &bases[rng.below(bases.len())];
        let m = corpus::mutate(b, &mut rng);
        let p = work.join(format!("mutants/m{i:05}.yaml"));
        std::fs::write(&p, m).map_err(|e| e.to_string())?;
        mutant_paths.push(p);
    }
    let mut all_yaml = yaml.clone();
    all_yaml.extend(mutant_paths);

    // Event files derived from the yaml inputs by the original C parser.
    let ref_impl = &cfg.impls[0];
    let derived: Mutex<Vec<(usize, Vec<u8>)>> = Mutex::new(vec![]);
    par_for(&all_yaml, cfg.threads, |slot, i, p| {
        let o = run_impl(
            cfg,
            ref_impl,
            "run-parser-test-suite",
            &[os("--flow"), os("keep"), p.clone().into()],
            None,
            slot,
        );
        if o.status == Status::Exit(0) && !o.stdout.is_empty() {
            derived.lock().unwrap().push((i, o.stdout));
        }
    });
    let mut derived = derived.into_inner().unwrap();
    derived.sort_by_key(|d| d.0);
    for (i, bytes) in &derived {
        let p = work.join(format!("events/d{i:05}.event"));
        std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        events.push(p);
    }

    // Line-level mutants of event files.
    let pool: Vec<Vec<u8>> = events
        .iter()
        .take(400)
        .flat_map(|p| {
            read(p)
                .split_inclusive(|&c| c == b'\n')
                .map(|l| l.to_vec())
                .collect::<Vec<_>>()
        })
        .collect();
    let ev_bases: Vec<Vec<u8>> = events.iter().map(|p| read(p)).collect();
    let n_ev_mut = n_mut / 2;
    let mut skipped_ub = 0;
    let mut produced = 0;
    let mut tries = 0;
    while produced < n_ev_mut && tries < n_ev_mut * 4 {
        tries += 1;
        let b = &ev_bases[rng.below(ev_bases.len())];
        let m = corpus::mutate_events(b, &pool, &mut rng);
        let p = work.join(format!("events/e{produced:05}.event"));
        std::fs::write(&p, &m).map_err(|e| e.to_string())?;
        // The C program has undefined behaviour (memcpy with a negative size) on some lines; skip those mutants.
        let o = run_impl(
            cfg,
            ref_impl,
            "run-emitter-test-suite",
            &[p.clone().into()],
            None,
            0,
        );
        if o.status == Status::Signal(11) || o.status == Status::Signal(7) {
            skipped_ub += 1;
            continue;
        }
        events.push(p);
        produced += 1;
    }
    println!(
        "   {} event files in total ({} line-level mutants, {skipped_ub} skipped: C undefined behaviour)",
        events.len(),
        produced
    );

    // Jobs.
    let mut jobs: Vec<Job> = Vec::new();
    for p in &all_yaml {
        yaml_jobs(p, &mut jobs);
    }
    for p in &events {
        event_jobs(p, &mut jobs);
    }
    cli_jobs(&mut jobs, &yaml[0], &events[0]);
    println!(
        "   {} jobs x {} implementations",
        jobs.len(),
        cfg.impls.len()
    );

    let stats: Mutex<BTreeMap<&'static str, Stats>> = Mutex::new(BTreeMap::new());
    let diff_files = AtomicUsize::new(0);
    par_for(&jobs, cfg.threads, |slot, _i, job| {
        let outs = run_all(cfg, job.prog, &job.args, job.stdin.as_deref(), slot);
        let mut problems: Vec<String> = Vec::new();
        for (k, o) in outs.iter().enumerate() {
            if o.crashed() {
                problems.push(format!(
                    "{} CRASHED: {}",
                    cfg.impls[k].name,
                    o.status.describe()
                ));
            }
            if k > 0 && !same(&outs[0], o) {
                problems.push(format!(
                    "{} differs from {}: {}",
                    cfg.impls[k].name,
                    cfg.impls[0].name,
                    first_diff(&outs[0], o).unwrap_or_default()
                ));
            }
        }
        let mut st = stats.lock().unwrap();
        let s = st.entry(job.prog).or_default();
        s.runs += 1;
        if outs[0].aborted() {
            s.aborts += 1;
        }
        if outs.iter().any(|o| o.crashed()) {
            s.crashed += 1;
        }
        if outs.iter().skip(1).all(|o| same(&outs[0], o)) {
            s.identical += 1;
        } else {
            s.different += 1;
        }
        if !problems.is_empty() {
            let text = format!(
                "{} {:?} stdin={:?} [{}]\n  {}\n",
                job.prog,
                job.args,
                job.stdin,
                job.label,
                problems.join("\n  ")
            );
            if s.diffs.len() < 3 {
                s.diffs.push(text.clone());
            }
            let n = diff_files.fetch_add(1, Ordering::Relaxed);
            if n < 200 {
                let _ = std::fs::write(work.join(format!("diffs/{n:03}-{}.txt", job.prog)), text);
            }
        }
    });
    let stats = stats.into_inner().unwrap();
    let mut pass = true;
    let (mut tr, mut ti, mut td, mut tc, mut ta) = (0, 0, 0, 0, 0);
    for prog in PROGRAMS {
        let Some(s) = stats.get(prog) else { continue };
        println!(
            "{prog}: {} runs, {} identical, {} different  ({} aborted by assert/abort in the reference, {} crashed)",
            s.runs, s.identical, s.different, s.aborts, s.crashed
        );
        tr += s.runs;
        ti += s.identical;
        td += s.different;
        tc += s.crashed;
        ta += s.aborts;
        if s.different > 0 || s.crashed > 0 {
            pass = false;
        }
        for d in &s.diffs {
            println!(
                "  first problems:\n{}",
                d.lines()
                    .map(|l| format!("    {l}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
    }
    println!(
        "corpus total: {tr} runs, {ti} identical, {td} different, {tc} crashed, {ta} reference aborts ({} problem details kept in {})",
        diff_files.load(Ordering::Relaxed).min(200),
        work.join("diffs").display()
    );
    Ok(pass)
}

// ---------------------------------------------------------------------------------------------------------------

pub fn upstream_tests(args: &[String]) -> Result<()> {
    let mut quick = false;
    let mut mutants = None;
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut allow_incomplete = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--allow-incomplete" => allow_incomplete = true,
            "--mutants" => {
                mutants = Some(
                    it.next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("--mutants needs a number")?,
                )
            }
            "--seed" => {
                seed = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--seed needs a number")?
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let root = root();

    // The pinned suite (the one upstream's conf/pin.tsv names for 0.2.5): data-2020-02-11.
    let pinned = root.join("third_party/yaml-test-suite-pinned");
    if !pinned.join("229Q").exists() {
        println!(
            "fetching yaml-test-suite tag data-2020-02-11 -> {}",
            pinned.display()
        );
        let _ = std::fs::remove_dir_all(&pinned);
        let st = Command::new("git")
            .args([
                "clone",
                "--depth",
                "1",
                "--branch",
                "data-2020-02-11",
                "https://github.com/yaml/yaml-test-suite",
            ])
            .arg(&pinned)
            .status();
        if !matches!(st, Ok(s) if s.success()) {
            println!(
                "warning: could not fetch the pinned test suite; running the latest data only"
            );
        }
    }

    // Builds.
    cbuild::build_c(&[])?;
    let mut incomplete = Vec::new();
    let capi_ok = match cbuild::build_capi_tests(&[]) {
        Ok(()) => true,
        Err(e) => {
            println!("warning: C-against-Rust-capi programs not available: {e}");
            incomplete.push(format!("c-capi unavailable: {e}"));
            false
        }
    };
    run(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .current_dir(&root)
            .args(["build", "--release", "-p", "yaml-tools"]),
    )?;

    let mut impls = vec![Impl {
        name: "c-ref",
        dir: cbuild::c_ref_dir(),
    }];
    if capi_ok {
        impls.push(Impl {
            name: "c-capi",
            dir: cbuild::c_rs_dir(),
        });
    }
    impls.push(Impl {
        name: "rust",
        dir: root.join("target/release"),
    });
    let tmp = root.join("target/upstream-tests/tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let cfg = Cfg {
        impls,
        tmp,
        timeout: Duration::from_secs(10),
        threads,
    };
    println!(
        "implementations: {}",
        cfg.impls
            .iter()
            .map(|i| format!("{} ({})", i.name, i.dir.display()))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut pass = section_library(&cfg);
    let mut suites = vec![("latest", root.join("third_party/yaml-test-suite"))];
    if pinned.join("229Q").exists() {
        suites.insert(0, ("pinned", pinned));
    }
    for (label, dir) in &suites {
        let (_, p) = section_suite(&cfg, label, dir);
        pass &= p;
    }
    pass &= section_corpus(&cfg, quick, mutants, seed)?;

    println!("==");
    for i in &incomplete {
        println!("INCOMPLETE: {i}");
    }
    if !pass {
        return Err("upstream-tests: FAILED (see differences above)".to_string());
    }
    if !incomplete.is_empty() && !allow_incomplete {
        return Err("upstream-tests: INCOMPLETE (not every implementation could be built; pass --allow-incomplete to accept)".to_string());
    }
    println!("upstream-tests: OK");
    Ok(())
}

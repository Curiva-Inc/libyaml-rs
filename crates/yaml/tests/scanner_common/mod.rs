//! Shared helpers of the scanner differential tests: compile the original C once, dump token streams in a text
//! format from both implementations, and generate the corpus and the mutants.
//!
//! Line format (identical in `scanner_dump.c`):
//!   `== <n>` per input; `T <NAME> <idx>:<line>:<col> <idx>:<line>:<col> <data>` per token;
//!   `E kind= problem= offset= value= pmark= context= cmark=` on an error; then three more `scan` calls
//!   (`X ret=<0|1> ...`) and `M <mark>` with the parser's final mark.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use yaml::{Error, ErrorType, Mark, Parser, Token, TokenData};

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Compile the original C scanner dumper (once per test process; cached in `target/scanner-ref`).
pub fn reference_binary() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(build_reference_binary).clone()
}

fn build_reference_binary() -> PathBuf {
    let root = repo_root();
    let dir = root.join("target/scanner-ref");
    std::fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("dump");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scanner_dump.c");
    let up_to_date = match (std::fs::metadata(&bin), std::fs::metadata(&src)) {
        (Ok(b), Ok(s)) => b.modified().unwrap() >= s.modified().unwrap(),
        _ => false,
    };
    if up_to_date {
        return bin;
    }
    // Compile to a unique temporary name, then rename: concurrent test binaries must not see a half-written file.
    let tmp = dir.join(format!("dump.tmp{}", std::process::id()));
    let oracle = root.join("oracle/libyaml");
    let mut cmd = Command::new("gcc");
    cmd.arg("-O1")
        .arg("-DYAML_VERSION_MAJOR=0")
        .arg("-DYAML_VERSION_MINOR=2")
        .arg("-DYAML_VERSION_PATCH=5")
        .arg("-DYAML_VERSION_STRING=\"0.2.5\"")
        .arg("-DYAML_DECLARE_STATIC")
        .arg(format!("-I{}", oracle.join("include").display()))
        .arg(format!("-I{}", oracle.join("src").display()));
    for name in [
        "api", "dumper", "emitter", "loader", "parser", "reader", "scanner", "writer",
    ] {
        cmd.arg(oracle.join("src").join(format!("{name}.c")));
    }
    cmd.arg(&src).arg("-o").arg(&tmp);
    let out = cmd
        .output()
        .expect("gcc is required for the scanner differential tests");
    assert!(
        out.status.success(),
        "gcc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::rename(&tmp, &bin).unwrap();
    bin
}

/// Run the C dumper over `inputs`; returns one text block per input.
pub fn c_dump_all(inputs: &[Vec<u8>]) -> Vec<String> {
    let bin = reference_binary();
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let pack = repo_root().join(format!(
        "target/scanner-ref/pack-{}-{}.bin",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let mut data = Vec::new();
    for input in inputs {
        data.extend_from_slice(&(input.len() as u32).to_le_bytes());
        data.extend_from_slice(input);
    }
    std::fs::write(&pack, &data).unwrap();
    let out = Command::new(&bin).arg(&pack).output().unwrap();
    let _ = std::fs::remove_file(&pack);
    assert!(out.status.success(), "reference dumper failed");
    let text = String::from_utf8(out.stdout).expect("reference output is ASCII");
    let mut blocks: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with("== ") {
            blocks.push(String::new());
        }
        blocks.last_mut().unwrap().push_str(line);
    }
    assert_eq!(blocks.len(), inputs.len(), "reference dumper lost inputs");
    blocks
}

fn esc(out: &mut String, bytes: &[u8]) {
    out.push('"');
    for &c in bytes {
        if (0x20..0x7f).contains(&c) && c != b'\\' && c != b'"' {
            out.push(c as char);
        } else {
            let _ = write!(out, "\\x{c:02x}");
        }
    }
    out.push('"');
}

/// The C prints `char *` strings with `strlen` (they are NUL-terminated there).
fn cesc(out: &mut String, bytes: &[u8]) {
    let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    esc(out, &bytes[..n]);
}

fn mark(out: &mut String, m: Mark) {
    let _ = write!(out, "{}:{}:{}", m.index, m.line, m.column);
}

fn token_line(out: &mut String, t: &Token) {
    let name = match &t.data {
        TokenData::None => "NONE",
        TokenData::StreamStart { .. } => "STREAM-START",
        TokenData::StreamEnd => "STREAM-END",
        TokenData::VersionDirective { .. } => "VERSION-DIRECTIVE",
        TokenData::TagDirective { .. } => "TAG-DIRECTIVE",
        TokenData::DocumentStart => "DOCUMENT-START",
        TokenData::DocumentEnd => "DOCUMENT-END",
        TokenData::BlockSequenceStart => "BLOCK-SEQUENCE-START",
        TokenData::BlockMappingStart => "BLOCK-MAPPING-START",
        TokenData::BlockEnd => "BLOCK-END",
        TokenData::FlowSequenceStart => "FLOW-SEQUENCE-START",
        TokenData::FlowSequenceEnd => "FLOW-SEQUENCE-END",
        TokenData::FlowMappingStart => "FLOW-MAPPING-START",
        TokenData::FlowMappingEnd => "FLOW-MAPPING-END",
        TokenData::BlockEntry => "BLOCK-ENTRY",
        TokenData::FlowEntry => "FLOW-ENTRY",
        TokenData::Key => "KEY",
        TokenData::Value => "VALUE",
        TokenData::Alias { .. } => "ALIAS",
        TokenData::Anchor { .. } => "ANCHOR",
        TokenData::Tag { .. } => "TAG",
        TokenData::Scalar { .. } => "SCALAR",
    };
    let _ = write!(out, "T {name} ");
    mark(out, t.start_mark);
    out.push(' ');
    mark(out, t.end_mark);
    match &t.data {
        TokenData::StreamStart { encoding } => {
            let _ = write!(out, " enc={}", *encoding as i32);
        }
        TokenData::VersionDirective { major, minor } => {
            let _ = write!(out, " {major}.{minor}");
        }
        TokenData::TagDirective { handle, prefix } => {
            out.push_str(" handle=");
            cesc(out, handle.as_bytes());
            out.push_str(" prefix=");
            cesc(out, prefix);
        }
        TokenData::Alias { value } | TokenData::Anchor { value } => {
            out.push_str(" value=");
            cesc(out, value.as_bytes());
        }
        TokenData::Tag { handle, suffix } => {
            out.push_str(" handle=");
            cesc(out, handle.as_bytes());
            out.push_str(" suffix=");
            cesc(out, suffix);
        }
        TokenData::Scalar { value, style } => {
            let _ = write!(out, " style={} len={} ", *style as i32, value.len());
            esc(out, value.as_bytes());
        }
        _ => {}
    }
    out.push('\n');
}

fn error_line(out: &mut String, e: &Error) {
    let _ = write!(out, "E kind={} problem=", e.kind as i32);
    match e.problem {
        Some(p) => {
            let _ = write!(out, "\"{p}\"");
        }
        None => out.push_str("null"),
    }
    let _ = write!(
        out,
        " offset={} value={} pmark=",
        e.problem_offset, e.problem_value
    );
    mark(out, e.problem_mark);
    out.push_str(" context=");
    match e.context {
        Some(p) => {
            let _ = write!(out, "\"{p}\"");
        }
        None => out.push_str("null"),
    }
    out.push_str(" cmark=");
    mark(out, e.context_mark);
    out.push('\n');
}

/// The same dump as `scanner_dump.c`, produced with the Rust scanner.
pub fn rust_dump(input: &[u8], index: usize) -> String {
    let mut out = format!("== {index}\n");
    let mut parser = Parser::new();
    parser.set_input_string(input);
    loop {
        match parser.scan() {
            Err(e) => {
                error_line(&mut out, &e);
                break;
            }
            Ok(t) => {
                token_line(&mut out, &t);
                if t.data == TokenData::StreamEnd {
                    break;
                }
            }
        }
    }
    for _ in 0..3 {
        match parser.scan() {
            Err(e) => {
                out.push_str("X ret=0 ");
                error_line(&mut out, &e);
            }
            Ok(t) => {
                out.push_str("X ret=1 ");
                token_line(&mut out, &t);
            }
        }
    }
    out.push_str("M ");
    mark(&mut out, parser.mark());
    out.push('\n');
    let _ = ErrorType::NoError;
    out
}

/// Compare the C and Rust dumps of `inputs`. Returns (compared, mismatches, first few mismatch reports).
pub fn compare(inputs: &[Vec<u8>]) -> (usize, usize, Vec<String>) {
    // Process in chunks so memory stays bounded for big corpora.
    let mut mismatches = 0;
    let mut reports = Vec::new();
    for (chunk_no, chunk) in inputs.chunks(2000).enumerate() {
        let want = c_dump_all(chunk);
        for (i, input) in chunk.iter().enumerate() {
            let index = chunk_no * 2000 + i;
            let input_copy = input.clone();
            let got = match std::panic::catch_unwind(move || rust_dump(&input_copy, i)) {
                Ok(g) => g,
                Err(_) => "PANIC\n".to_string(),
            };
            if got != want[i] {
                mismatches += 1;
                if reports.len() < 5 {
                    let shown: String = input
                        .iter()
                        .take(200)
                        .map(|&b| b as char)
                        .collect::<String>()
                        .escape_debug()
                        .to_string();
                    reports.push(format!(
                        "input #{index} ({} bytes): {shown}\n--- C ---\n{}\n--- Rust ---\n{}",
                        input.len(),
                        first_diff_context(&want[i], &got),
                        first_diff_context(&got, &want[i])
                    ));
                }
            }
        }
    }
    (inputs.len(), mismatches, reports)
}

/// Lines of `a` around the first line that differs from `b` (bounded).
fn first_diff_context(a: &str, b: &str) -> String {
    let al: Vec<&str> = a.lines().collect();
    let bl: Vec<&str> = b.lines().collect();
    let mut at = 0;
    while at < al.len() && at < bl.len() && al[at] == bl[at] {
        at += 1;
    }
    let from = at.saturating_sub(2);
    let to = (at + 3).min(al.len());
    al[from..to].join("\n")
}

/// Every `in.yaml` below the yaml-test-suite checkout.
pub fn suite_inputs() -> Vec<(String, Vec<u8>)> {
    let root = repo_root().join("third_party/yaml-test-suite");
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().is_some_and(|n| n == "in.yaml") {
                out.push((p.display().to_string(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// Fixed-seed xorshift64*.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

/// Byte snippets worth inserting: structure characters, tabs, NULs, CR, BOMs, line separators, escapes.
const SNIPPETS: &[&[u8]] = &[
    b"\t",
    b"\0",
    b"\r",
    b"\n",
    b"\r\n",
    b"\xEF\xBB\xBF",
    b" ",
    b"  ",
    b":",
    b": ",
    b"-",
    b"- ",
    b"?",
    b"? ",
    b"#",
    b"!",
    b"!!",
    b"!e!",
    b"!<",
    b">",
    b"&a ",
    b"*a",
    b"|",
    b">",
    b"|-",
    b">+",
    b"|2",
    b"\"",
    b"'",
    b"%",
    b"%YAML 1.1\n",
    b"%TAG ! tag:x,2000:\n",
    b"%TAG !e! %00\n",
    b"\\",
    b"\\x41",
    b"\\u00e9",
    b"\\U0001F600",
    b"\\ud800",
    b"\\N",
    b"\\\n",
    b"[",
    b"]",
    b"{",
    b"}",
    b",",
    b"---",
    b"--- ",
    b"...",
    b"... ",
    b"\xC2\x85",
    b"\xE2\x80\xA8",
    b"\xE2\x80\xA9",
    b"\xC3\xA9",
    b"\xF0\x9F\x98\x80",
    b"%00",
    b"%C3%A9",
    b"%FF",
    b"%",
    b"@",
    b"`",
    b"\x07",
    b"\x7f",
];

pub fn mutate(rng: &mut Rng, base: &[u8]) -> Vec<u8> {
    let mut v = base.to_vec();
    let rounds = 1 + rng.below(3);
    for _ in 0..rounds {
        match rng.below(8) {
            0 => {
                let n = rng.below(v.len() + 1);
                v.truncate(n);
            }
            1 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] ^= 1 << rng.below(8);
            }
            2 if !v.is_empty() => {
                let i = rng.below(v.len());
                v[i] = rng.next() as u8;
            }
            3 => {
                let i = rng.below(v.len() + 1);
                let s = SNIPPETS[rng.below(SNIPPETS.len())];
                v.splice(i..i, s.iter().copied());
            }
            4 if !v.is_empty() => {
                let i = rng.below(v.len());
                let n = 1 + rng.below(8);
                let j = (i + n).min(v.len());
                v.drain(i..j);
            }
            5 if !v.is_empty() => {
                let i = rng.below(v.len());
                let j = (i + 1 + rng.below(40)).min(v.len());
                let chunk = v[i..j].to_vec();
                let k = rng.below(v.len() + 1);
                v.splice(k..k, chunk);
            }
            6 if !v.is_empty() => {
                let i = rng.below(v.len());
                let s = SNIPPETS[rng.below(SNIPPETS.len())];
                let j = (i + s.len()).min(v.len());
                v.splice(i..j, s.iter().copied());
            }
            _ => {
                // Indent a random line by 1..4 spaces or a tab.
                let starts: Vec<usize> = std::iter::once(0)
                    .chain(
                        v.iter()
                            .enumerate()
                            .filter(|(_, &b)| b == b'\n')
                            .map(|(i, _)| i + 1),
                    )
                    .collect();
                let at = starts[rng.below(starts.len())].min(v.len());
                let pad: &[u8] = [&b" "[..], b"  ", b"   ", b"\t", b"    "][rng.below(5)];
                v.splice(at..at, pad.iter().copied());
            }
        }
    }
    v
}

/// Hand-written stress inputs: long keys around the 1024 limit, deep nesting, many documents, odd encodings.
pub fn stress_inputs() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for n in [
        1000usize, 1020, 1022, 1023, 1024, 1025, 1026, 1030, 1100, 3000, 20000,
    ] {
        let key = "k".repeat(n);
        out.push(format!("{key}: v\n").into_bytes());
        out.push(format!("{key}\n").into_bytes());
        out.push(format!("[{key}: v]\n").into_bytes());
        out.push(format!("{{{key}: v}}\n").into_bytes());
        out.push(format!("'{key}': v\n").into_bytes());
        out.push(format!("\"{key}\": v\n").into_bytes());
        out.push(format!("? {key}\n: v\n").into_bytes());
        out.push(format!("a:\n  {key}: v\n").into_bytes());
        out.push(format!("- &{key} x\n").into_bytes());
        out.push(format!("[ {key} , {key}: 1 ]\n").into_bytes());
        out.push(format!("!{key} x\n").into_bytes());
        out.push(format!("|\n {key}\n").into_bytes());
    }
    for n in [1usize, 2, 10, 100, 1000, 5000, 20000] {
        out.push("[".repeat(n).into_bytes());
        out.push(format!("{}{}", "[".repeat(n), "]".repeat(n)).into_bytes());
        out.push("{".repeat(n).into_bytes());
        out.push("{a:".repeat(n).into_bytes());
        out.push(format!("{}x{}", "[".repeat(n), "]".repeat(n / 2)).into_bytes());
        out.push("- ".repeat(n).into_bytes());
        out.push("? ".repeat(n).into_bytes());
        out.push(": ".repeat(n).into_bytes());
        out.push("a: ".repeat(n).into_bytes());
        let mut pyramid = String::new();
        for i in 0..n.min(2000) {
            pyramid.push_str(&" ".repeat(i));
            pyramid.push_str("a:\n");
        }
        out.push(pyramid.into_bytes());
        let mut seq = String::new();
        for i in 0..n.min(2000) {
            seq.push_str(&" ".repeat(i));
            seq.push_str("- ");
            seq.push('\n');
        }
        out.push(seq.into_bytes());
        out.push("---\n".repeat(n).into_bytes());
        out.push("a\n...\n".repeat(n).into_bytes());
        out.push("&a ".repeat(n.min(3000)).into_bytes());
        out.push("!!str ".repeat(n.min(3000)).into_bytes());
    }
    // Big scalars (buffer refills across the 16 KiB raw buffer).
    for n in [16383usize, 16384, 16385, 49151, 49152, 49153, 100_000] {
        out.push("x".repeat(n).into_bytes());
        out.push(format!("a: {}\n", "x ".repeat(n / 2)).into_bytes());
        out.push(format!("\"{}\"", "é".repeat(n / 2)).into_bytes());
        out.push(format!("|\n{}", " ab\n".repeat(n / 4)).into_bytes());
        out.push(format!("'{}'", "y\n".repeat(n / 2)).into_bytes());
    }
    // UTF-16 encodings with and without BOM.
    for text in [
        "a: b\n- [c, d]\n",
        "---\n\"\\u00e9 é\"\n...\n",
        "%TAG !e! tag:é,2000:\n--- !e!x é\n",
    ] {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut le = vec![0xFF, 0xFE];
        let mut be = vec![0xFE, 0xFF];
        for u in &units {
            le.extend_from_slice(&u.to_le_bytes());
            be.extend_from_slice(&u.to_be_bytes());
        }
        out.push(le.clone());
        out.push(be.clone());
        out.push(le[..le.len() - 1].to_vec());
        out.push(be[..be.len() - 3].to_vec());
        out.push([&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat());
    }
    // Directives, tags, escapes, line breaks of every kind.
    for s in [
        "%YAML 1.1\n---\na\n",
        "%YAML 1.\n",
        "%YAML 1.1.1\n",
        "%YAML 1234567890.1\n",
        "%YAML 123456789.987654321\n",
        "%YAML\n",
        "%YAML x\n",
        "%FOO bar\n",
        "%\n",
        "%TAG !a! tag:a,2000:\n%TAG ! !x\n--- !a!b c\n",
        "%TAG !a tag:a\n",
        "%TAG a tag:a\n",
        "%TAG !a!\n",
        "%TAG !a! %\n",
        "%TAG !a! %zz\n",
        "%TAG !a! %80\n",
        "%TAG !a! %C3%A9 # c\n",
        "%TAG !a! %C3%28\n",
        "%TAG !a! x%00y\n",
        "%TAG !a! %F0%9F%98%80\n",
        "--- !<tag:yaml.org,2002:str> a\n",
        "--- !<> a\n",
        "--- !<a\n",
        "--- !<a,b[c]> x\n",
        "--- ! a\n",
        "--- !! a\n",
        "--- !e! a\n",
        "--- !e!x a\n",
        "--- !%00 a\n",
        "--- !x%00y a\n",
        "--- !e!%00 a\n",
        "--- !<%00> a\n",
        "--- !x%E9 a\n",
        "--- !x%C3 a\n",
        "--- !x%C3%A9 a\n",
        "--- !x%FF a\n",
        "--- [!a, !b]\n",
        "--- [!a,b]\n",
        "--- !a,b x\n",
        "--- !a|b x\n",
        "- !a\n- &x\n- *x\n",
        "&a:\n*a:\n",
        "- &\n",
        "- *\n",
        "- &a,b c\n",
        "\"\\x41\\u00e9\\U0001F600\\0\\a\\b\\t\\n\\v\\f\\r\\e\\ \\\"\\/\\\\\\N\\_\\L\\P\"\n",
        "\"\\x4\"\n",
        "\"\\xg1\"\n",
        "\"\\ud800\"\n",
        "\"\\U00110000\"\n",
        "\"\\U0010FFFF\"\n",
        "\"\\q\"\n",
        "\"a\\\r\n  b\"\n",
        "\"a\\\n  b\\\n\n  c\"\n",
        "'a''b'\n",
        "'a\n\n b'\n",
        "'a\r\n\r\nb'\n",
        "\"a \n b\"\n",
        "\"a\t\n\tb\"\n",
        "'a\u{85}b\u{2028}c\u{2029}d'\n",
        "a\u{85}b\n",
        "|\n a\u{2028} b\n",
        ">\n a\n\n b\n  c\n d\n",
        ">+\n a\n\n\n",
        ">-\n a\n\n\n",
        "|2\n  a\n b\n",
        "a:\n  |1\n   a\n",
        "|0\n a\n",
        "|10\n a\n",
        "|+1\n a\n",
        "|-1 # c\n a\n",
        "|1+ # c\n a\n",
        "|x\n",
        ">\n\ta\n",
        ">\n \ta\n",
        "|\n\n\n",
        "|\n a\n\t\n",
        "a: |\n  x\n y\n",
        "a: >\n\n  x\n\n\n y\n",
        "a:\tb\n",
        "a:\n\tb\n",
        "\ta: b\n",
        "- \ta\n",
        "-\ta\n",
        "?\ta\n",
        "[\ta,\tb\t]\n",
        "a: b\n\tc\n",
        "a\n \tb\n",
        "a\n\tb\n",
        "- a\n -\tb\n",
        "a b\n c\n  d\n",
        "a #c\nb\n",
        "a: b: c\n",
        "a: [b: c]\n",
        "[a:, b]\n",
        "[a:b, c]\n",
        "[a:,]\n",
        "{a:}\n",
        "{a:b}\n",
        "{a :b}\n",
        "{? a : b}\n",
        "{? : }\n",
        "[? a : b]\n",
        "? a\n? b\n",
        "? a\n: b\n: c\n",
        ": a\n",
        "? - a\n  - b\n: - c\n",
        "- - - a\n  - b\n- c\n",
        "-\n-\n",
        "- -\n",
        "a: -\n",
        "a: - b\n",
        "a: ? b\n",
        "a: &x - b\n",
        "&x a: b\n",
        "&x\na: b\n",
        "!t\na: b\n",
        "- !t\n  a: b\n",
        "a: *x : b\n",
        "*x : b\n",
        "---\n---\n...\n...\n",
        "--- a\n--- b\n",
        "---a\n",
        "--- -\n",
        "-- a\n",
        "... a\n",
        "...a\n",
        "a\n--- b\n",
        "a\n---\n",
        "\"a\n---\n\"\n",
        "\"a\n--- \n\"\n",
        "'a\n...\n'\n",
        "'a\n...x\n'\n",
        "a\n...\n",
        "a ...\n",
        "\u{feff}a: b\n",
        "a\n\u{feff}b\n",
        "a: \u{feff}b\n",
        "\u{feff}\u{feff}a\n",
        "@a\n",
        "`a\n",
        "a: @b\n",
        "%a\n",
        " %a\n",
        "a\n%a\n",
        "#c\n",
        "# c\n# d",
        "a #c",
        "a# c\n",
        "a #",
        "\r\n",
        "\r",
        "a\rb\r\rc\r\n\r\nd\n\re",
        "a: b\r\nc: d\r\n",
        "",
        " ",
        "\n",
        "\t",
        "\t\n",
        "\t#c\n",
        " \t \n",
    ] {
        out.push(s.as_bytes().to_vec());
    }
    out.push(b"a\0b\n".to_vec());
    out.push(b"\0".to_vec());
    out.push(b"a: b\0".to_vec());
    out.push(b"\"a\0\"".to_vec());
    out.push(b"\xFF\xFE".to_vec());
    out.push(b"\xFF\xFEa".to_vec());
    out.push(b"\xFE\xFF\0a\0".to_vec());
    out.push(b"a\xC3".to_vec());
    out.push(b"a\xC3(".to_vec());
    out.push(b"\xEF\xBF\xBE".to_vec());
    out.push(b"\x01".to_vec());
    out.push(b"a: \x1b[0m\n".to_vec());
    out.push(vec![b'a'; 1]);
    out
}

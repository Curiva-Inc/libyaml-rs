//! C smoke programs (tests/c/*.c) compiled unchanged against include/yaml.h and the staticlib, run against the
//! port and against the original C library, and compared byte for byte. Each test also asserts a few facts about
//! the output so that two equally broken libraries cannot pass.

mod common;

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::process::Command;

fn c_file(name: &str) -> PathBuf {
    common::manifest_dir()
        .join("tests/c")
        .join(format!("{name}.c"))
}

fn os(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

fn run_exe(exe: &std::path::Path, args: &[OsString]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run program");
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

/// Runs the program against the port and the oracle; the outputs and exit codes must be identical.
fn both(name: &str, args: &[OsString]) -> String {
    let dir = common::scratch_dir(name);
    let src = c_file(name);
    let port = common::compile_c(&src, &dir, &[]);
    let (code, out) = run_exe(&port, args);
    match common::compile_c_with_oracle(&src, &dir) {
        Some(oracle) => {
            let (ocode, oout) = run_exe(&oracle, args);
            assert_eq!(ocode, code, "{name}: exit code differs from the C library");
            assert_eq!(
                oout, out,
                "{name}: output differs from the C library\n--- port:\n{out}\n--- C:\n{oout}"
            );
        }
        None => eprintln!(
            "NOTE: oracle/libyaml missing, {name} compared only against its own assertions"
        ),
    }
    assert_eq!(code, 0, "{name} exited with {code}:\n{out}");
    out
}

const YAML_INPUTS: &[&[u8]] = &[
    b"",
    b"a",
    b"- a\n- b\n- c: d\n",
    b"key: value\nother:\n  - 1\n  - 2\n",
    b"--- !!map\n&a x: *a\n? complex\n: [1, {a: b}]\n",
    b"%YAML 1.1\n%TAG !e! tag:example.com,2000:\n--- !e!foo bar\n...\n%YAML 1.1\n---\nx\n",
    b"--- |\n  literal\n   text\n--- >-\n  folded\n  text\n\n  para\n",
    b"'single ''quoted'' text'\n---\n\"double \\t \\x41 \\u263a \\U0001F600 \\\n  continued\"\n",
    b"[a, b, [c, d], {e: f, g}]\n",
    b"{a: 1, b: [x, y]}\n",
    b"# only a comment\n",
    b"a: &x [1]\nb: *x\nc: !<tag:yaml.org,2002:str> 12\nd: ! e\n",
    b"- ? a\n  : b\n- ? [x]\n  : y\n",
    b"plain\n  multi line\n  scalar\n",
    b"---\n...\n---\n...\n",
    // errors: scanner, parser, reader
    b"a: b: c\n",
    b"\ta: 1\n",
    b"[a, b\n",
    b"{a: 1\n",
    b"- a\n -b\n",
    b"a: *undefined\n",
    b"%YAML 1.1\n%YAML 1.1\n---\nx\n",
    b"%YAML 2.0\n---\nx\n",
    b"%BADDIRECTIVE x\n---\nx\n",
    b"\"bad escape \\q\"\n",
    b"\"unterminated\n",
    b"'unterminated\n",
    b"key: [a, b]]\n",
    b"!<bad uri> x\n",
    b"%TAG !e! tag:a\n%TAG !e! tag:b\n---\nx\n",
    b"- !e!x y\n",
    b"a\xff: b\n",
    b"ok: \xc3\x28\n",
    b"x: \xe2\x82\n",
    b"x: \xf0\x90\x80\x80 \xed\xa0\x80\n",
    b"|\n  text\n \n    over\n",
    b"? |\n  block key\n: v\n",
    b"{? a, b: c, ? d}\n",
    b"a:\n- b\n- c\nd: e\n",
    b"- - - deep\n    - er\n  - x\n- y\n",
    b"\xef\xbb\xbfbom: yes\n",
    b"anchor: &a !!str\nalias: *a\n",
    b"- [a, b: c, d]\n",
];

fn yaml_args() -> Vec<OsString> {
    YAML_INPUTS.iter().map(|b| os(b)).collect()
}

#[test]
fn version() {
    let out = both("version", &[]);
    assert_eq!(out, "string=0.2.5 numbers=0.2.5 equal=1\n");
}

#[test]
fn parse_events_match_c() {
    let out = both("parse_events", &yaml_args());
    assert!(out.contains("SCALAR style=1"), "{out}");
    assert!(out.contains("ERROR kind=3"), "no scanner error in:\n{out}");
    assert!(out.contains("ERROR kind=4"), "no parser error in:\n{out}");
    assert!(
        out.contains("ERROR kind=2 problem=invalid trailing UTF-8 octet"),
        "no reader error in:\n{out}"
    );
}

#[test]
fn scan_tokens_match_c() {
    let out = both("scan_tokens", &yaml_args());
    assert!(out.contains("TOKEN 1 enc=1"), "{out}");
    assert!(out.contains("after: r=1 type=0"), "{out}");
}

#[test]
fn load_documents_match_c() {
    let mut inputs = yaml_args();
    inputs.push(os(b"&a [*a, 1]\n"));
    inputs.push(os(b"a: &x 1\nb: *x\n"));
    let out = both("load_docs", &inputs);
    assert!(out.contains("node 1 type=3"), "{out}");
    assert!(out.contains("ERROR kind=5"), "no composer error in:\n{out}");
    assert!(out.contains("no root (end of stream)"), "{out}");
}

#[test]
fn short_reads_and_read_errors_match_c() {
    let mut inputs = yaml_args();
    inputs.push(os("a: caf\u{e9} \u{1F600}\nb: [1, 2, {c: d}]\n"
        .repeat(30)
        .as_bytes()));
    let out = both("short_reads", &inputs);
    // Reader errors (bad UTF-8) surface when the bad bytes are reached, so streams differ only when error != 0.
    assert!(
        !out.contains("same events=0 calls>0=1 error=0"),
        "short reads changed the event stream:\n{out}"
    );
    assert!(out.contains("short reads: same events=1"), "{out}");
    assert!(out.contains("problem=input error"), "{out}");
}

#[test]
fn full_api_parse_load_modify_dump_matches_c() {
    let mut inputs = yaml_args();
    inputs.push(os(
        b"- a\n- b\n---\nk: [b, c]\n...\n---\n&x \"caf\xc3\xa9 \xe2\x98\xba\": *x\n",
    ));
    inputs.push(os(
        b"%TAG !e! tag:example.com,2000:\n--- !e!map\nlong: some long text that wraps when the width is small, ok\nb: |\n  lit\n",
    ));
    let out = both("full_api", &inputs);
    for v in 0..4 {
        assert!(out.contains(&format!("variant {v}: ok=1 error=0")), "{out}");
    }
    assert!(out.contains("append seq item: 1"), "{out}");
    assert!(out.contains("added-key"), "{out}");
}

#[test]
fn file_inputs_match_c() {
    let dir = common::scratch_dir("file-inputs");
    let mut args = Vec::new();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("plain.yaml", b"a: [1, 2]\nb: c\n".to_vec()),
        (
            "utf16le.yaml",
            "\u{feff}a: caf\u{e9}\n"
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .collect(),
        ),
        (
            "utf16be.yaml",
            "\u{feff}- \u{263a}\n- \u{1F600}\n"
                .encode_utf16()
                .flat_map(|u| u.to_be_bytes())
                .collect(),
        ),
        ("nul.yaml", b"a: b\0c\n".to_vec()),
        (
            "bad-utf16.yaml",
            [0xff, 0xfe, 0x00, 0xd8, 0x41, 0x00].to_vec(),
        ),
        ("odd-utf16.yaml", [0xff, 0xfe, 0x41, 0x00, 0x42].to_vec()),
        ("big.yaml", {
            let mut s = String::new();
            for i in 0..5000 {
                s.push_str(&format!("key{i}: [value {i}, \"quoted caf\u{e9}\"]\n"));
            }
            s.into_bytes()
        }),
    ];
    for (name, bytes) in cases {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        args.push(os(format!("@{}", p.display()).as_bytes()));
    }
    let out = both("parse_events", &args);
    assert!(out.contains("control characters are not allowed"), "{out}");
    assert!(out.contains("expected low surrogate area"), "{out}");
    assert!(out.contains("incomplete UTF-16 character"), "{out}");
    assert!(
        out.contains("key4999"),
        "big file not parsed to the end:\n{}",
        &out[out.len().saturating_sub(300)..]
    );
}

#[test]
fn document_api_matches_c() {
    let out = both("document_api", &[]);
    assert!(out.contains("root=1 k=2 seq=3"), "{out}");
    assert!(out.contains("bad utf8 scalar: 0"), "{out}");
    assert!(out.contains("dump: 1"), "{out}");
    assert!(out.contains("item39"), "{out}");
    assert!(
        out.contains("closed after dump: doc.nodes.start=(nil)"),
        "{out}"
    );
}

#[test]
fn emitter_events_match_c() {
    let out = both("emit_events", &[]);
    assert!(out.contains("=== variant 0 ok=1 error=0"), "{out}");
    assert!(out.contains("=== variant 1 ok=1 error=0"), "{out}");
}

#[test]
fn emitter_errors_match_c() {
    let out = both("emit_errors", &[]);
    assert!(
        out.contains("scalar first: r=0 error=7 problem=expected STREAM-START"),
        "{out}"
    );
    assert!(out.contains("anchor invalid utf8: 0"), "{out}");
    assert!(out.contains("strlen length: 5"), "{out}");
}

#[test]
fn custom_io_matches_c() {
    let out = both("custom_io", &[]);
    assert!(out.contains("reader calls>1: 1"), "{out}");
    assert!(out.contains("problem=input error"), "{out}");
    assert!(out.contains("problem=write error"), "{out}");
}

#[test]
fn string_output_overflow_matches_c() {
    let out = both("string_overflow", &[]);
    assert!(out.contains("size=5 written-after-set=0"), "{out}");
    assert!(out.contains("problem=write error"), "{out}");
    assert!(out.contains("hash-after=1"), "{out}");
}

#[test]
fn file_io_matches_c() {
    let out = both("file_io", &[]);
    assert!(out.contains("parser error=0 emitter error=0"), "{out}");
}

#[test]
fn internals_match_c() {
    let out = both("internals", &[]);
    assert!(out.contains("string_extend: 1 size=8 used=3"), "{out}");
}

/// Port only: the C library asserts or crashes on these.
#[test]
fn misuse_does_not_crash() {
    let dir = common::scratch_dir("misuse");
    let exe = common::compile_c(&c_file("misuse"), &dir, &[]);
    let (code, out) = run_exe(&exe, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("parse on zeroed: 0"), "{out}");
    assert!(out.contains("encoded surrogate scalar: 0"), "{out}");
    assert!(out.contains("above U+10FFFF scalar: 0"), "{out}");
    assert!(
        out.contains("surrogate in a tag (byte strings keep the C check): 1"),
        "{out}"
    );
    assert!(out.contains("bad append: 0 0 0"), "{out}");
    assert!(
        out.contains("fresh: unread=0 eof=0 buffer size=49152 pointer==start:1 error=0"),
        "{out}"
    );
}

/// The upstream test programs that exercise the exported internals, built unchanged from oracle/libyaml/tests.
#[test]
fn upstream_test_reader_and_test_version() {
    let Some(oracle) = common::oracle_dir() else {
        eprintln!("SKIPPED: oracle/libyaml missing");
        return;
    };
    for name in ["test-version", "test-reader"] {
        let dir = common::scratch_dir(name);
        let exe = common::compile_c(&oracle.join(format!("tests/{name}.c")), &dir, &[]);
        let (code, out) = run_exe(&exe, &[]);
        eprintln!("{name}: exit {code}, last line: {:?}", out.lines().last());
        assert_eq!(code, 0, "{name} failed:\n{out}");
        assert!(
            !out.contains("FAIL") && !out.contains("(failed)"),
            "{name} reported failures:\n{out}"
        );
    }
}

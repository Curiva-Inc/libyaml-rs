//! Input corpus: the yaml-test-suite, the C repository's own inputs, hand-written edge inputs and re-encodings.

use std::path::{Path, PathBuf};
use yaml::Encoding;

#[derive(Clone, Debug)]
pub struct Input {
    pub name: String,
    pub data: Vec<u8>,
    /// The encoding this input is "really" in, when known (re-encoded inputs without a BOM).
    pub encoding: Option<Encoding>,
}

impl Input {
    pub fn new(name: impl Into<String>, data: impl Into<Vec<u8>>) -> Input {
        Input {
            name: name.into(),
            data: data.into(),
            encoding: None,
        }
    }
}

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn suite_dir() -> PathBuf {
    std::env::var_os("YAML_TEST_SUITE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join("third_party/yaml-test-suite"))
}

pub fn oracle_dir() -> PathBuf {
    std::env::var_os("LIBYAML_ORACLE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join("oracle/libyaml"))
}

/// One yaml-test-suite case (a directory with `in.yaml`).
#[derive(Clone, Debug)]
pub struct SuiteCase {
    pub id: String,
    pub dir: PathBuf,
    pub input: Vec<u8>,
    /// The case has an `error` marker file.
    pub expect_error: bool,
    pub test_event: Option<String>,
    pub emit_yaml: Option<Vec<u8>>,
    pub out_yaml: Option<Vec<u8>>,
}

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir() && !p.file_name().unwrap().to_string_lossy().starts_with('.'))
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}

fn load_case(id: String, dir: &Path) -> Option<SuiteCase> {
    let input = std::fs::read(dir.join("in.yaml")).ok()?;
    Some(SuiteCase {
        id,
        dir: dir.to_path_buf(),
        input,
        expect_error: dir.join("error").exists(),
        test_event: std::fs::read_to_string(dir.join("test.event")).ok(),
        emit_yaml: std::fs::read(dir.join("emit.yaml")).ok(),
        out_yaml: std::fs::read(dir.join("out.yaml")).ok(),
    })
}

/// Every case of the suite, including numbered sub-cases (`ID/NN`).
pub fn suite_cases() -> Vec<SuiteCase> {
    let root = suite_dir();
    let mut out = Vec::new();
    for dir in sorted_dirs(&root) {
        let id = dir.file_name().unwrap().to_string_lossy().into_owned();
        // `name/` and `tags/` hold symlinks to the case directories (the same cases again).
        if id == "name" || id == "tags" {
            continue;
        }
        if let Some(c) = load_case(id.clone(), &dir) {
            out.push(c);
            continue;
        }
        for sub in sorted_dirs(&dir) {
            let sid = format!("{id}/{}", sub.file_name().unwrap().to_string_lossy());
            if let Some(c) = load_case(sid, &sub) {
                out.push(c);
            }
        }
    }
    assert!(
        !out.is_empty(),
        "no yaml-test-suite cases found under {} (run `cargo xtask fetch-testsuite`)",
        root.display()
    );
    out
}

pub fn suite_inputs() -> Vec<Input> {
    suite_cases()
        .into_iter()
        .map(|c| Input::new(format!("suite/{}", c.id), c.input))
        .collect()
}

/// Parses the C string literals of a C source (adjacent literals concatenated, escapes decoded).
pub fn c_string_literals(src: &str) -> Vec<Vec<u8>> {
    let b = src.as_bytes();
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut i = 0;
    let mut last_end: Option<usize> = None;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'\'' => {
                i += 1;
                while i < b.len() && b[i] != b'\'' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut s = Vec::new();
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                        match b[i] {
                            b'n' => s.push(b'\n'),
                            b't' => s.push(b'\t'),
                            b'r' => s.push(b'\r'),
                            b'0'..=b'7' => {
                                let mut v = 0u32;
                                let mut n = 0;
                                while n < 3 && i < b.len() && (b'0'..=b'7').contains(&b[i]) {
                                    v = v * 8 + (b[i] - b'0') as u32;
                                    i += 1;
                                    n += 1;
                                }
                                i -= 1;
                                s.push(v as u8);
                            }
                            b'x' => {
                                let mut v = 0u32;
                                i += 1;
                                while i < b.len() && b[i].is_ascii_hexdigit() {
                                    v = v * 16 + (b[i] as char).to_digit(16).unwrap();
                                    i += 1;
                                }
                                i -= 1;
                                s.push(v as u8);
                            }
                            c => s.push(c),
                        }
                    } else {
                        s.push(b[i]);
                    }
                    i += 1;
                }
                i += 1;
                // Adjacent literal (only whitespace between)?
                let gap_ok =
                    last_end.is_some_and(|e| b[e..start].iter().all(|c| c.is_ascii_whitespace()));
                if gap_ok {
                    out.last_mut().unwrap().extend(s);
                } else {
                    out.push(s);
                }
                last_end = Some(i);
            }
            _ => i += 1,
        }
    }
    out
}

/// The C repository's own inputs: examples/*.yaml, regression-inputs/*, and the string data in tests/test-reader.c
/// (each literal, and each `|`-separated piece with the trailing `!` marker removed).
pub fn c_repo_inputs() -> Vec<Input> {
    let root = oracle_dir();
    let mut out = Vec::new();
    for sub in ["examples", "regression-inputs"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(sub))
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for f in files {
            if let Ok(data) = std::fs::read(&f) {
                out.push(Input::new(
                    format!("c/{sub}/{}", f.file_name().unwrap().to_string_lossy()),
                    data,
                ));
            }
        }
    }
    if let Ok(src) = std::fs::read_to_string(root.join("tests/test-reader.c")) {
        let mut n = 0;
        for lit in c_string_literals(&src) {
            if lit.is_empty() || lit.len() > 4000 {
                continue;
            }
            for piece in lit.split(|c| *c == b'|') {
                let mut p = piece.to_vec();
                if p.last() == Some(&b'!') {
                    p.pop();
                }
                out.push(Input::new(format!("c/test-reader/{n}"), p));
                n += 1;
            }
        }
    }
    out
}

fn utf16(data: &str, little: bool, bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut push = |u: u16| {
        if little {
            out.extend(u.to_le_bytes())
        } else {
            out.extend(u.to_be_bytes())
        }
    };
    if bom {
        push(0xFEFF);
    }
    for u in data.encode_utf16() {
        push(u);
    }
    out
}

/// UTF-16LE/BE with and without BOM versions of every input that is valid UTF-8.
pub fn reencodings(inputs: &[Input]) -> Vec<Input> {
    let mut out = Vec::new();
    for inp in inputs {
        let Ok(s) = std::str::from_utf8(&inp.data) else {
            continue;
        };
        if inp.data.len() > 200_000 {
            continue;
        }
        for (little, bom) in [(true, true), (false, true), (true, false), (false, false)] {
            let enc = if little {
                Encoding::Utf16Le
            } else {
                Encoding::Utf16Be
            };
            let tag = format!(
                "{}{}",
                if little { "le" } else { "be" },
                if bom { "-bom" } else { "-nobom" }
            );
            out.push(Input {
                name: format!("{}@utf16{tag}", inp.name),
                data: utf16(s, little, bom),
                encoding: if bom { None } else { Some(enc) },
            });
        }
    }
    out
}

fn rep(unit: &str, n: usize) -> String {
    unit.repeat(n)
}

/// Hand-written edge inputs (directives, tags, anchors, scalars, line breaks, nesting, sizes, BOMs, encodings...).
pub fn edge_inputs() -> Vec<Input> {
    let mut v: Vec<Input> = Vec::new();
    let mut add = |name: &str, data: &[u8]| v.push(Input::new(format!("edge/{name}"), data));

    // Trivia.
    for (i, s) in [
        "",
        "\n",
        " ",
        "\t",
        "#",
        "# c\n",
        "a",
        "a\n",
        "- a",
        "? a\n: b",
        "a: b: c",
        "a:b",
        "key:\n- v",
        "- - -",
        "? ? ?",
        "{a: b, c}",
        "[a: b]",
        "{? a}",
        "[? a : b]",
        "{a}",
        "{,}",
        "[,]",
        "[a,,b]",
        "[a,]",
        "{a:}",
        "{:}",
        "[:]",
        "- : x",
        ": x",
        "? : x",
        "!!null",
        "a: |\n b\n",
        "- &a\n- *a",
        ":",
        "?",
        "-",
        "- -",
        "-a",
        "?a",
        ":a",
        "--",
        "- -a",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("trivia{i}"), s.as_bytes());
    }
    // Directives.
    for (i, s) in [
        "%YAML 1.1\n---\na\n",
        "%YAML 1.2\n---\na\n",
        "%YAML 2.0\n---\na\n",
        "%YAML 1.0\n---\na\n",
        "%YAML 1.1 foo\n---\na\n",
        "%YAML 1\n---\na\n",
        "%YAML 1.1\n%YAML 1.1\n---\na\n",
        "%YAML 1.1\n---\na\n...\n%YAML 1.2\n---\nb\n",
        "%YAML 01.1\n---\n",
        "%YAML 1.01\n---\n",
        "%YAML 1.1.1\n---\n",
        "%YAML 1.\n---\n",
        "%YAML .1\n---\n",
        "%YAML 1.1\r\n---\r\na\r\n",
        "%YAML 12345678901.1\n---\n",
        "%YAML\n---\n",
        "%YAML 1.1 # c\n---\na\n",
        "%YAML 1.1#c\n---\n",
        "%TAG ! tag:x,2000:\n---\n!a b\n",
        "%TAG !e! tag:e.com,2000:\n---\n!e!x y\n",
        "%TAG !! tag:z,1:\n--- !!int 1\n",
        "%TAG ! !\n---\n!a b\n",
        "%TAG !a !b\n%TAG !a !c\n---\n!a!x y\n",
        "%TAG !a! x\n---\n",
        "%TAG !a!b x\n---\n",
        "%TAG !a\n---\n",
        "%TAG\n---\n",
        "%TAG !a! \n---\n",
        "%TAG !e! tag:e.com,2000:\n%TAG !e! tag:e.com,2000:\n---\n",
        "%TAG !e! %41%00\n---\n",
        "%TAG !e! <x>\n---\n",
        "%FOO bar\n---\na\n",
        "%FOO\n---\n",
        "% \n---\n",
        "%\n---\n",
        "%YAML 1.1\na\n",
        "%YAML 1.1\n",
        "%YAML 1.1",
        "%TAG ! tag:x,2000:\n---\na\n...\n---\n!b c\n",
        "%TAG !e! tag:%e2%82%ac:\n---\n!e!x y\n",
        "%TAG !e! tag:%ff:\n---\n!e!x y\n",
        "--- %YAML 1.1\n",
        "a\n%YAML 1.1\n---\n",
        "...\n%YAML 1.1\n---\n",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("directive{i}"), s.as_bytes());
    }
    // Tags.
    for (i, s) in [
        "!<tag:yaml.org,2002:str> a",
        "!<%C0%80> x",
        "!<%00> x",
        "!<%41> x",
        "!<%e2%82%ac> x",
        "!%41 x",
        "!a%00b x",
        "! x",
        "!! x",
        "!!str x",
        "!e!x y",
        "!<> x",
        "!<a b> x",
        "!<a",
        "!x!y!z a",
        "- !!seq [a]",
        "!!map {a: b}",
        "!;/?:@&=+$,_.~*'()[]a x",
        "!% x",
        "!%4 x",
        "!%4g x",
        "!<%ff%fe> x",
        "!<%f8%88%80%80%80> x",
        "!<%c2> x",
        "!<%e2%82> x",
        "!<%e2%82%> x",
        "!<%ed%a0%80> x",
        "!<%f4%90%80%80> x",
        "!<%c0%af> x",
        "!<%80> x",
        "!<%bf%80> x",
        "!<%e0%80%80> x",
        "!<!> x",
        "!<!a> x",
        "!<tag:a,b> !<tag:c,d> x",
        "!a !b x",
        "!a\n!b x",
        "!a\n- b",
        "- !a\n- !b",
        "!!str\n",
        "!a: b",
        "? !a b\n: !c d",
        "!<a>b",
        "!a<b> c",
        "!<%> x",
        "!<%4> x",
        "!<%4g> x",
        "!<%e2%82%ac%e2%82%ac> x",
        "!<%25> x",
        "!<%5c> x",
        "{!a b: !c d}",
        "[!a b, !c d]",
        "!a\t b",
        "! \n",
        "!\n",
        "!!\n",
        "!<a>\n",
        "!<a> ",
        "!a ",
        "!a",
        "!\u{e9} x",
        "!a\u{e9} x",
        "!<\u{e9}> x",
        "!<\u{20ac}> x",
        "!<a\u{2028}b> x",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("tag{i}"), s.as_bytes());
    }
    // Anchors and aliases.
    for (i, s) in [
        "&a x",
        "&a\n- *a",
        "*a",
        "&a [*a]",
        "&",
        "& a",
        "*",
        "&a&b x",
        "&\u{e9} x",
        "&a*b x",
        "- &a a\n- &a b\n- *a",
        "&a: x",
        "[&a, b]",
        "{&a: b}",
        "{&a : b}",
        "[*a, b]",
        "{*a: b}",
        "{*a : b}",
        "*a: b",
        "&a b: c",
        "&a\nb: c",
        "? &a b\n: *a",
        "&a !b c",
        "!b &a c",
        "&a &b c",
        "*a *b",
        "- *a\n- &a x",
        "&a,b x",
        "&a[b] x",
        "&a{b} x",
        "&a:b x",
        "&a\u{2028}x",
        "&a\tb",
        "&a#b c",
        "&a #b\nc",
        "*a#b",
        "*a\n",
        "*a ",
        "&\n",
        "& \n",
        "&a\n",
        "&a ",
        "&_ x",
        "&- x",
        "&-a x",
        "&1 x",
        "&a.b x",
        "&\u{ff21} x",
        "*\u{ff21}",
        "&a\u{85}",
        "&\x07 x",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("anchor{i}"), s.as_bytes());
    }
    // Scalars.
    for (i, s) in [
        "a\n b\n\n c",
        "'it''s'",
        "\"\\x41\\u00e9\\U0001F600\\N\\_\\L\\P\\e\\0\\a\\b\\t\\v\\f\\r\\n\\\"\\/\\\\ \"",
        "\"\\q\"",
        "\"\\xZZ\"",
        "\"\\ud800\"",
        "\"\\udc00\"",
        "\"\\U00110000\"",
        "\"\\",
        "\"\\x4",
        "\"\\u004",
        "\"\\U0000004",
        "'abc",
        "\"abc",
        "\"a\n b\n\n c\"",
        "'a\n b\n\n c'",
        "\"a\\\n b\"",
        "\"a\\\r\n b\"",
        "\"a \\\n  b\"",
        "\"\\ \"",
        "\"\\\t\"",
        "\"\\\u{85}\"",
        "\"\\\u{2028}\"",
        "\"a\\\u{2029}b\"",
        "|\n a\n b\n",
        "|2\n  a",
        "|+\n\n",
        "|-\n a",
        "|0\n a",
        "|10\n a",
        ">\n a\n\n b",
        "|1-\n x",
        "|-1\n x",
        "|--\n x",
        "|11\n x",
        "|1 1\n x",
        "|\t\n x",
        "| #c\n a",
        "|#c\n a",
        "|\n\n  a\n b",
        "|\n  a\n b",
        ">\n a\n  b\n c\n",
        ">+\n a\n\n\n",
        ">-\n a\n\n\n",
        "- |\n a\n- b",
        "a: |\n  b\n c: d",
        "- >\n\n  a\n\n  b\n\n- c",
        "|\n \t a",
        "|\n a\n\t b",
        "|\n\ta",
        "a: |\n\n\n\n b",
        "|\r\n a\r\n b\r\n",
        "|\n a\r\n b\r\r c",
        "|\n a\u{85}b\u{2028}c\u{2029}d",
        "|\n\u{85}a",
        "'",
        "\"",
        "''",
        "\"\"",
        "'\n'",
        "\"\n\"",
        "'a\n'",
        "' \n '",
        "\"\t\"",
        "'\t'",
        "'a\t\nb'",
        "\"a\t\n b\"",
        "a: 'b\n c: d",
        "a: \"b\n c: d",
        "a  \n b",
        "a #b",
        "a#b",
        "a:b",
        "a: b",
        "a :b",
        "a\t#b",
        "- a #b\n- c",
        "[a #b\n]",
        "[a#b]",
        "[a,#b\n]",
        "[a #b\n, c]",
        "{a: b #c\n}",
        "a: b #c\n",
        "a: b\n#c\nd: e",
        "x\n#c\ny",
        " #c",
        "\t#c",
        "a\n\t#c\nb",
        "- a\n\t- b",
        "a:\n\t- b",
        "a: \t b",
        "a:\tb",
        "\tb",
        "- \ta",
        "a: b\t\n",
        "[a,\tb]",
        " \t# c",
        "a:\n  b:\t c",
        "a:\n  \tb: c",
        "a:\n\tb: c",
        "\ta: b",
        " \ta: b",
        "? \ta",
        "? a\n: \tb",
        "a\t: b",
        "'a'\t: b",
        "[a]\t: b",
        "- a\t\n",
        "-\ta",
        "-\t\ta",
        "?\ta",
        ":\ta",
        "{a:\tb}",
        "{a\t: b}",
        "plain: with: colons",
        "url: http://x.y/z?a=b#c",
        "a: b:c",
        "a: b :c",
        "a:: b",
        "a: : b",
        "? a\n? b\n: c",
        "? a\n: b\n? c",
        "a: b\nc",
        "a: b\n c",
        "a: b\n  c: d",
        "a:\n  b\n  c",
        "a:\n  - b\n  c",
        "- a\n  b\n- c",
        "- a: b\n  c: d\n- e",
        "- a: b\n c: d",
        "-  a: b\n   c: d",
        "a:\n- b\n- c\nd: e",
        "a:\n - b\n- c",
        "a:\n- b\n - c",
        "a:\n  - b\n  - c\n - d",
        "{a: b,\n c: d}",
        "{a: b,\nc: d}",
        "[a,\nb]",
        "[\na\n]",
        "{\na: b\n}",
        "- [a,\n b]",
        "- [a,\nb]",
        "a: [b,\nc]",
        "a: [b,\n  c]",
        "a: [b,\n c]",
        "[a, b]: c",
        "{a: b}: c",
        "[a,\n b]: c",
        "? [a, b]\n: c",
        "[a]: b: c",
        "{a: b}: c: d",
        "a: {b: c}: d",
        "[a b, c d]",
        "[a\n b, c]",
        "{a b: c d}",
        "{\"a\":b}",
        "{\"a\": b}",
        "{'a':b}",
        "[\"a\":b]",
        "[\"a\" : b]",
        "{a:\"b\"}",
        "{a:'b'}",
        "[a:\"b\"]",
        "[a:b]",
        "[a: b]",
        "[a :b]",
        "{a :b}",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("scalar{i}"), s.as_bytes());
    }
    // Line breaks.
    let breaks: [(&str, &str); 6] = [
        ("lf", "\n"),
        ("cr", "\r"),
        ("crlf", "\r\n"),
        ("nel", "\u{85}"),
        ("ls", "\u{2028}"),
        ("ps", "\u{2029}"),
    ];
    for (n, b) in breaks {
        let templates = [
            "a{b}b{b}{b}c",
            "'a{b}b{b}{b}c'",
            "\"a{b}b{b}{b}c\"",
            "|{b} a{b} b{b}{b} c{b}",
            ">{b} a{b} b{b}{b} c{b}",
            "a: b{b}c: d{b}",
            "- a{b}- b{b}",
            "# c{b}a",
            "[a,{b}b]",
            "{a: b,{b}c: d}",
            "a:{b} - b{b} - c",
            "? a{b}: b",
            "--- a{b}...{b}--- b{b}",
            "%YAML 1.1{b}---{b}a",
            "!a{b}b",
            "&a{b}b",
            "a{b}{b}",
            "{b}{b}a",
            "'a\\{b}'",
            "\"a\\{b}b\"",
            "a{b} #c{b}b",
            "a: |{b}{b}{b}  b{b}c: d",
            "a: >{b} b{b}{b}  c{b}{b}d",
        ];
        for (i, t) in templates.iter().enumerate() {
            add(&format!("break-{n}-{i}"), t.replace("{b}", b).as_bytes());
        }
    }
    // Document markers.
    for (i, s) in [
        "---",
        "...",
        "--- a",
        "---a",
        "--- |\n x",
        "...\n...",
        "---\n---\n---",
        "a\n...\n---\nb",
        "--- # c",
        "... # c",
        "...x",
        "-\n--- ",
        "a\n--- b",
        "a\n---b",
        "a: |\n ---\n b",
        "'a\n---\nb'",
        "\"a\n...\nb\"",
        "'a\n ---\nb'",
        "- a\n---\n- b",
        "a:\n---\nb:",
        "[a\n---\n]",
        "{a\n...\n}",
        "--- ---",
        "--- ...",
        "... ---",
        "......",
        "------",
        "---\n...\n---\n...",
        "...\n---",
        "--- !a\n",
        "--- &a\n",
        "--- !a &b c",
        "--- - a",
        "--- a: b",
        "--- ? a",
        "--- [a]",
        "--- {a: b}",
        "---\ta",
        "---\r\na",
        "...\ta",
        "... \n",
        "...\r\n",
        "a\n...\n\n\nb",
        "a\n...\n# c\nb",
        "a\n...\n%YAML 1.1\n---\nb",
        "a\n---\n...\n",
        "a\n...\n...\n",
        "---\n\n---\n\n",
        "-- a",
        "..",
        "--",
        "---a: b",
        "--- a: b\n--- c: d",
        "---\na: b\n...\n---\nc: d\n...",
        "\u{feff}---\na",
        "a\n\u{feff}---\nb",
        "a\n...\n\u{feff}---\nb",
    ]
    .iter()
    .enumerate()
    {
        add(&format!("docmark{i}"), s.as_bytes());
    }
    // Deep nesting.
    for n in [100, 999, 1000, 1001, 1024, 2000, 10_000, 20_000, 100_000] {
        // The flow cases are quadratic in the C scanner too (the simple-key stack is walked per token), so they stop
        // at 10000 levels: the C's own nesting limit (1000) is exercised well before that.
        if n <= 10_000 {
            add(
                &format!("deep-flow-seq-{n}"),
                (rep("[", n) + &rep("]", n)).as_bytes(),
            );
            add(
                &format!("deep-flow-map-{n}"),
                (rep("{", n) + &rep("}", n)).as_bytes(),
            );
            add(&format!("deep-flow-seq-open-{n}"), rep("[", n).as_bytes());
            add(&format!("deep-flow-map-open-{n}"), rep("{", n).as_bytes());
            add(
                &format!("deep-flow-map-keys-{n}"),
                (rep("{a: ", n) + "x" + &rep("}", n)).as_bytes(),
            );
            add(
                &format!("deep-flow-mixed-{n}"),
                (rep("[{", n / 2) + &rep("}]", n / 2)).as_bytes(),
            );
        }
        add(&format!("deep-block-seq-{n}"), rep("- ", n).as_bytes());
        add(
            &format!("deep-block-map-{n}"),
            (rep("? ", n) + "a").as_bytes(),
        );
        add(
            &format!("deep-block-colon-{n}"),
            (rep("a: ", n) + "b").as_bytes(),
        );
    }
    for n in [10, 100, 600] {
        let mut s = String::new();
        for i in 0..n {
            s.push_str(&" ".repeat(i));
            s.push_str("a:\n");
        }
        s.push_str(&" ".repeat(n));
        s.push('b');
        add(&format!("deep-indent-map-{n}"), s.as_bytes());
        let mut s = String::new();
        for i in 0..n {
            s.push_str(&" ".repeat(i));
            s.push_str("-\n");
        }
        add(&format!("deep-indent-seq-{n}"), s.as_bytes());
    }
    add(
        "many-anchors",
        (0..3000)
            .map(|i| format!("- &a{i} x\n"))
            .collect::<String>()
            .as_bytes(),
    );
    add(
        "many-aliases",
        format!("- &a x\n{}", rep("- *a\n", 5000)).as_bytes(),
    );
    add(
        "alias-bomb",
        {
            let mut s = String::from("a: &a0 [x, x, x, x, x, x, x, x, x]\n");
            for i in 1..9 {
                s.push_str(&format!(
                    "b{i}: &a{i} [*a{}, *a{}, *a{}, *a{}, *a{}]\n",
                    i - 1,
                    i - 1,
                    i - 1,
                    i - 1,
                    i - 1
                ));
            }
            s
        }
        .as_bytes(),
    );
    add("recursive-alias", b"&a [*a]");
    add("recursive-alias-map", b"&a {a: *a}");
    // Sizes.
    for n in [
        1000, 1023, 1024, 1025, 1026, 2047, 2048, 2049, 4096, 65_535, 65_536, 70_000,
    ] {
        add(
            &format!("longkey-plain-{n}"),
            format!("{}: v\n", rep("k", n)).as_bytes(),
        );
        add(
            &format!("longkey-dq-{n}"),
            format!("\"{}\": v\n", rep("k", n)).as_bytes(),
        );
        add(
            &format!("longkey-explicit-{n}"),
            format!("? {}\n: v\n", rep("k", n)).as_bytes(),
        );
        add(
            &format!("longkey-flow-{n}"),
            format!("{{{}: v}}\n", rep("k", n)).as_bytes(),
        );
        add(
            &format!("longkey-flowseq-{n}"),
            format!("[{}: v]\n", rep("k", n)).as_bytes(),
        );
        add(
            &format!("longkey-multi-{n}"),
            format!("{}\n {}: v\n", rep("k", n / 2), rep("k", n / 2)).as_bytes(),
        );
        add(
            &format!("longtag-{n}"),
            format!("!{} x\n", rep("t", n)).as_bytes(),
        );
        add(
            &format!("longanchor-{n}"),
            format!("&{} x\n", rep("t", n)).as_bytes(),
        );
        add(
            &format!("longalias-{n}"),
            format!("- &{} x\n- *{}\n", rep("t", n), rep("t", n)).as_bytes(),
        );
    }
    for n in [100_000, 130_000] {
        add(&format!("longline-plain-{n}"), rep("x", n).as_bytes());
        add(
            &format!("longline-comment-{n}"),
            format!("# {}\na\n", rep("c", n)).as_bytes(),
        );
        add(
            &format!("longline-value-{n}"),
            format!("a: {}\n", rep("v", n)).as_bytes(),
        );
        add(
            &format!("longline-sq-{n}"),
            format!("'{}'\n", rep("v", n)).as_bytes(),
        );
        add(
            &format!("longline-dq-esc-{n}"),
            format!("\"{}\"\n", rep("\\n", n / 2)).as_bytes(),
        );
        add(
            &format!("longline-block-{n}"),
            format!("|\n {}\n", rep("v", n)).as_bytes(),
        );
        add(
            &format!("longline-spaces-{n}"),
            format!("{}a\n", rep(" ", n)).as_bytes(),
        );
        add(
            &format!("longline-words-{n}"),
            rep("word ", n / 5).as_bytes(),
        );
        add(
            &format!("longline-directive-{n}"),
            format!("%TAG !a! {}\n---\n", rep("p", n)).as_bytes(),
        );
        add(&format!("longline-nl-{n}"), rep("\n", n).as_bytes());
        add(&format!("longline-seq-{n}"), rep("- a\n", n / 4).as_bytes());
        add(
            &format!("longline-utf8-{n}"),
            rep("\u{e9}", n / 2).as_bytes(),
        );
        add(
            &format!("longline-utf8-4-{n}"),
            format!("a: {}\n", rep("\u{1F600}", n / 4)).as_bytes(),
        );
    }
    for (i, n) in [
        16_383, 16_384, 16_385, 32_767, 32_768, 49_151, 49_152, 49_153,
    ]
    .iter()
    .enumerate()
    {
        add(
            &format!("rawbuf-edge-{i}"),
            format!("a: {}\n", rep("x", *n)).as_bytes(),
        );
        add(
            &format!("rawbuf-edge-nl-{i}"),
            format!("{}\n", rep("a\n", *n / 2)).as_bytes(),
        );
        add(
            &format!("rawbuf-edge-u{i}"),
            format!("a: {}\n", rep("\u{e9}", *n)).as_bytes(),
        );
        add(
            &format!("rawbuf-edge-u3-{i}"),
            format!("a: {}\n", rep("\u{20ac}", *n)).as_bytes(),
        );
        add(
            &format!("rawbuf-edge-u4-{i}"),
            format!("a: {}\n", rep("\u{1F600}", *n)).as_bytes(),
        );
        let mut s = rep("a", n - 1);
        s.push('\u{e9}');
        s.push_str("\n- b\n");
        add(&format!("rawbuf-edge-split2-{i}"), s.as_bytes());
        let mut s = rep("a", n - 1);
        s.push('\u{1F600}');
        s.push_str("\n- b\n");
        add(&format!("rawbuf-edge-split4-{i}"), s.as_bytes());
    }
    // BOMs, NULs, encodings.
    let mut add_bytes: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ab = |name: &str, data: Vec<u8>| add_bytes.push((name.to_string(), data));
    ab("bom-utf8", b"\xef\xbb\xbfa: b\n".to_vec());
    ab("bom-utf8-only", b"\xef\xbb\xbf".to_vec());
    ab("bom-utf8-twice", b"\xef\xbb\xbf\xef\xbb\xbfa: b\n".to_vec());
    ab("bom-utf8-mid", b"a: b\n\xef\xbb\xbfc: d\n".to_vec());
    ab("bom-utf8-mid-scalar", b"a\xef\xbb\xbfb".to_vec());
    ab("bom-utf8-in-quotes", b"\"a\xef\xbb\xbfb\"".to_vec());
    ab("bom-utf8-in-comment", b"# \xef\xbb\xbf\na".to_vec());
    ab("bom-utf8-doc-start", b"a\n...\n\xef\xbb\xbf---\nb".to_vec());
    ab("bom-utf8-partial1", b"\xef".to_vec());
    ab("bom-utf8-partial2", b"\xef\xbb".to_vec());
    ab("bom-utf8-partial-then-a", b"\xef\xbbX".to_vec());
    ab(
        "bom-utf16le",
        vec![0xff, 0xfe, b'a', 0, b':', 0, b' ', 0, b'b', 0, b'\n', 0],
    );
    ab(
        "bom-utf16be",
        vec![0xfe, 0xff, 0, b'a', 0, b':', 0, b' ', 0, b'b', 0, b'\n'],
    );
    ab("bom-utf16le-only", vec![0xff, 0xfe]);
    ab("bom-utf16be-only", vec![0xfe, 0xff]);
    ab("bom-utf16le-odd", vec![0xff, 0xfe, b'a', 0, b'b']);
    ab("bom-utf16be-odd", vec![0xfe, 0xff, 0, b'a', b'b']);
    ab("bom-utf16-1byte", vec![0xff]);
    ab("bom-utf16-1byte-fe", vec![0xfe]);
    ab("bom-utf32le", vec![0xff, 0xfe, 0, 0, b'a', 0, 0, 0]);
    ab("bom-utf32be", vec![0, 0, 0xfe, 0xff, 0, 0, 0, b'a']);
    ab("bom-utf16le-twice", vec![0xff, 0xfe, 0xff, 0xfe, b'a', 0]);
    ab(
        "bom-utf16le-mid",
        vec![0xff, 0xfe, b'a', 0, 0xff, 0xfe, b'b', 0],
    );
    ab(
        "bom-utf16be-mid",
        vec![0xfe, 0xff, 0, b'a', 0xfe, 0xff, 0, b'b'],
    );
    ab(
        "utf16le-nobom",
        vec![b'a', 0, b':', 0, b' ', 0, b'b', 0, b'\n', 0],
    );
    ab(
        "utf16be-nobom",
        vec![0, b'a', 0, b':', 0, b' ', 0, b'b', 0, b'\n'],
    );
    ab(
        "utf16le-surrogate-pair",
        vec![0xff, 0xfe, 0x3d, 0xd8, 0x00, 0xde],
    );
    ab(
        "utf16be-surrogate-pair",
        vec![0xfe, 0xff, 0xd8, 0x3d, 0xde, 0x00],
    );
    ab("utf16le-lone-high", vec![0xff, 0xfe, 0x00, 0xd8]);
    ab(
        "utf16le-lone-high-then-a",
        vec![0xff, 0xfe, 0x00, 0xd8, b'a', 0],
    );
    ab("utf16le-lone-low", vec![0xff, 0xfe, 0x00, 0xdc, b'a', 0]);
    ab(
        "utf16le-high-high-low",
        vec![0xff, 0xfe, 0x00, 0xd8, 0x00, 0xd8, 0x00, 0xdc],
    );
    ab("utf16le-truncated-pair", vec![0xff, 0xfe, 0x3d, 0xd8]);
    ab(
        "utf16le-truncated-pair-1",
        vec![0xff, 0xfe, 0x3d, 0xd8, 0x00],
    );
    ab(
        "utf16le-d800-dbff",
        vec![0xff, 0xfe, 0x00, 0xd8, 0xff, 0xdb],
    );
    ab(
        "utf16le-dc00-dfff",
        vec![0xff, 0xfe, 0x00, 0xdc, 0xff, 0xdf],
    );
    ab("utf16be-lone-high", vec![0xfe, 0xff, 0xd8, 0x00, 0, b'a']);
    ab("utf16be-lone-low", vec![0xfe, 0xff, 0xdc, 0x00, 0, b'a']);
    ab("utf16le-fffe", vec![0xff, 0xfe, 0xfe, 0xff]);
    ab("utf16le-ffff", vec![0xff, 0xfe, 0xff, 0xff, b'a', 0]);
    ab("utf16le-nul", vec![0xff, 0xfe, 0, 0, b'a', 0]);
    ab("utf16le-c1", vec![0xff, 0xfe, 0x85, 0, b'a', 0]);
    ab("utf16le-9f", vec![0xff, 0xfe, 0x9f, 0, b'a', 0]);
    ab("utf16le-a0", vec![0xff, 0xfe, 0xa0, 0, b'a', 0]);
    ab("utf16le-d7ff", vec![0xff, 0xfe, 0xff, 0xd7]);
    ab("utf16le-e000", vec![0xff, 0xfe, 0x00, 0xe0]);
    ab("utf16le-fffd", vec![0xff, 0xfe, 0xfd, 0xff]);
    ab("utf16le-fdd0", vec![0xff, 0xfe, 0xd0, 0xfd]);
    ab(
        "utf16le-1f600-ctl",
        vec![0xff, 0xfe, 0x3d, 0xd8, 0x00, 0xde, 0x01, 0x00],
    );
    ab("nul-only", vec![0]);
    ab("nul-mid", b"a\0b".to_vec());
    ab("nul-end", b"a: b\0\n".to_vec());
    ab("nul-after", b"a\0".to_vec());
    ab("nul-start", b"\0a".to_vec());
    ab("nul-padded", b"a: b\n\0\0\0\0".to_vec());
    ab("nul-in-quotes", b"\"a\0b\"".to_vec());
    ab("nul-in-comment", b"# \0\na".to_vec());
    ab("nul-in-block", b"|\n a\0b\n".to_vec());
    ab("nul-after-doc", b"a\n...\n\0".to_vec());
    // Invalid UTF-8.
    let bad: [(&str, &[u8]); 34] = [
        ("c0-80", b"\xc0\x80"),
        ("c1-bf", b"\xc1\xbf"),
        ("e0-80-80", b"\xe0\x80\x80"),
        ("e0-9f-bf", b"\xe0\x9f\xbf"),
        ("f0-80-80-80", b"\xf0\x80\x80\x80"),
        ("f0-8f-bf-bf", b"\xf0\x8f\xbf\xbf"),
        ("f8-88-80-80-80", b"\xf8\x88\x80\x80\x80"),
        ("fc-84-80-80-80-80", b"\xfc\x84\x80\x80\x80\x80"),
        ("ed-a0-80", b"\xed\xa0\x80"),
        ("ed-bf-bf", b"\xed\xbf\xbf"),
        ("f4-90-80-80", b"\xf4\x90\x80\x80"),
        ("f5", b"\xf5\x80\x80\x80"),
        ("ff", b"\xff"),
        ("fe", b"\xfe"),
        ("80", b"\x80"),
        ("bf", b"\xbf"),
        ("trunc-c3", b"a\xc3"),
        ("trunc-e2-82", b"a\xe2\x82"),
        ("trunc-f0-9f-98", b"a\xf0\x9f\x98"),
        ("mid-e2-82", b"a\xe2\x82b"),
        ("mid-c3-ascii", b"a\xc3b"),
        ("cont-after-ascii", b"a\x80b"),
        ("two-lead", b"\xc3\xc3\xa9"),
        ("e2-ascii-ascii", b"\xe2ab"),
        ("fffe", b"\xef\xbf\xbe"),
        ("ffff", b"\xef\xbf\xbf"),
        ("fdd0", b"\xef\xb7\x90"),
        ("1fffe", b"\xf0\x9f\xbf\xbe"),
        ("10ffff", b"\xf4\x8f\xbf\xbf"),
        ("2028-in-plain", b"a\xe2\x80\xa8b"),
        ("80-c2", b"\xc2\x80"),
        ("9f-c2", b"\xc2\x9f"),
        ("a0-c2", b"\xc2\xa0"),
        ("85-c2", b"\xc2\x85"),
    ];
    for (n, b) in bad {
        for (ctx, pre, post) in [
            ("bare", &b""[..], &b""[..]),
            ("plain", b"a: ", b"\n"),
            ("dq", b"\"", b"\""),
            ("sq", b"'", b"'"),
            ("comment", b"# ", b"\na"),
            ("block", b"|\n ", b"\n"),
            ("key", b"", b": v\n"),
            ("tag", b"!", b" x"),
            ("anchor", b"&", b" x"),
        ] {
            let mut d = pre.to_vec();
            d.extend_from_slice(b);
            d.extend_from_slice(post);
            ab(&format!("badutf8-{n}-{ctx}"), d);
        }
    }
    for (name, data) in add_bytes {
        v.push(Input::new(format!("edge/{name}"), data));
    }
    // Control characters in every position.
    let ctx: [(&str, &str, &str); 12] = [
        ("bare", "", ""),
        ("plain", "a", "b"),
        ("key", "key", ": v\n"),
        ("value", "k: v", "w\n"),
        ("dq", "\"a", "b\""),
        ("sq", "'a", "b'"),
        ("comment", "# a", "b\nc"),
        ("block", "|\n a", "b\n"),
        ("flow", "[a", "b]"),
        ("directive", "%YAML 1.1", "\n---\n"),
        ("start", "", "a"),
        ("end", "a", ""),
    ];
    let mut ctrl: Vec<u32> = (0..0x20).collect();
    ctrl.extend([
        0x7f, 0x80, 0x84, 0x85, 0x86, 0x9f, 0xa0, 0xfeff, 0xfffe, 0xffff, 0xfffd, 0x2028, 0x2029,
        0xe000, 0xd7ff, 0x10000, 0x10ffff, 0xfdd0,
    ]);
    for c in ctrl {
        let Some(ch) = char::from_u32(c) else {
            continue;
        };
        for (n, pre, post) in ctx {
            v.push(Input::new(
                format!("edge/ctl-{c:04x}-{n}"),
                format!("{pre}{ch}{post}").into_bytes(),
            ));
        }
    }
    v
}

/// The base corpus: suite, C repo inputs, edge inputs.
pub fn base_corpus() -> Vec<Input> {
    let mut v = suite_inputs();
    v.extend(c_repo_inputs());
    v.extend(edge_inputs());
    v
}

/// The base corpus plus UTF-16 re-encodings of the suite and the small edge/C inputs.
pub fn corpus_with_reencodings() -> Vec<Input> {
    let base = base_corpus();
    let small: Vec<Input> = base
        .iter()
        .filter(|i| i.data.len() < 20_000)
        .cloned()
        .collect();
    let mut v = base;
    v.extend(reencodings(&small));
    v
}

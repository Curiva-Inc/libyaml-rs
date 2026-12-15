//! Seed inputs.

use std::fs;
use std::path::{Path, PathBuf};

/// Hand-written seeds that exercise every construct.
pub fn builtin() -> Vec<Vec<u8>> {
    let texts: &[&str] = &[
        "",
        "a",
        "- a\n- b\n- [c, d]\n- {e: f}\n",
        "key: value\nother:\n  - 1\n  - 2\n  - nested: {a: b, c: [d]}\n",
        "%YAML 1.1\n%TAG !e! tag:example.com,2000:app/\n---\n!e!foo \"bar\"\n...\n",
        "--- &a [*a, b]\n--- !!str 'x'\n--- |\n  literal\n  text\n--- >\n  folded\n  text\n",
        "? complex key\n: complex value\n? [a, b]\n: {c: d}\n",
        "\"double \\x41 \\u263A \\U0001F600 \\n \\\n  continued\"\n",
        "'single ''quoted'' text'\n",
        "plain scalar\n  continued # comment\n",
        "!<tag:yaml.org,2002:str> !local &anc value\n",
        "a: &x 1\nb: *x\nc: !!int '3'\n",
        "- ? a\n  : b\n- - nested\n  - seq\n-\n- ~\n",
        "---\n---\n...\n...\n",
        "{a: 1, b: , : c, ? d}\n",
        "[a, b: c, ? d : e, f]\n",
        "k: |+\n  keep\n\n\nj: >-\n  strip\n",
        "\u{feff}bom: yes\n",
        "tab:\tvalue\n\tindented: no\n",
        "a: \"\\0\\a\\b\\t\\v\\f\\r\\e\\ \\\"\\/\\\\\\N\\_\\L\\P\"\n",
        "- !!binary |\n  R0lGODlhDAAMAIQAAP\n",
        "%TAG !! tag:example.com,2000:\n--- !!x y\n",
        "!<%C0%80> x\n",
        "!a%00b x\n",
        "%TAG !p! %00zz\n--- !p!q x\n",
    ];
    texts.iter().map(|t| t.as_bytes().to_vec()).collect()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == ".git") || depth > 3 {
                continue;
            }
            walk(&p, out, depth + 1);
        } else if p.file_name().is_some_and(|n| n == "in.yaml") {
            out.push(p);
        }
    }
}

/// Seeds: the built-in set plus every `in.yaml` of `$YAML_TEST_SUITE` (default
/// `<repo>/third_party/yaml-test-suite`) if it exists.
pub fn load() -> Vec<Vec<u8>> {
    let mut v = builtin();
    let root = std::env::var_os("YAML_TEST_SUITE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/yaml-test-suite")
        });
    let mut files = Vec::new();
    walk(&root, &mut files, 0);
    for f in files {
        if let Ok(data) = fs::read(&f) {
            v.push(data);
        }
    }
    v
}

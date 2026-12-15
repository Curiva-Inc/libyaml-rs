//! No `yaml_*` symbol may be defined by the C objects: everything must be `c_yaml_*`.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn no_unprefixed_yaml_symbols() {
    if Command::new("nm").arg("--version").output().is_err() {
        eprintln!("nm not found: skipping");
        return;
    }
    let out = PathBuf::from(yaml_oracle::OUT_DIR);
    let lib = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("libyaml_c_oracle")
                && p.extension().is_some_and(|e| e == "a")
        })
        .expect("static C library not found in OUT_DIR");
    let output = Command::new("nm")
        .arg("--defined-only")
        .arg(&lib)
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    let (mut prefixed, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let (Some(_addr), Some(kind), Some(name)) = (it.next(), it.next(), it.next()) else {
            continue;
        };
        if !kind.chars().next().unwrap().is_ascii_alphabetic() {
            continue;
        }
        if name.starts_with("c_yaml_") {
            prefixed += 1;
        } else if name.contains("yaml_") {
            bad.push(line.to_string());
        }
    }
    assert!(bad.is_empty(), "unprefixed yaml_ symbols defined: {bad:#?}");
    assert!(prefixed > 50, "only {prefixed} c_yaml_ symbols found");
    // Every renamed identifier that is a function the Rust declarations use must exist.
    for must in [
        "c_yaml_parser_scan",
        "c_yaml_emitter_dump",
        "c_yaml_malloc",
        "c_yaml_string_extend",
        "c_yaml_queue_extend",
    ] {
        assert!(text.contains(must), "{must} not defined");
    }
}

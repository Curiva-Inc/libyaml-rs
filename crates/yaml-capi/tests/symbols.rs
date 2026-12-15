//! Every function declared with YAML_DECLARE in yaml.h, plus the non-static internals the C library exports,
//! must be defined in the staticlib (checked with `nm -g`) and in the cdylib when it exists.

mod common;

use std::collections::HashSet;
use std::process::Command;

/// The exported internals of src/api.c, src/reader.c and src/scanner.c that are not declared in yaml.h.
const INTERNALS: &[&str] = &[
    "yaml_malloc",
    "yaml_realloc",
    "yaml_free",
    "yaml_strdup",
    "yaml_parser_update_buffer",
    "yaml_parser_fetch_more_tokens",
    "yaml_string_extend",
    "yaml_string_join",
    "yaml_stack_extend",
    "yaml_queue_extend",
];

fn declared_functions() -> Vec<String> {
    let header = std::fs::read_to_string(common::include_dir().join("yaml.h")).unwrap();
    let lines: Vec<&str> = header.lines().collect();
    let mut names = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("YAML_DECLARE(") {
            let next = lines[i + 1];
            let name: String = next
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            assert!(
                name.starts_with("yaml_"),
                "unexpected declaration after {line}: {next}"
            );
            names.push(name);
        }
    }
    names
}

fn defined_symbols(lib: &std::path::Path) -> Option<HashSet<String>> {
    let out = Command::new("nm")
        .args(["-g", "--defined-only"])
        .arg(lib)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(
        text.lines()
            .filter_map(|l| l.split_whitespace().last())
            .map(str::to_string)
            .collect(),
    )
}

#[test]
fn every_yaml_h_function_is_exported() {
    let mut want = declared_functions();
    // 2 version + token_delete + 10 event initializers + event_delete + 9 document + 9 parser + 16 emitter.
    assert_eq!(
        want.len(),
        48,
        "header parse found only {} functions",
        want.len()
    );
    want.extend(INTERNALS.iter().map(|s| s.to_string()));
    let lib = common::staticlib();
    let Some(defined) = defined_symbols(lib) else {
        eprintln!("SKIPPED: `nm` is not available");
        return;
    };
    let missing: Vec<_> = want.iter().filter(|n| !defined.contains(*n)).collect();
    assert!(
        missing.is_empty(),
        "missing from {}: {:?}",
        lib.display(),
        missing
    );
    eprintln!("{} symbols present in {}", want.len(), lib.display());

    // The shared object too (cargo builds it with the staticlib).
    let so = lib.with_file_name("libyaml_rs.so");
    if so.exists() {
        let defined = defined_symbols(&so).unwrap_or_default();
        let missing: Vec<_> = want.iter().filter(|n| !defined.contains(*n)).collect();
        assert!(
            missing.is_empty(),
            "missing from {}: {:?}",
            so.display(),
            missing
        );
    }
}

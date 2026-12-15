//! `cargo xtask fuzz [iterations]`: the std-only fuzz loops of `yaml-fuzz` (parser, emitter, round trips), built with
//! the `fuzzcheck` profile (release speed, overflow checks and debug assertions on), fixed seeds, run in parallel.
//!
//! `iterations` is the number per target (default 100000), split evenly over the fixed seeds. Findings (panics,
//! hangs, round-trip mismatches) are written to `target/fuzz-findings/`; any finding makes the command fail.

use crate::util::{root, run, Result};
use std::process::Command;

const TARGETS: &[&str] = &["parser", "emitter", "roundtrip"];
const SEEDS: &[u64] = &[1, 2, 3, 4];

pub fn fuzz(args: &[String]) -> Result<()> {
    let per_target: u64 = match args {
        [] => 100_000,
        [n] => n
            .replace('_', "")
            .parse()
            .map_err(|_| format!("not a number: {n}"))?,
        _ => return Err("usage: cargo xtask fuzz [iterations-per-target]".to_string()),
    };
    let root = root();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    // yaml-fuzz's default `oracle` feature re-checks round-trip failures against the original C (oracle/libyaml).
    run(Command::new(&cargo).current_dir(&root).args([
        "build",
        "--profile",
        "fuzzcheck",
        "-p",
        "yaml-fuzz",
    ]))?;
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let exe = target_dir.join("fuzzcheck/yaml-fuzz");
    let findings = target_dir.join("fuzz-findings");
    let each = per_target.div_ceil(SEEDS.len() as u64);

    let mut children = Vec::new();
    for t in TARGETS {
        for seed in SEEDS {
            let child = Command::new(&exe)
                .args([
                    t,
                    "--iterations",
                    &each.to_string(),
                    "--seed",
                    &seed.to_string(),
                ])
                .arg("--findings")
                .arg(&findings)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
            children.push((*t, *seed, child));
        }
    }
    let mut bad = 0;
    let mut total = 0;
    for (t, seed, child) in children {
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        for line in stdout.lines() {
            println!("{line}");
        }
        for line in stderr.lines().filter(|l| {
            l.starts_with("PANIC") || l.starts_with("MISMATCH") || l.starts_with("HANG")
        }) {
            eprintln!("[{t} seed {seed}] {line}");
        }
        total += each;
        if !out.status.success() {
            bad += 1;
            eprintln!("[{t} seed {seed}] FAILED: {}", out.status);
        }
    }
    println!(
        "fuzz: {total} iterations in {} runs, {bad} failing; findings dir {}",
        TARGETS.len() * SEEDS.len(),
        findings.display()
    );
    if bad > 0 {
        return Err(format!("{bad} fuzz run(s) failed"));
    }
    Ok(())
}

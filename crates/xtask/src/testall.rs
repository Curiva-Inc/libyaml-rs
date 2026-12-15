//! `cargo xtask test-all [--quick] [--keep-going] [--skip STAGE]...`: the whole workspace gate. Stages, in order:
//! `fmt`, `clippy`, `tests`, `upstream`, `fuzz`. The first failing stage stops the run unless `--keep-going`.

use crate::util::{root, Result};
use std::process::Command;
use std::time::Instant;

const STAGES: &[&str] = &["fmt", "clippy", "tests", "upstream", "fuzz"];

fn cargo() -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(root());
    c
}

fn stage_command(stage: &str, quick: bool) -> Command {
    let mut c = cargo();
    match stage {
        "fmt" => {
            c.args(["fmt", "--all", "--check"]);
        }
        "clippy" => {
            c.args([
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]);
        }
        "tests" => {
            c.args(["test", "--workspace"]);
        }
        "upstream" => {
            c.args(["run", "--release", "-p", "xtask", "--", "upstream-tests"]);
            if quick {
                c.arg("--quick");
            }
        }
        "fuzz" => {
            // Overflow checks and debug assertions on (see the `fuzzcheck` profile in the workspace Cargo.toml).
            let iterations = if quick { "2000" } else { "20000" };
            c.args([
                "run",
                "--profile",
                "fuzzcheck",
                "-p",
                "yaml-fuzz",
                "--bin",
                "yaml-fuzz",
                "--",
                "all",
                "--iterations",
                iterations,
                "--findings",
            ]);
            c.arg(root().join("target/test-all-fuzz-findings"));
        }
        other => unreachable!("unknown stage {other}"),
    }
    c
}

pub fn test_all(args: &[String]) -> Result<()> {
    let mut quick = false;
    let mut keep_going = false;
    let mut skip: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--keep-going" => keep_going = true,
            "--skip" => {
                let s = it.next().ok_or("--skip needs a stage name")?;
                if !STAGES.contains(&s.as_str()) {
                    return Err(format!("unknown stage {s} (stages: {})", STAGES.join(" ")));
                }
                skip.push(s.clone());
            }
            other => return Err(format!("unknown option {other}")),
        }
    }

    let mut results: Vec<(&str, Option<bool>, f64)> = Vec::new();
    let mut stopped = false;
    for &stage in STAGES {
        if skip.iter().any(|s| s == stage) || stopped {
            results.push((stage, None, 0.0));
            continue;
        }
        println!("\n=== test-all: {stage} ===");
        let t = Instant::now();
        let ok = stage_command(stage, quick)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        results.push((stage, Some(ok), t.elapsed().as_secs_f64()));
        if !ok && !keep_going {
            stopped = true;
        }
    }

    println!(
        "\n=== test-all summary{} ===",
        if quick { " (quick)" } else { "" }
    );
    let mut failed = 0;
    for (stage, r, secs) in &results {
        let word = match r {
            Some(true) => "ok",
            Some(false) => {
                failed += 1;
                "FAILED"
            }
            None => "not run",
        };
        println!("  {stage:<9} {word:<8} {secs:>7.1}s");
    }
    if failed > 0 {
        return Err(format!("test-all: {failed} stage(s) failed"));
    }
    if results
        .iter()
        .any(|(s, r, _)| r.is_none() && !skip.iter().any(|k| k == s))
    {
        return Err("test-all: stages were not run".to_string());
    }
    println!("test-all: OK");
    Ok(())
}

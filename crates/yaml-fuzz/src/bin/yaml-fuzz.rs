//! `yaml-fuzz parser|emitter|roundtrip|all [--iterations N] [--seed S] [--max-len BYTES] [--findings DIR]`

use std::process::ExitCode;
use yaml_fuzz::run::{run, Config, Target};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let which = args.next().unwrap_or_else(|| "all".to_string());
    let targets: Vec<Target> = match which.as_str() {
        "parser" => vec![Target::Parser],
        "emitter" => vec![Target::Emitter],
        "roundtrip" => vec![Target::Roundtrip],
        "all" => vec![Target::Parser, Target::Emitter, Target::Roundtrip],
        other => {
            eprintln!("usage: yaml-fuzz parser|emitter|roundtrip|all [--iterations N] [--seed S] [--max-len N] [--findings DIR] (got {other})");
            return ExitCode::from(2);
        }
    };
    let mut iterations = 100_000u64;
    let mut seed = 1u64;
    let mut max_len = 1usize << 18;
    let mut findings = std::path::PathBuf::from("fuzz-findings");
    while let Some(a) = args.next() {
        let mut val = |name: &str| {
            args.next()
                .unwrap_or_else(|| panic!("{name} needs a value"))
        };
        match a.as_str() {
            "--iterations" => iterations = val("--iterations").parse().expect("number"),
            "--seed" => seed = val("--seed").parse().expect("number"),
            "--max-len" => max_len = val("--max-len").parse().expect("number"),
            "--findings" => findings = val("--findings").into(),
            other => {
                eprintln!("unknown argument {other}");
                return ExitCode::from(2);
            }
        }
    }
    let mut bad = false;
    for t in targets {
        let mut cfg = Config::new(t);
        cfg.iterations = iterations;
        cfg.seed = seed;
        cfg.max_len = max_len;
        cfg.findings_dir = findings.clone();
        let started = std::time::Instant::now();
        let s = run(&cfg);
        println!(
            "{}: {} iterations (seed {}), {} panics, {} round trips compared, {} mismatches, {} more identical to the C library, {} MiB of input, {:.1}s",
            t.name(),
            s.iterations,
            seed,
            s.panics,
            s.checked,
            s.mismatches,
            s.explained_by_c,
            s.bytes >> 20,
            started.elapsed().as_secs_f64()
        );
        bad |= s.panics > 0 || s.mismatches > 0;
    }
    if bad {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

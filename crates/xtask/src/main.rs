//! `cargo xtask <command>`: the repository's developer and test tooling. Nothing here is part of the port.

mod cbuild;
mod corpus;
mod fetch;
mod fuzz;
mod proc;
mod testall;
mod upstream;
mod util;

use std::process::ExitCode;
use util::Result;

type Cmd = fn(&[String]) -> Result<()>;

const COMMANDS: &[(&str, Cmd, &str)] = &[
    (
        "fetch-oracle",
        fetch::oracle,
        "original C libyaml 0.2.5 -> oracle/libyaml",
    ),
    (
        "fetch-testsuite",
        fetch::testsuite,
        "yaml-test-suite data branch -> third_party/yaml-test-suite",
    ),
    (
        "build-c",
        cbuild::build_c,
        "original C libyaml 0.2.5 + tests/*.c programs -> target/c-ref",
    ),
    (
        "build-capi-tests",
        cbuild::build_capi_tests,
        "tests/*.c compiled unchanged against yaml-capi -> target/c-rs",
    ),
    (
        "fuzz",
        fuzz::fuzz,
        "std-loop fuzzing of parser, emitter and round trips [iterations per target]",
    ),
    (
        "upstream-tests",
        upstream::upstream_tests,
        "libyaml's test programs: C vs C-on-Rust-capi vs Rust ports [--quick]",
    ),
    (
        "test-all",
        testall::test_all,
        "whole-workspace gate: fmt, clippy -D warnings, tests, upstream-tests, fuzz smoke [--quick] [--keep-going] [--skip STAGE]",
    ),
];

fn usage() {
    eprintln!("usage: cargo xtask <command> [args]\n\ncommands:");
    for (n, _, d) in COMMANDS {
        eprintln!("  {n:<26} {d}");
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else {
        usage();
        return ExitCode::from(2);
    };
    if matches!(cmd.as_str(), "-h" | "--help" | "help") {
        usage();
        return ExitCode::SUCCESS;
    }
    match COMMANDS.iter().find(|(n, _, _)| n == cmd) {
        Some((_, f, _)) => match f(rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(msg) => {
                eprintln!("error: {msg}");
                ExitCode::from(1)
            }
        },
        None => {
            usage();
            eprintln!("error: unknown command: {cmd}");
            ExitCode::from(2)
        }
    }
}

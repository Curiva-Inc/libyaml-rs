//! `cargo xtask <command>`: the repository's developer and test tooling. Nothing here is part of the port.

mod fetch;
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

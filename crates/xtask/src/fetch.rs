//! The `fetch-*` commands: pinned third-party sources into the git-ignored `oracle/` and `third_party/`.

use crate::util::*;
use std::fs;
use std::process::Command;

/// The original C libyaml 0.2.5 into `oracle/libyaml` (read-only; never edit it).
pub fn oracle(args: &[String]) -> Result<()> {
    if !args.is_empty() {
        return Err(format!("fetch-oracle: takes no arguments (got {args:?})"));
    }
    // Tag 0.2.5 is an annotated tag: object 65d19898a301b817261003b00d1dcef00895a7b4,
    // peeled commit 2c891fc7a770e8ba2fec34fc6b545c672beb37e6.
    const TAG: &str = "0.2.5";
    const COMMIT: &str = "2c891fc7a770e8ba2fec34fc6b545c672beb37e6";
    let here = root();
    let dest = here.join("oracle/libyaml");
    if dest.join(".git").is_dir() {
        let _ = succeeds(git(&dest).args(["fetch", "-q", "origin", "--tags"]));
    } else {
        fs::create_dir_all(here.join("oracle")).map_err(|e| format!("mkdir oracle: {e}"))?;
        run(Command::new("git")
            .args(["clone", "-q", "https://github.com/yaml/libyaml.git"])
            .arg(&dest))?;
    }
    run(git(&dest).args(["checkout", "-q", TAG]))?;
    let got = rev_parse(&dest)?;
    if got != COMMIT {
        return Err(format!(
            "libyaml {TAG} resolved to {got}, expected {COMMIT}"
        ));
    }
    println!("oracle at {got} ({TAG})");
    Ok(())
}

/// The yaml-test-suite `data` branch into `third_party/yaml-test-suite` (test corpus only).
pub fn testsuite(args: &[String]) -> Result<()> {
    if !args.is_empty() {
        return Err(format!(
            "fetch-testsuite: takes no arguments (got {args:?})"
        ));
    }
    let here = root();
    let dest = here.join("third_party/yaml-test-suite");
    if dest.join(".git").is_dir() {
        run(git(&dest).args(["fetch", "-q", "origin", "data"]))?;
        run(git(&dest).args(["checkout", "-q", "FETCH_HEAD"]))?;
    } else {
        fs::create_dir_all(here.join("third_party")).map_err(|e| format!("mkdir: {e}"))?;
        run(Command::new("git")
            .args([
                "clone",
                "-q",
                "--branch",
                "data",
                "--depth",
                "1",
                "https://github.com/yaml/yaml-test-suite.git",
            ])
            .arg(&dest))?;
    }
    println!("yaml-test-suite (data) at {}", rev_parse(&dest)?);
    Ok(())
}

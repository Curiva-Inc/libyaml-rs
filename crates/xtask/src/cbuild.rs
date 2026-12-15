//! `build-c` and `build-capi-tests`: the original C programs, linked against the original C library and against
//! the Rust C-ABI library.

use crate::util::{root, run, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PROGRAMS: &[&str] = &[
    "run-scanner",
    "run-parser",
    "run-loader",
    "run-emitter",
    "run-dumper",
    "run-parser-test-suite",
    "run-emitter-test-suite",
    "example-reformatter",
    "example-reformatter-alt",
    "example-deconstructor",
    "example-deconstructor-alt",
    "test-version",
    "test-reader",
];

pub fn c_ref_dir() -> PathBuf {
    root().join("target/c-ref")
}

pub fn c_rs_dir() -> PathBuf {
    root().join("target/c-rs")
}

fn libyaml_dir() -> Result<PathBuf> {
    let d = root().join("oracle/libyaml");
    if !d.join("src/api.c").exists() {
        return Err(format!(
            "{} is missing: run `cargo xtask fetch-oracle` first",
            d.display()
        ));
    }
    Ok(d)
}

fn cc() -> String {
    std::env::var("CC").unwrap_or_else(|_| "cc".to_string())
}

/// Builds libyaml 0.2.5 (static) and every tests/*.c program against it into `target/c-ref/`.
pub fn build_c(_args: &[String]) -> Result<()> {
    let lib = libyaml_dir()?;
    let out = c_ref_dir();
    let obj = out.join("obj");
    std::fs::create_dir_all(&obj).map_err(|e| e.to_string())?;

    // Compile from the oracle directory with relative paths so `__FILE__` (assert messages) is `src/api.c`.
    let mut sources: Vec<String> = std::fs::read_dir(lib.join("src"))
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".c"))
        .collect();
    sources.sort();
    let mut objects = Vec::new();
    for s in &sources {
        let o = obj.join(s.replace(".c", ".o"));
        run(Command::new(cc())
            .current_dir(&lib)
            .args([
                "-O2",
                "-w",
                "-c",
                "-DYAML_VERSION_MAJOR=0",
                "-DYAML_VERSION_MINOR=2",
                "-DYAML_VERSION_PATCH=5",
                "-DYAML_VERSION_STRING=\"0.2.5\"",
                "-DYAML_DECLARE_STATIC",
                "-Iinclude",
            ])
            .arg("-o")
            .arg(&o)
            .arg(format!("src/{s}")))?;
        objects.push(o);
    }
    let archive = out.join("libyaml.a");
    let _ = std::fs::remove_file(&archive);
    run(Command::new("ar").arg("rcs").arg(&archive).args(&objects))?;
    compile_tests(
        &lib,
        &out,
        &archive,
        &["-DYAML_DECLARE_STATIC", "-I../include"],
        &[],
    )?;
    println!(
        "build-c: libyaml 0.2.5 and {} programs in {}",
        PROGRAMS.len(),
        out.display()
    );
    Ok(())
}

fn compile_tests(
    lib: &Path,
    out: &Path,
    archive: &Path,
    cflags: &[&str],
    ldflags: &[&str],
) -> Result<()> {
    let tests = lib.join("tests");
    for p in PROGRAMS {
        run(Command::new(cc())
            .current_dir(&tests)
            .args(["-O2", "-w"])
            .args(cflags)
            .arg("-o")
            .arg(out.join(p))
            .arg(format!("{p}.c"))
            .arg(archive)
            .args(ldflags))?;
    }
    Ok(())
}

/// Builds `yaml-capi` (release) and compiles every tests/*.c program unchanged against it into `target/c-rs/`.
pub fn build_capi_tests(_args: &[String]) -> Result<()> {
    let lib = libyaml_dir()?;
    let root = root();
    run(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .current_dir(&root)
            .args(["build", "--release", "-p", "yaml-capi"]),
    )?;
    let archive = ["libyaml_rs.a", "libyaml_capi.a", "libyaml.a"]
        .iter()
        .map(|n| root.join("target/release").join(n))
        .find(|p| p.exists())
        .ok_or("no static library (libyaml_rs.a) in target/release after building yaml-capi")?;
    let include = root.join("crates/yaml-capi/include");
    if !include.join("yaml.h").exists() {
        return Err(format!("{} is missing", include.join("yaml.h").display()));
    }
    let out = c_rs_dir();
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let inc = format!("-I{}", include.display());
    compile_tests(
        &lib,
        &out,
        &archive,
        &[&inc, "-DYAML_DECLARE_STATIC"],
        &["-lpthread", "-ldl", "-lm"],
    )?;
    println!(
        "build-capi-tests: {} programs against {} in {}",
        PROGRAMS.len(),
        archive.display(),
        out.display()
    );
    Ok(())
}

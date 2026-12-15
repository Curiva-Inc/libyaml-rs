//! Shared helpers for the integration tests: locating/building the staticlib and compiling C programs.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn include_dir() -> PathBuf {
    manifest_dir().join("include")
}

/// `target/<profile>` of the running test binary: the nearest ancestor of the executable named after a profile
/// (cargo's build-dir layout varies between versions: `target/debug/deps/x` or `target/debug/build/<pkg>/<hash>/out/x`).
fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    exe.ancestors()
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n == "debug" || n == "release")
        })
        .expect("no debug/release ancestor of the test executable")
        .to_path_buf()
}

/// Path of `libyaml_rs.a`, building it with cargo (once per test binary) so that it is current.
pub fn staticlib() -> &'static Path {
    static LIB: OnceLock<PathBuf> = OnceLock::new();
    LIB.get_or_init(|| {
        let dir = profile_dir();
        let release = dir.file_name().is_some_and(|n| n == "release");
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let mut cmd = Command::new(cargo);
        cmd.args(["build", "-p", "yaml-capi"])
            .current_dir(manifest_dir());
        if release {
            cmd.arg("--release");
        }
        let status = cmd.status().expect("run cargo build");
        assert!(status.success(), "cargo build -p yaml-capi failed");
        let lib = dir.join("libyaml_rs.a");
        assert!(lib.exists(), "missing {}", lib.display());
        lib
    })
}

pub fn scratch_dir(name: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "yaml-capi-tests-{}-{}-{}",
        std::process::id(),
        n,
        name
    ));
    std::fs::create_dir_all(&d).expect("mkdir scratch");
    d
}

/// Compiles `source` (a C file) against `include/yaml.h` and the staticlib; returns the executable path.
pub fn compile_c(source: &Path, out_dir: &Path, extra_args: &[&str]) -> PathBuf {
    let stem = source.file_stem().unwrap().to_string_lossy().to_string();
    let exe = out_dir.join(&stem);
    let out = Command::new("cc")
        .arg("-std=gnu99")
        .arg("-Wall")
        .arg("-I")
        .arg(include_dir())
        .arg(source)
        .args(extra_args)
        .arg(staticlib())
        .args([
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ])
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run cc");
    assert!(
        out.status.success(),
        "cc failed for {}:\n{}{}",
        source.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    exe
}

pub fn run(exe: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(exe).args(args).output().expect("run program");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

/// Directory of the original C library (`oracle/libyaml`), if it is available.
pub fn oracle_dir() -> Option<PathBuf> {
    let d = manifest_dir().join("../../oracle/libyaml");
    d.join("src/api.c").exists().then_some(d)
}

/// Compiles `source` together with the original C library sources (the reference implementation).
pub fn compile_c_with_oracle(source: &Path, out_dir: &Path) -> Option<PathBuf> {
    let oracle = oracle_dir()?;
    let stem = source.file_stem().unwrap().to_string_lossy().to_string();
    let exe = out_dir.join(format!("{stem}-oracle"));
    let mut cmd = Command::new("cc");
    cmd.args([
        "-std=gnu99",
        "-w",
        "-DYAML_VERSION_MAJOR=0",
        "-DYAML_VERSION_MINOR=2",
        "-DYAML_VERSION_PATCH=5",
    ])
    .arg("-DYAML_VERSION_STRING=\"0.2.5\"")
    .arg("-I")
    .arg(oracle.join("include"))
    .arg("-I")
    .arg(oracle.join("src"))
    .arg("-I")
    .arg(source.parent().unwrap())
    .arg(source);
    for f in [
        "api", "reader", "scanner", "parser", "loader", "writer", "emitter", "dumper",
    ] {
        cmd.arg(oracle.join(format!("src/{f}.c")));
    }
    cmd.arg("-o").arg(&exe);
    let out = cmd.output().expect("run cc");
    assert!(
        out.status.success(),
        "cc (oracle) failed for {}:\n{}",
        source.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    Some(exe)
}

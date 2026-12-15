//! Running the test programs: separate stdout/stderr reader threads (no pipe deadlocks), a timeout, and an exit
//! status that tells signals from exit codes.

use std::ffi::OsString;
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Exit(i32),
    Signal(i32),
    Timeout,
    SpawnError(String),
}

impl Status {
    pub fn describe(&self) -> String {
        match self {
            Status::Exit(c) => format!("exit {c}"),
            Status::Signal(s) => format!("signal {s}"),
            Status::Timeout => "timeout".to_string(),
            Status::SpawnError(e) => format!("spawn error: {e}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub status: Status,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Outcome {
    /// A glibc `assert()` abort (or a deliberate `abort()`): SIGABRT.
    pub fn aborted(&self) -> bool {
        self.status == Status::Signal(6)
    }

    /// Timeouts, spawn failures and every signal but SIGABRT.
    pub fn crashed(&self) -> bool {
        matches!(
            self.status,
            Status::Timeout | Status::SpawnError(_) | Status::Signal(_)
        ) && !self.aborted()
    }
}

const CAP: usize = 256 << 20;

fn drain<R: Read + Send + 'static>(mut r: R) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = vec![0u8; 64 << 10];
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if out.len() < CAP {
                        out.extend_from_slice(&chunk[..n]);
                    }
                }
            }
        }
        out
    })
}

/// Runs `bin` with `argv[0] = argv0` (so usage messages do not depend on where the binary lives).
pub fn run(
    bin: &Path,
    argv0: &str,
    args: &[OsString],
    stdin: Option<&Path>,
    cwd: &Path,
    timeout: Duration,
) -> Outcome {
    let mut cmd = Command::new(bin);
    cmd.arg0(argv0)
        .args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match stdin {
        Some(p) => match std::fs::File::open(p) {
            Ok(f) => {
                cmd.stdin(Stdio::from(f));
            }
            Err(e) => {
                return Outcome {
                    status: Status::SpawnError(format!("stdin {}: {e}", p.display())),
                    stdout: vec![],
                    stderr: vec![],
                }
            }
        },
        None => {
            cmd.stdin(Stdio::null());
        }
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Outcome {
                status: Status::SpawnError(format!("{}: {e}", bin.display())),
                stdout: vec![],
                stderr: vec![],
            }
        }
    };
    let out_t = drain(child.stdout.take().expect("piped"));
    let err_t = drain(child.stderr.take().expect("piped"));
    let start = Instant::now();
    let mut nap = Duration::from_micros(200);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                break match (st.code(), st.signal()) {
                    (Some(c), _) => Status::Exit(c),
                    (None, Some(s)) => Status::Signal(s),
                    _ => Status::Exit(-1),
                }
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    // Our own child: safe to kill.
                    let _ = child.kill();
                    let _ = child.wait();
                    break Status::Timeout;
                }
                std::thread::sleep(nap);
                nap = (nap * 2).min(Duration::from_millis(5));
            }
            Err(e) => break Status::SpawnError(e.to_string()),
        }
    };
    Outcome {
        status,
        stdout: out_t.join().unwrap_or_default(),
        stderr: err_t.join().unwrap_or_default(),
    }
}

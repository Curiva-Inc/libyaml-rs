//! Test harness plumbing: panic guard, findings saved for reproduction, parallel stage runner with summary line.

use std::cell::RefCell;
use std::fmt::Debug;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once};

thread_local! {
    static LAST_PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Installs a panic hook that records the message instead of printing it (a port panic is reported as a mismatch).
pub fn install_quiet_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_default();
            let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "<non-string panic>".to_string()
            };
            LAST_PANIC.with(|p| *p.borrow_mut() = format!("{msg} at {loc}"));
        }));
    });
}

/// Runs `f`; a panic becomes `Err("PANIC: ...")`. A panic in the port is always a failure.
pub fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    install_quiet_panic_hook();
    catch_unwind(AssertUnwindSafe(f))
        .map_err(|_| format!("PANIC: {}", LAST_PANIC.with(|p| p.borrow().clone())))
}

/// `{:?}` shortened to `max` characters.
pub fn short<T: Debug + ?Sized>(v: &T) -> String {
    let s = format!("{v:?}");
    let max = 700;
    if s.chars().count() > max {
        let head: String = s.chars().take(max).collect();
        format!("{head}...(+{} chars)", s.chars().count() - max)
    } else {
        s
    }
}

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

static FINDINGS_SAVED: AtomicUsize = AtomicUsize::new(0);

/// Saves `data` and `description` under `fuzz-findings/` for reproduction (at most 300 files per process).
pub fn save_finding(kind: &str, data: &[u8], description: &str) {
    if FINDINGS_SAVED.fetch_add(1, Ordering::Relaxed) >= 300 {
        return;
    }
    let dir = crate_dir().join("fuzz-findings");
    let _ = std::fs::create_dir_all(&dir);
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.iter().chain(description.as_bytes()) {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    let base = dir.join(format!("{kind}-{h:016x}"));
    let _ = std::fs::write(base.with_extension("bin"), data);
    let _ = std::fs::write(base.with_extension("txt"), description);
}

/// Case outcome: compared, or not comparable (for instance the C constructors refused an event).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Compared,
    NotComparable,
}

/// Accumulates the results of one stage and prints `stage X: N cases compared, M mismatches`.
pub struct Stage {
    pub name: &'static str,
    compared: AtomicUsize,
    skipped: AtomicUsize,
    mismatches: AtomicUsize,
    failures: Mutex<Vec<String>>,
    stop: AtomicBool,
}

const MAX_MISMATCHES: usize = 25;

impl Stage {
    pub fn new(name: &'static str) -> Stage {
        install_quiet_panic_hook();
        Stage {
            name,
            compared: AtomicUsize::new(0),
            skipped: AtomicUsize::new(0),
            mismatches: AtomicUsize::new(0),
            failures: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        }
    }

    pub fn record(&self, case: &str, r: Result<Outcome, String>) {
        match r {
            Ok(Outcome::Compared) => {
                self.compared.fetch_add(1, Ordering::Relaxed);
            }
            Ok(Outcome::NotComparable) => {
                self.skipped.fetch_add(1, Ordering::Relaxed);
            }
            Err(msg) => {
                self.compared.fetch_add(1, Ordering::Relaxed);
                let n = self.mismatches.fetch_add(1, Ordering::Relaxed);
                if n < MAX_MISMATCHES {
                    self.failures
                        .lock()
                        .unwrap()
                        .push(format!("[{case}] {msg}"));
                }
                if n + 1 >= MAX_MISMATCHES {
                    self.stop.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Runs `f` over all items on all cores (big stacks: the port and the C recurse on deep documents).
    pub fn run_all<T: Sync>(
        &self,
        items: &[T],
        name: impl Fn(&T) -> String + Sync,
        f: impl Fn(&T) -> Result<Outcome, String> + Sync,
    ) {
        let next = AtomicUsize::new(0);
        let trace = env_flag("YAML_DIFFTEST_TRACE");
        let threads = env_usize(
            "YAML_DIFFTEST_THREADS",
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(20),
        );
        std::thread::scope(|s| {
            for _ in 0..threads {
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(s, || loop {
                        if self.stopped() {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        if trace {
                            eprintln!("TRACE {} {}", self.name, name(item));
                        }
                        let started = std::time::Instant::now();
                        let r = f(item);
                        if trace {
                            eprintln!("DONE {} {}", self.name, name(item));
                        }
                        let took = started.elapsed();
                        if took.as_secs() >= 3 {
                            println!(
                                "  slow case ({:.1}s) in stage {}: {}",
                                took.as_secs_f64(),
                                self.name,
                                name(item)
                            );
                        }
                        self.record(&name(item), r);
                    })
                    .unwrap();
            }
        });
    }

    /// Prints the summary line and fails (panics) on any mismatch.
    pub fn finish(self) {
        let compared = self.compared.load(Ordering::Relaxed);
        let mism = self.mismatches.load(Ordering::Relaxed);
        let skipped = self.skipped.load(Ordering::Relaxed);
        let stopped = if self.stopped() {
            " (stopped early)"
        } else {
            ""
        };
        let skip = if skipped > 0 {
            format!(", {skipped} not comparable")
        } else {
            String::new()
        };
        println!(
            "stage {}: {} cases compared, {} mismatches{}{}",
            self.name, compared, mism, skip, stopped
        );
        let failures = self.failures.into_inner().unwrap();
        assert!(
            skipped == 0,
            "stage {}: {} cases were not comparable (a skipped case counts as a failure)",
            self.name,
            skipped
        );
        if mism > 0 {
            for f in failures.iter().take(10) {
                println!("  MISMATCH {f}");
            }
            panic!(
                "stage {}: {} mismatches (first: {})",
                self.name,
                mism,
                failures.first().cloned().unwrap_or_default()
            );
        }
    }
}

/// An env-var number with a default.
pub fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

pub fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false)
}

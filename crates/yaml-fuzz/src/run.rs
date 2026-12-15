//! The fuzz driver: iterations, panic capture, watchdog, crash files.

use crate::{corpus, mutate::mutate, roundtrip, targets, Rng};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Parser,
    Emitter,
    Roundtrip,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::Parser => "parser",
            Target::Emitter => "emitter",
            Target::Roundtrip => "roundtrip",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub target: Target,
    pub seed: u64,
    pub iterations: u64,
    /// Maximum size of a generated input in bytes (one iteration in 300; the others stay under 4096).
    pub max_len: usize,
    /// A single iteration taking longer than this is reported as a hang and aborts the run.
    pub hang_seconds: u64,
    pub findings_dir: PathBuf,
}

impl Config {
    pub fn new(target: Target) -> Config {
        Config {
            target,
            seed: 1,
            iterations: 100_000,
            max_len: 1 << 18,
            hang_seconds: 60,
            findings_dir: PathBuf::from("fuzz-findings"),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Summary {
    pub iterations: u64,
    pub panics: u64,
    /// Round-trip comparisons made / round trips that did not hold (roundtrip target only).
    pub checked: u64,
    pub mismatches: u64,
    /// Round trips that fail the same way in the original C library (needs `--features oracle`).
    pub explained_by_c: u64,
    pub bytes: u64,
}

static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

fn install_hook() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("{info}");
        if let Ok(mut g) = LAST_PANIC.lock() {
            *g = msg;
        }
    }));
}

fn save(cfg: &Config, kind: &str, iter: u64, data: &[u8], note: &str) {
    let _ = fs::create_dir_all(&cfg.findings_dir);
    let stem = format!(
        "{}-{}-seed{}-iter{}",
        cfg.target.name(),
        kind,
        cfg.seed,
        iter
    );
    let _ = fs::write(cfg.findings_dir.join(format!("{stem}.bin")), data);
    let _ = fs::write(cfg.findings_dir.join(format!("{stem}.txt")), note);
}

/// Runs the configured number of iterations; the target runs on a thread with a large stack.
pub fn run(cfg: &Config) -> Summary {
    install_hook();
    let cfg2 = cfg.clone();
    std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || run_inner(&cfg2))
        .expect("spawn fuzz thread")
        .join()
        .expect("fuzz thread panicked outside the target")
}

fn run_inner(cfg: &Config) -> Summary {
    let mut rng = Rng::new(cfg.seed);
    let seeds = corpus::load();
    let mut summary = Summary::default();

    // Watchdog: aborts the process if one iteration hangs, after saving the input.
    let current: Arc<Mutex<(u64, Instant, Vec<u8>)>> =
        Arc::new(Mutex::new((0, Instant::now(), Vec::new())));
    let done = Arc::new(AtomicBool::new(false));
    {
        let current = current.clone();
        let done = done.clone();
        let cfg = cfg.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(1));
                let g = current.lock().unwrap();
                if g.1.elapsed() > Duration::from_secs(cfg.hang_seconds) && !g.2.is_empty() {
                    save(&cfg, "hang", g.0, &g.2, "iteration exceeded the hang limit");
                    eprintln!(
                        "HANG in iteration {} (input saved to {})",
                        g.0,
                        cfg.findings_dir.display()
                    );
                    std::process::exit(3);
                }
            }
        });
    }

    for iter in 0..cfg.iterations {
        let base = rng.pick(&seeds);
        let data = if rng.chance(10) {
            base.clone()
        } else {
            // Mostly small inputs (throughput), now and then one up to the full limit (deep nesting, long scalars).
            let cap = if rng.chance(300) {
                cfg.max_len
            } else {
                cfg.max_len.min(4096)
            };
            mutate(&mut rng, base, &seeds, cap)
        };
        {
            let mut g = current.lock().unwrap();
            *g = (iter, Instant::now(), data.clone());
        }
        let mut local = rng.clone();
        // Advance the main rng so that the next iteration differs even though `local` is consumed by the target.
        rng.next_u64();
        let target = cfg.target;
        let mut rt = roundtrip::Stats::default();
        let mut mismatch = None;
        let result = catch_unwind(AssertUnwindSafe(|| match target {
            Target::Parser => targets::parser_target(&data, &mut local),
            Target::Emitter => targets::emitter_target(&data, &mut local),
            Target::Roundtrip => {
                mismatch = roundtrip::roundtrip_target(&data, &mut local, &mut rt);
            }
        }));
        summary.checked += rt.checked;
        summary.mismatches += rt.mismatches;
        summary.explained_by_c += rt.explained_by_c;
        if let Some(m) = rt.sample_explained {
            if summary.explained_by_c <= 3 {
                save(cfg, "c-identical", iter, &data, &m);
            }
        }
        if let Some(m) = mismatch {
            if summary.mismatches <= 20 {
                let head: String = m.lines().next().unwrap_or("").chars().take(300).collect();
                eprintln!("MISMATCH in iteration {iter}: {head}");
                save(cfg, "mismatch", iter, &data, &m);
            }
        }
        summary.iterations += 1;
        summary.bytes += data.len() as u64;
        if result.is_err() {
            summary.panics += 1;
            let msg = LAST_PANIC.lock().map(|g| g.clone()).unwrap_or_default();
            eprintln!("PANIC in iteration {iter}: {msg}");
            save(cfg, "panic", iter, &data, &msg);
        }
        if (iter + 1) % 50_000 == 0 {
            eprintln!(
                "[{}] {} iterations, {} panics, {} MiB fed",
                cfg.target.name(),
                iter + 1,
                summary.panics,
                summary.bytes >> 20
            );
        }
    }
    done.store(true, Ordering::Relaxed);
    summary
}

//! The slice of C stdio and `assert()` the tests/ programs observably depend on.
//!
//! The C programs write through `printf`/`fwrite` to `stdout`, which is fully buffered when it is not a terminal and
//! whose buffer is *not* flushed by `abort()`. Several programs `assert()` right after printing, so the bytes that
//! reach the pipe depend on glibc's buffering. [`put`] reproduces `_IO_new_file_xsputn` for a fully buffered stream.

use std::io::Write;
use std::sync::{Mutex, OnceLock};

struct CStdout {
    buf: Vec<u8>,
    cap: usize,
    allocated: bool,
}

static STDOUT: Mutex<CStdout> = Mutex::new(CStdout {
    buf: Vec::new(),
    cap: 0,
    allocated: false,
});
static PROG: OnceLock<String> = OnceLock::new();

/// The buffer size glibc picks for stdout (`_IO_file_doallocate`): `st_blksize` when it is in `(0, BUFSIZ)`, else
/// `BUFSIZ` (8192).
fn block_size() -> usize {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata("/proc/self/fd/1") {
        Ok(m) => {
            let blk = m.blksize() as usize;
            if blk > 0 && blk < 8192 {
                blk
            } else {
                8192
            }
        }
        Err(_) => 4096,
    }
}

fn deliver(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let so = std::io::stdout();
    let mut so = so.lock();
    // Like C, ignore write errors (EPIPE and friends).
    let _ = so.write_all(bytes);
    let _ = so.flush();
}

/// `fwrite(bytes, 1, len, stdout)` / one piece of a `printf`.
pub fn put(s: &[u8]) {
    let mut st = STDOUT.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = s;
    let mut to_do = s.len();
    let avail = if st.allocated {
        st.cap - st.buf.len()
    } else {
        0
    };
    if avail > 0 {
        let c = avail.min(to_do);
        st.buf.extend_from_slice(&s[..c]);
        s = &s[c..];
        to_do -= c;
    }
    if to_do > 0 {
        if !st.allocated {
            st.cap = block_size();
            st.allocated = true;
        }
        let full = std::mem::take(&mut st.buf);
        deliver(&full);
        let cap = st.cap;
        let do_write = to_do - if cap >= 128 { to_do % cap } else { 0 };
        if do_write > 0 {
            deliver(&s[..do_write]);
        }
        st.buf.extend_from_slice(&s[do_write..]);
    }
}

/// `printf` with Rust formatting.
pub fn print(args: std::fmt::Arguments<'_>) {
    put(std::fmt::format(args).as_bytes());
}

/// `fflush(stdout)`.
pub fn flush() {
    let mut st = STDOUT.lock().unwrap_or_else(|e| e.into_inner());
    let full = std::mem::take(&mut st.buf);
    deliver(&full);
}

/// `fprintf(stderr, ...)`: stderr is unbuffered.
pub fn eput(s: &[u8]) {
    let se = std::io::stderr();
    let mut se = se.lock();
    let _ = se.write_all(s);
    let _ = se.flush();
}

/// `fprintf(stderr, ...)` with Rust formatting.
pub fn eprint(args: std::fmt::Arguments<'_>) {
    eput(std::fmt::format(args).as_bytes());
}

/// `printf!("...", args)`.
#[macro_export]
macro_rules! cprintf {
    ($($arg:tt)*) => { $crate::cstdio::print(format_args!($($arg)*)) };
}

/// `fprintf(stderr, ...)`.
#[macro_export]
macro_rules! ceprintf {
    ($($arg:tt)*) => { $crate::cstdio::eprint(format_args!($($arg)*)) };
}

/// Returns from `main`/`exit`: flushes stdout, then exits with `code`.
pub fn exit(code: i32) -> ! {
    flush();
    std::process::exit(code)
}

/// `abort()`: the stdout buffer is lost.
pub fn abort() -> ! {
    std::process::abort()
}

/// The program's short name (glibc `__progname`).
pub fn prog_name() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("")
}

/// A failed `assert()`: glibc's message on stderr, then `abort()`.
pub fn assert_fail(file: &str, line: u32, func: &str, expr: &str) -> ! {
    let prog = prog_name();
    let sep = if prog.is_empty() { "" } else { ": " };
    eprint(format_args!(
        "{prog}{sep}{file}:{line}: {func}: Assertion `{expr}' failed.\n"
    ));
    abort()
}

/// `assert(cond)` as compiled in the C program `file` (never with NDEBUG).
#[macro_export]
macro_rules! c_assert {
    ($cond:expr, $file:expr, $line:expr, $func:expr, $text:expr) => {
        if !($cond) {
            $crate::cstdio::assert_fail($file, $line, $func, $text)
        }
    };
}

/// The command-line arguments as raw bytes (C `argv`).
pub fn args() -> Vec<Vec<u8>> {
    use std::os::unix::ffi::OsStringExt;
    std::env::args_os().map(|a| a.into_vec()).collect()
}

/// Entry point of every bin: runs `main_fn(argv)` like C `main` and exits with its return value, flushing stdout
/// (`exit` semantics) unless the program aborted.
pub fn run(file_stem: &str, main_fn: fn(&[Vec<u8>]) -> i32) -> ! {
    let _ = file_stem;
    let argv = args();
    let short = argv
        .first()
        .map(|a| {
            let s = String::from_utf8_lossy(a).into_owned();
            s.rsplit('/').next().unwrap_or("").to_string()
        })
        .unwrap_or_default();
    let _ = PROG.set(short);
    let code = main_fn(&argv);
    exit(code)
}

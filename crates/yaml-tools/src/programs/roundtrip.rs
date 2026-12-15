//! Code shared by run-emitter.c and run-dumper.c: the option loop and `print_output`.

use crate::cstdio;
use crate::cutil::{cstr, fopen_rb};
use crate::{c_assert, cprintf};
use std::io::Read;

pub const BUFFER_SIZE: usize = 65536;

/// The line numbers of a program's `print_output` asserts.
pub struct PrintLines {
    pub file: &'static str,
    pub fopen: u32,
    pub ferror: u32,
    pub fwrite: u32,
    /// "event" or "document".
    pub what: &'static str,
}

/// `print_output(name, buffer, size, count)`; always returns 0 like the C function.
pub fn print_output(pl: &PrintLines, name: &[u8], buffer: &[u8], size: usize, count: i64) -> i32 {
    if count >= 0 {
        cprintf!("FAILED (at the {} #{})\nSOURCE:\n", pl.what, count + 1);
    }
    let file = fopen_rb(name);
    c_assert!(file.is_some(), pl.file, pl.fopen, "print_output", "file");
    let mut file = file.unwrap();
    let mut total: i64 = 0;
    let mut data = vec![0u8; BUFFER_SIZE];
    loop {
        // fread(data, 1, BUFFER_SIZE, file)
        let mut n = 0;
        let mut err = false;
        while n < BUFFER_SIZE {
            match file.read(&mut data[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => {
                    err = true;
                    break;
                }
            }
        }
        c_assert!(!err, pl.file, pl.ferror, "print_output", "!ferror(file)");
        if n == 0 {
            break;
        }
        cstdio::put(&data[..n]);
        total += n as i64;
        if n < BUFFER_SIZE {
            break; // feof
        }
    }
    let _ = pl.fwrite;
    drop(file);
    cprintf!("#### (length: {})\n", total);
    cstdio::put(b"OUTPUT:\n");
    cstdio::put(cstr(buffer));
    cprintf!("#### (length: {})\n", size);
    0
}

/// The `-c` / `-u` option loop of run-emitter and run-dumper (which edits `argv` in place). `Err(code)` is an early
/// `return code`.
pub fn parse_options(argv: &[Vec<u8>]) -> Result<(bool, bool, Vec<Vec<u8>>), i32> {
    let mut argv: Vec<Vec<u8>> = argv.to_vec();
    let mut canonical = false;
    let mut unicode = false;
    let mut number = 1;
    while number < argv.len() {
        let a = cstr(&argv[number]).to_vec();
        if a == b"-c" {
            canonical = true;
        } else if a == b"-u" {
            unicode = true;
        } else if a.first() == Some(&b'-') {
            cstdio::put(b"Unknown option: '");
            cstdio::put(&a);
            cstdio::put(b"'\n");
            return Err(0);
        }
        if a.first() == Some(&b'-') {
            argv.remove(number);
        } else {
            number += 1;
        }
    }
    if argv.len() < 2 {
        cstdio::put(b"Usage: ");
        cstdio::put(cstr(&argv[0]));
        cstdio::put(b" [-c] [-u] file1.yaml ...\n");
        return Err(0);
    }
    Ok((canonical, unicode, argv))
}

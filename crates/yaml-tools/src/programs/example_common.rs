//! The option loop and help text shared (verbatim in the C) by the example programs.

use crate::cstdio;
use crate::cutil::cstr;
use crate::cprintf;

pub struct Opts {
    pub canonical: bool,
    pub unicode: bool,
}

pub struct Stdout;

impl std::io::Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        cstdio::put(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Parses `-h/--help`, `-c/--canonical`, `-u/--unicode`. `Err(code)` is an early `return code`. `help_text` is the
/// body printed by `--help` after the program name placeholders.
pub fn options(argv: &[Vec<u8>], help_prefix: &str, help_suffix: &str) -> Result<Opts, i32> {
    let mut help = false;
    let mut canonical = false;
    let mut unicode = false;
    for k in 1..argv.len() {
        let a = cstr(&argv[k]);
        if a == b"-h" || a == b"--help" {
            help = true;
        } else if a == b"-c" || a == b"--canonical" {
            canonical = true;
        } else if a == b"-u" || a == b"--unicode" {
            unicode = true;
        } else {
            cstdio::eput(b"Unrecognized option: ");
            cstdio::eput(a);
            cstdio::eput(b"\nTry `");
            cstdio::eput(cstr(&argv[0]));
            cstdio::eput(b" --help` for more information.\n");
            return Err(1);
        }
    }
    if help {
        let a0 = cstr(&argv[0]);
        cstdio::put(a0);
        cprintf!("{}", help_prefix);
        cstdio::put(a0);
        cprintf!("{}", help_suffix);
        return Err(0);
    }
    Ok(Opts { canonical, unicode })
}

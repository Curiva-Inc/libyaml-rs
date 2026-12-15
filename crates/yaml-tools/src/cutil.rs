//! C string and file helpers with the semantics the original programs rely on.

use std::fs::File;
use std::io::Read;

/// The bytes of a C string: everything before the first NUL.
pub fn cstr(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(n) => &b[..n],
        None => b,
    }
}

/// `strcmp(a, b) == 0` for two NUL-terminated (or slice-terminated) strings.
pub fn strcmp_eq(a: &[u8], b: &[u8]) -> bool {
    cstr(a) == cstr(b)
}

/// `strncmp(a, b, n) == 0`; bytes past the end of a slice read as NUL.
pub fn strncmp_eq(a: &[u8], b: &[u8], n: usize) -> bool {
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return false;
        }
        if x == 0 {
            return true;
        }
    }
    true
}

/// `yaml_check_utf8` (src/api.c): accepts surrogates and code points up to 0x1FFFFF, rejects overlong forms.
pub fn check_utf8(b: &[u8]) -> bool {
    let end = b.len();
    let mut p = 0;
    while p < end {
        let octet = b[p];
        let (width, mut value) = if octet & 0x80 == 0x00 {
            (1usize, (octet & 0x7F) as u32)
        } else if octet & 0xE0 == 0xC0 {
            (2, (octet & 0x1F) as u32)
        } else if octet & 0xF0 == 0xE0 {
            (3, (octet & 0x0F) as u32)
        } else if octet & 0xF8 == 0xF0 {
            (4, (octet & 0x07) as u32)
        } else {
            (0, 0)
        };
        if width == 0 || p + width > end {
            return false;
        }
        for k in 1..width {
            let o = b[p + k];
            if o & 0xC0 != 0x80 {
                return false;
            }
            value = (value << 6) + (o & 0x3F) as u32;
        }
        let ok = width == 1
            || (width == 2 && value >= 0x80)
            || (width == 3 && value >= 0x800)
            || (width == 4 && value >= 0x10000);
        if !ok {
            return false;
        }
        p += width;
    }
    true
}

/// Bytes that passed [`check_utf8`] as a `String`. The library's string fields are `String`, so the few byte
/// strings `yaml_check_utf8` accepts but Rust rejects (surrogates, values above U+10FFFF) become U+FFFD.
pub fn to_string(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `fopen(path, "rb")`.
pub fn fopen_rb(path: &[u8]) -> Option<File> {
    use std::os::unix::ffi::OsStrExt;
    File::open(std::ffi::OsStr::from_bytes(path)).ok()
}

/// What `yaml_file_read_handler` sees: `fread` fills the whole buffer unless end of file; an I/O error fails the
/// call (the handler returns `!ferror(file)`).
pub struct FreadReader<R: Read>(pub R);

impl<R: Read> Read for FreadReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut n = 0;
        while n < buf.len() {
            match self.0.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(n)
    }
}

/// A parser input reading `file` the way `yaml_parser_set_input_file` does.
pub fn file_input<R: Read + 'static>(r: R) -> FreadReader<R> {
    FreadReader(r)
}

/// The whole of a file as fread loops would see it (read errors end the data, as a NULL `fgets`).
pub fn read_all<R: Read>(mut r: R) -> Vec<u8> {
    let mut v = Vec::new();
    let _ = r.read_to_end(&mut v);
    v
}

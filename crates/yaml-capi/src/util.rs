//! Small shared helpers: panic guards, interned problem strings, UTF-8 checks, enum/mark conversions.

use crate::structs::*;
use libc::{c_char, c_int};
use std::collections::HashMap;
use std::ffi::CString;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

/// The `problem` text left behind when a panic is caught at the C boundary.
/// DEVIATION: the C library has no such error; a panic inside the port is reported as `YAML_MEMORY_ERROR`.
pub(crate) const PANIC_PROBLEM: &str = "internal error: panic";

/// Runs `f`; a panic becomes `default`.
pub(crate) fn guard<T>(default: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

/// Interns a `&'static str` as a NUL-terminated C string with a stable address that lives for the whole process.
/// The problem/context texts of the library are a small fixed set, so the table stays tiny.
pub(crate) fn intern(s: &'static str) -> *const c_char {
    static TABLE: OnceLock<Mutex<HashMap<&'static str, CString>>> = OnceLock::new();
    let table = TABLE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut table = table.lock().unwrap_or_else(|e| e.into_inner());
    let entry = table.entry(s).or_insert_with(|| {
        // A problem text never contains NUL; fall back to an empty string rather than panic.
        CString::new(s).unwrap_or_default()
    });
    // The CString's heap buffer does not move when the map reallocates, and entries are never removed.
    entry.as_ptr()
}

pub(crate) fn intern_opt(s: Option<&'static str>) -> *const c_char {
    s.map_or(std::ptr::null(), intern)
}

/// C: `yaml_check_utf8` (src/api.c): the C library's notion of valid UTF-8. It accepts surrogates and code points
/// above U+10FFFF, unlike `std::str::from_utf8`.
pub(crate) fn check_utf8(bytes: &[u8]) -> bool {
    let end = bytes.len();
    let mut p = 0usize;
    while p < end {
        let octet = bytes[p];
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
            let o = bytes[p + k];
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

/// The bytes of a NUL-terminated C string (without the NUL).
pub(crate) unsafe fn cstr_bytes<'a>(p: *const yaml_char_t) -> &'a [u8] {
    // SAFETY: `p` is non-NULL and NUL-terminated by the caller's contract.
    unsafe { std::slice::from_raw_parts(p, libc::strlen(p as *const c_char)) }
}

/// `p[..len]`, with a NULL pointer allowed for `len == 0`.
pub(crate) unsafe fn raw_bytes<'a>(p: *const u8, len: usize) -> &'a [u8] {
    if p.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: the caller guarantees `len` readable bytes at `p`.
        unsafe { std::slice::from_raw_parts(p, len) }
    }
}

/// UTF-8 check for the strings the Rust types hold as `String` (anchors, handles, scalar values): stricter than C.
/// DEVIATION: a string that the C check accepts but Rust rejects (encoded surrogate, > U+10FFFF) is refused.
pub(crate) fn to_string(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

pub(crate) fn mark_to_c(m: yaml::Mark) -> yaml_mark_t {
    yaml_mark_t {
        index: m.index,
        line: m.line,
        column: m.column,
    }
}

pub(crate) fn mark_from_c(m: yaml_mark_t) -> yaml::Mark {
    yaml::Mark {
        index: m.index,
        line: m.line,
        column: m.column,
    }
}

pub(crate) fn encoding_from_c(v: c_int) -> yaml::Encoding {
    match v {
        1 => yaml::Encoding::Utf8,
        2 => yaml::Encoding::Utf16Le,
        3 => yaml::Encoding::Utf16Be,
        _ => yaml::Encoding::Any,
    }
}

pub(crate) fn break_from_c(v: c_int) -> yaml::Break {
    match v {
        1 => yaml::Break::Cr,
        2 => yaml::Break::Ln,
        3 => yaml::Break::CrLn,
        _ => yaml::Break::Any,
    }
}

pub(crate) fn scalar_style_from_c(v: c_int) -> yaml::ScalarStyle {
    match v {
        1 => yaml::ScalarStyle::Plain,
        2 => yaml::ScalarStyle::SingleQuoted,
        3 => yaml::ScalarStyle::DoubleQuoted,
        4 => yaml::ScalarStyle::Literal,
        5 => yaml::ScalarStyle::Folded,
        _ => yaml::ScalarStyle::Any,
    }
}

pub(crate) fn sequence_style_from_c(v: c_int) -> yaml::SequenceStyle {
    match v {
        1 => yaml::SequenceStyle::Block,
        2 => yaml::SequenceStyle::Flow,
        _ => yaml::SequenceStyle::Any,
    }
}

pub(crate) fn mapping_style_from_c(v: c_int) -> yaml::MappingStyle {
    match v {
        1 => yaml::MappingStyle::Block,
        2 => yaml::MappingStyle::Flow,
        _ => yaml::MappingStyle::Any,
    }
}

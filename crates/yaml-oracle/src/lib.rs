//! The original libyaml 0.2.5 C library, compiled by `build.rs` with every global `yaml_*` identifier renamed to
//! `c_yaml_*` (so it can live in one binary with the Rust port and with `yaml-capi`, which exports the real
//! names), plus safe wrappers shaped exactly like the port's API and returning the port's types.
//!
//! * The C is compiled with `-DNDEBUG`: `assert()` is disabled. After a scan/parse error a further
//!   `yaml_parser_load()` would otherwise hit `assert(event.type == YAML_DOCUMENT_START_EVENT)` and abort the whole
//!   test process; with NDEBUG the C returns 0 and keeps the old error, which is the behaviour the port reproduces.
//!   The wrappers themselves never misuse the C API (source set once, indices validated, non-null pointers).
//! * Parser and emitter buffers are zero-filled after initialisation so the C's look-ahead past the last decoded
//!   character is deterministic (the port's buffers are zeroed too).
//! * Strings that are NUL-terminated in C (event/node tags, tag handles and prefixes) lose anything after an
//!   embedded NUL (`%00` in a tag URI): that is what the C library itself sees.
//! * `problem`/`context` strings are interned (leaked once per distinct text); compare them by content.

pub mod convert;
mod emitter;
pub mod ffi;
mod parser;

pub use convert::{ConstructError, INVALID_UTF8_FROM_C};
pub use emitter::{OracleEmitter, CONSTRUCT_FAILED};
pub use parser::OracleParser;

/// C: `yaml_get_version_string`.
pub fn version_string() -> &'static str {
    // SAFETY: returns a static C string.
    unsafe { convert::intern(ffi::c_yaml_get_version_string()) }.unwrap_or("")
}

/// C: `yaml_get_version`.
pub fn version() -> (i32, i32, i32) {
    let (mut a, mut b, mut c) = (0, 0, 0);
    // SAFETY: valid out-pointers.
    unsafe { ffi::c_yaml_get_version(&mut a, &mut b, &mut c) };
    (a, b, c)
}

/// Path of the build output directory (holds `renamed_symbols.txt` and the static library).
pub const OUT_DIR: &str = env!("OUT_DIR");

//! C ABI over the `yaml` crate: every function of libyaml 0.2.5's `yaml.h` (plus the non-static internals the C
//! library exports and `tests/test-reader.c` uses), with the C struct layouts.
//!
//! Build products: `libyaml_rs.a`, `libyaml_rs.so` and the rlib. C programs compile unchanged against
//! `include/yaml.h` (a byte-for-byte copy of the original header).
//!
//! # Design
//!
//! `yaml_parser_t` and `yaml_emitter_t` are the C structs verbatim, but the real state is a Rust `Box<State>` whose
//! address is parked in an otherwise unused internal slot of the C struct (`parser->tokens.start`,
//! `emitter->events.start`). After every call the public result fields (error, problem, marks, ...) are copied
//! from the Rust object into the C struct. Strings handed to C are `malloc`ed, so C `free` and `yaml_free` work.
//!
//! # Deviations from the C library
//!
//! * DEVIATION: the Rust types hold anchors, scalar values and tag-directive handles as `String`. A string that
//!   the C `yaml_check_utf8` accepts but that is not valid UTF-8 (an encoded surrogate, a code point above
//!   U+10FFFF) is rejected: the constructors return 0, `yaml_emitter_emit` / `yaml_emitter_dump` fail with an
//!   emitter error. Tags and tag prefixes are byte strings and only get the C check.
//! * DEVIATION: a panic inside the port is caught at the C boundary: the call returns 0 (or does nothing) and the
//!   parser/emitter error is set to `YAML_MEMORY_ERROR` with problem `"internal error: panic"`; every later
//!   parse/scan/load/emit on that object fails the same way.
//! * DEVIATION: `yaml_document_append_*` and the setters that the C guards with `assert` (second `set_input`,
//!   invalid node ids, NULL arguments) return 0 / do nothing instead of aborting.
//! * DEVIATION: allocation failure aborts the process (Rust semantics) instead of reporting `YAML_MEMORY_ERROR`.
//! * DEVIATION: `yaml_parser_fetch_more_tokens` cannot reach the scanner's private token queue through the safe
//!   API; it only reports whether the parser is error-free. The queue is not visible to C anyway (it lives in
//!   the Rust object, not in `parser->tokens`).
//! * `yaml_parser_t` fields that mirror private Rust state (`raw_buffer`, `tokens`, `indents`, `states`, ...) are
//!   not populated; only the documented public fields are.

// The extern functions take raw pointers under the same contracts as the C library; documenting a `# Safety`
// section on each of the ~70 would only repeat yaml.h.
#![allow(clippy::missing_safety_doc)]
#![allow(non_camel_case_types)]

mod document;
mod emitter;
mod event;
mod io;
mod memory;
mod parser;
mod structs;
mod token;
mod util;

pub use document::*;
pub use emitter::*;
pub use event::*;
pub use memory::*;
pub use parser::*;
pub use structs::*;
pub use token::*;

use libc::{c_char, c_int};

pub(crate) const DEFAULT_SCALAR_TAG: &str = yaml::DEFAULT_SCALAR_TAG;
pub(crate) const DEFAULT_SEQUENCE_TAG: &str = yaml::DEFAULT_SEQUENCE_TAG;
pub(crate) const DEFAULT_MAPPING_TAG: &str = yaml::DEFAULT_MAPPING_TAG;

/// C: `yaml_get_version_string`.
#[no_mangle]
pub extern "C" fn yaml_get_version_string() -> *const c_char {
    // The string is a NUL-terminated literal with static lifetime.
    c"0.2.5".as_ptr()
}

/// C: `yaml_get_version`.
#[no_mangle]
pub unsafe extern "C" fn yaml_get_version(major: *mut c_int, minor: *mut c_int, patch: *mut c_int) {
    let (a, b, c) = yaml::get_version();
    // SAFETY: the caller passes valid out-pointers (the C dereferences them unconditionally); NULL is skipped.
    unsafe {
        if !major.is_null() {
            *major = a;
        }
        if !minor.is_null() {
            *minor = b;
        }
        if !patch.is_null() {
            *patch = c;
        }
    }
}

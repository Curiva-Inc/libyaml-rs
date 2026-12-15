//! Rust ports of every program in libyaml's `tests/` directory, written against the public API of the `yaml` crate.
//!
//! Each program is a bin target of the same name (`run-scanner`, `run-parser`, ...). The ports are faithful to the C
//! programs including their quirks: the same stdout and stderr text, the same exit codes, the same argument handling,
//! and the same `assert()` aborts (glibc message format, SIGABRT) where the C aborts. [`cstdio`] emulates the parts of
//! C stdio the programs observably depend on (the glibc stdout buffer that is lost on `abort()`).
//!
//! Safe Rust only, std only.

#![forbid(unsafe_code)]
// The ports keep the C control flow (index loops over argv, repeated branches) so they diff against the C.
#![allow(clippy::needless_range_loop, clippy::if_same_then_else)]

pub mod cstdio;
pub mod cutil;
pub mod evt;
pub mod programs;
pub mod report;

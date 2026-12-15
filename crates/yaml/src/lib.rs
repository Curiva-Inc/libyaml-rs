//! A Rust port of libyaml 0.2.5 (<https://github.com/yaml/libyaml>), exact to the C library's observable behaviour:
//! the same token and event streams with the same marks, the same document trees, the same emitted bytes and the
//! same error kinds, problem strings and marks.
//!
//! Module paths mirror the C tree: `reader` = `reader.c`, `scanner` = `scanner.c`, `parser` = `parser.c`,
//! `loader` = `loader.c`, `emitter` = `emitter.c`, `writer` = `writer.c`, `dumper` = `dumper.c`, `api` = `api.c`.
//!
//! ```
//! use yaml::{Parser, EventData};
//! let mut parser = Parser::new();
//! parser.set_input_string(b"- a\n- b\n");
//! let mut scalars = Vec::new();
//! loop {
//!     let event = parser.parse().unwrap();
//!     match event.data {
//!         EventData::Scalar { value, .. } => scalars.push(value),
//!         EventData::None => break,
//!         _ => {}
//!     }
//! }
//! assert_eq!(scalars, ["a", "b"]);
//! ```

#![forbid(unsafe_code)]

mod api;
mod dumper;
mod emitter;
mod loader;
mod parser;
mod reader;
mod scanner;
mod types;
mod writer;

pub use api::{get_version, get_version_string, Parser};
pub use emitter::Emitter;
pub use types::*;

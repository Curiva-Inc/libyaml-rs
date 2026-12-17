//! A Rust port of libyaml 0.2.5 (<https://github.com/yaml/libyaml>), exact to the C library's observable behaviour:
//! the same token and event streams with the same marks, the same document trees, the same emitted bytes and the
//! same error kinds, problem strings and marks.
//!
//! The crate has no dependencies and no `unsafe` code. It is a YAML 1.1 *processor*, like libyaml: it gives you
//! tokens, events or a tree of string nodes, and writes them back. It does not map YAML onto Rust types and does
//! not decide that `42` is an integer; every scalar is text with a style and an optional tag.
//!
//! # Quick start
//!
//! Load a document, change nothing, and write it back:
//!
//! ```
//! use yaml::{Emitter, NodeData, Parser};
//!
//! let mut parser = Parser::new();
//! parser.set_input_string(b"name: demo\nports: [80, 443]\n");
//! let document = parser.load()?.expect("one document");
//!
//! // The root is node 1; collections refer to their children by index.
//! let NodeData::Mapping { pairs, .. } = &document.get_root_node().unwrap().data else { panic!() };
//! let NodeData::Scalar { value, .. } = &document.get_node(pairs[0].value).unwrap().data else { panic!() };
//! assert_eq!(value, "demo");
//!
//! let mut emitter = Emitter::new();
//! emitter.set_output_string(usize::MAX);
//! emitter.dump(document)?;
//! emitter.close()?;
//! assert_eq!(emitter.output_string(), b"name: demo\nports: [80, 443]\n");
//! # Ok::<(), yaml::Error>(())
//! ```
//!
//! Or read the same input as a stream of events, without building a tree:
//!
//! ```
//! use yaml::{EventData, Parser};
//!
//! let mut parser = Parser::new();
//! parser.set_input_string(b"- a\n- b\n");
//! let mut scalars = Vec::new();
//! loop {
//!     let event = parser.parse()?;
//!     match event.data {
//!         EventData::Scalar { value, .. } => scalars.push(value),
//!         EventData::None => break, // the stream has ended
//!         _ => {}
//!     }
//! }
//! assert_eq!(scalars, ["a", "b"]);
//! # Ok::<(), yaml::Error>(())
//! ```
//!
//! # Where things are
//!
//! Everything is exported from the crate root. There are two objects, [`Parser`] for reading and [`Emitter`] for
//! writing, and each offers the layers of the C library:
//!
//! | Task | Entry point | C function |
//! |---|---|---|
//! | Give the input | [`Parser::set_input_string`], [`Parser::set_input`] (any [`std::io::Read`]) | `yaml_parser_set_input_string`, `yaml_parser_set_input` |
//! | Read tokens | [`Parser::scan`] gives a [`Token`] | `yaml_parser_scan` |
//! | Read events | [`Parser::parse`] gives an [`Event`] | `yaml_parser_parse` |
//! | Load a tree | [`Parser::load`] gives a [`Document`] of [`Node`]s | `yaml_parser_load` |
//! | Choose the output | [`Emitter::set_output_string`], [`Emitter::set_output`] (any [`std::io::Write`]) | `yaml_emitter_set_output_string`, `yaml_emitter_set_output` |
//! | Write events | the [`Event`] constructors, then [`Emitter::emit`] | `yaml_*_event_initialize`, `yaml_emitter_emit` |
//! | Build and write a tree | [`Document::new`], [`Document::add_scalar`] and the other `add_`/`append_` methods, then [`Emitter::dump`] | `yaml_document_*`, `yaml_emitter_dump` |
//! | Control the layout | [`Emitter::set_canonical`], [`Emitter::set_indent`], [`Emitter::set_width`], [`Emitter::set_unicode`], [`Emitter::set_break`], [`Emitter::set_encoding`] | `yaml_emitter_set_*` |
//! | Find out what went wrong | [`Error`], returned by every failing call and kept in [`Parser::error`] / [`Emitter::error`] | the `error`, `problem`, `*_mark` fields |
//!
//! Use one layer per parser: `scan`, `parse` and `load` all consume the same input, so mixing them on one
//! [`Parser`] skips data (the C library has the same rule).
//!
//! `crates/yaml/examples` has a runnable program for each row, and `crates/yaml/tests/api_roundtrip.rs` uses all
//! of them end to end.
//!
//! # Errors
//!
//! Malformed input is an `Err(`[`Error`]`)`, never a panic. Scanner, parser and composer (loader) errors carry
//! [`Error::problem_mark`], a zero-based line and column; reader errors (bytes that do not decode) carry
//! [`Error::problem_offset`], a byte offset.
//!
//! ```
//! use yaml::{ErrorType, Parser};
//!
//! let mut parser = Parser::new();
//! parser.set_input_string(b"list: [a, b\nnext: 1\n");
//! let error = parser.load().unwrap_err();
//! assert_eq!(error.kind, ErrorType::Parser);
//! assert_eq!(error.problem, Some("did not find expected ',' or ']'"));
//! assert_eq!((error.problem_mark.line, error.problem_mark.column), (1, 4));
//! assert_eq!(error.context, Some("while parsing a flow sequence"));
//! assert_eq!(error.to_string(), "Parser: did not find expected ',' or ']'");
//! ```
//!
//! # Encodings
//!
//! Input is UTF-8, UTF-16LE or UTF-16BE. A byte order mark selects the encoding; without one the input is read as
//! UTF-8 unless [`Parser::set_encoding`] says otherwise. The emitter writes UTF-8 by default and UTF-16 with a byte
//! order mark on request ([`Emitter::set_encoding`]). Strings in tokens, events and nodes are always Rust
//! `String`s; tags are byte strings (see [`TagDirective`]).
//!
//! # Source layout
//!
//! The modules are private and mirror the C tree: `reader` = `reader.c`, `scanner` = `scanner.c`,
//! `parser` = `parser.c`, `loader` = `loader.c`, `emitter` = `emitter.c`, `writer` = `writer.c`,
//! `dumper` = `dumper.c`, `api` = `api.c`, `types` = the types of `yaml.h`. Known differences from the C library
//! are listed in `docs/deviations.md` of the repository.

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

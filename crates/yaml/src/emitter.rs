//! Emitter. C: src/emitter.c (plus the `yaml_emitter_*` constructors and setters of src/api.c).

use crate::types::*;
use std::io::Write;

/// The emitter, like `yaml_emitter_t`.
pub struct Emitter {}

impl Default for Emitter {
    fn default() -> Self {
        Self::new()
    }
}

impl Emitter {
    /// C: `yaml_emitter_initialize`.
    pub fn new() -> Emitter {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_output_string`, with the buffer owned by the emitter: at most `limit` bytes are
    /// accepted; a write that does not fit copies what fits and fails with the writer error `"write error"`
    /// (see `yaml_string_write_handler`). Read the bytes with [`Emitter::output_string`].
    pub fn set_output_string(&mut self, _limit: usize) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_output_file` / `yaml_emitter_set_output`: any writer. A failed write is the C handler
    /// returning 0 (`"write error"`).
    pub fn set_output<W: Write + 'static>(&mut self, _writer: W) {
        todo!("emitter")
    }

    /// The bytes written so far to a string output (C: the caller's buffer up to `*size_written`).
    pub fn output_string(&self) -> &[u8] {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_encoding`.
    pub fn set_encoding(&mut self, _encoding: Encoding) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_canonical`.
    pub fn set_canonical(&mut self, _canonical: bool) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_indent`.
    pub fn set_indent(&mut self, _indent: i32) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_width`.
    pub fn set_width(&mut self, _width: i32) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_unicode`.
    pub fn set_unicode(&mut self, _unicode: bool) {
        todo!("emitter")
    }

    /// C: `yaml_emitter_set_break`.
    pub fn set_break(&mut self, _line_break: Break) {
        todo!("emitter")
    }

    /// The current error state. C: the public `error` and `problem` fields.
    pub fn error(&self) -> &Error {
        todo!("emitter")
    }

    /// C: `yaml_emitter_emit`.
    pub fn emit(&mut self, _event: Event) -> Result<(), Error> {
        todo!("emitter")
    }

    /// C: `yaml_emitter_open`.
    pub fn open(&mut self) -> Result<(), Error> {
        todo!("dumper")
    }

    /// C: `yaml_emitter_close`.
    pub fn close(&mut self) -> Result<(), Error> {
        todo!("dumper")
    }

    /// C: `yaml_emitter_dump`. Consumes the document, on failure too (as C deletes it).
    pub fn dump(&mut self, _document: Document) -> Result<(), Error> {
        todo!("dumper")
    }

    /// C: `yaml_emitter_flush`.
    pub fn flush(&mut self) -> Result<(), Error> {
        todo!("writer")
    }
}

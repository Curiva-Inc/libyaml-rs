//! Input reading and UTF-8/UTF-16 decoding. C: src/reader.c.

use crate::api::Parser;
use crate::types::*;

impl Parser {
    /// C: `yaml_parser_update_buffer`. Ensures that the buffer contains at least `length` characters.
    pub(crate) fn update_buffer(&mut self, _length: usize) -> Result<(), Fail> {
        todo!("reader")
    }

    /// The public face of `yaml_parser_update_buffer`, for the C ABI crate and the `test-reader` port.
    #[doc(hidden)]
    pub fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error> {
        self.update_buffer(length).map_err(|_| self.fail_error())
    }

    /// The whole fixed-size decoded-input buffer (C: `buffer.start .. buffer.end`). It is never reallocated, so
    /// the address is stable for the lifetime of the parser. For the C ABI crate and the `test-reader` port.
    #[doc(hidden)]
    pub fn reader_buffer(&self) -> &[u8] {
        &self.buffer
    }

    /// `(buffer.pointer - buffer.start, buffer.last - buffer.start, unread)`.
    #[doc(hidden)]
    pub fn reader_positions(&self) -> (usize, usize, usize) {
        (self.buf_ptr, self.buf_last, self.unread)
    }

    /// Sets `buffer.pointer` (offset from the start) and `unread`, as a C caller that advances
    /// `parser->buffer.pointer` and `parser->unread` by hand does (see tests/test-reader.c).
    #[doc(hidden)]
    pub fn reader_set_positions(&mut self, buf_ptr: usize, unread: usize) {
        self.buf_ptr = buf_ptr;
        self.unread = unread;
    }

    /// C: `parser->eof`.
    #[doc(hidden)]
    pub fn reader_eof(&self) -> bool {
        self.eof
    }

    /// C: `parser->encoding`.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// C: `parser->offset`.
    #[doc(hidden)]
    pub fn reader_offset(&self) -> usize {
        self.offset
    }

    /// C: `parser->stream_start_produced` / `stream_end_produced`.
    #[doc(hidden)]
    pub fn stream_flags(&self) -> (bool, bool) {
        (self.stream_start_produced, self.stream_end_produced)
    }
}

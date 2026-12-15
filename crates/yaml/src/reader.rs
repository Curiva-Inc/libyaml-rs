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
}

//! Document loader. C: src/loader.c.

use crate::api::Parser;
use crate::types::*;

impl Parser {
    /// C: `yaml_parser_load`. `Ok(None)` is the C "empty document" returned at the end of the stream.
    pub fn load(&mut self) -> Result<Option<Document>, Error> {
        todo!("loader")
    }
}

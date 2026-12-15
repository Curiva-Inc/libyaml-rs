//! Event parser. C: src/parser.c.

use crate::api::Parser;
use crate::types::*;

impl Parser {
    /// C: `yaml_parser_parse`. Returns an event whose data is `EventData::None` once the stream has ended or
    /// after an error.
    pub fn parse(&mut self) -> Result<Event, Error> {
        todo!("parser")
    }
}

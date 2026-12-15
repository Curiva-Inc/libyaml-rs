//! Tokenizer. C: src/scanner.c.

use crate::api::Parser;
use crate::types::*;

impl Parser {
    /// C: `yaml_parser_scan`. Returns a token whose data is `TokenData::None` once the stream has ended or after
    /// an error (as the C function returns 1 with `YAML_NO_TOKEN`).
    pub fn scan(&mut self) -> Result<Token, Error> {
        todo!("scanner")
    }

    /// C: `yaml_parser_fetch_more_tokens`: ensure that the token queue holds at least one token ready.
    pub(crate) fn fetch_more_tokens(&mut self) -> Result<(), Fail> {
        todo!("scanner")
    }
}

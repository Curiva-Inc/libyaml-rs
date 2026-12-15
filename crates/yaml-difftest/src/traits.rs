//! Traits that make the comparison code generic over the Rust port and the C oracle. Both implementations have the
//! same API shape; the traits only name it.

use std::io::{Read, Write};
use yaml::{Break, Document, Encoding, Error, Event, Mark, Token};
use yaml_oracle::{OracleEmitter, OracleParser};

pub trait YamlParser: Sized {
    fn create() -> Self;
    fn set_input_string(&mut self, input: &[u8]);
    fn set_input<R: Read + 'static>(&mut self, reader: R);
    fn set_encoding(&mut self, encoding: Encoding);
    fn scan(&mut self) -> Result<Token, Error>;
    fn parse(&mut self) -> Result<Event, Error>;
    fn load(&mut self) -> Result<Option<Document>, Error>;
    fn error(&self) -> Error;
    fn mark(&self) -> Mark;
    // Reader probes.
    fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error>;
    fn reader_unread(&self) -> usize;
    fn reader_eof(&self) -> bool;
    fn reader_buffer_pos(&self) -> usize;
    fn reader_buffer_bytes(&self) -> Vec<u8>;
    fn reader_consume(&mut self, bytes: usize, chars: usize);
}

pub trait YamlEmitter: Sized {
    fn create() -> Self;
    fn set_output_string(&mut self, limit: usize);
    fn set_output<W: Write + 'static>(&mut self, writer: W);
    fn output_string(&self) -> Vec<u8>;
    fn set_encoding(&mut self, encoding: Encoding);
    fn set_canonical(&mut self, canonical: bool);
    fn set_indent(&mut self, indent: i32);
    fn set_width(&mut self, width: i32);
    fn set_unicode(&mut self, unicode: bool);
    fn set_break(&mut self, line_break: Break);
    fn emit(&mut self, event: Event) -> Result<(), Error>;
    fn open(&mut self) -> Result<(), Error>;
    fn close(&mut self) -> Result<(), Error>;
    fn dump(&mut self, document: Document) -> Result<(), Error>;
    fn flush(&mut self) -> Result<(), Error>;
    fn error(&self) -> Error;
    /// Oracle only: the C constructors refused the last event/document (so it is not comparable).
    fn construct_failed(&self) -> bool {
        false
    }
}

impl YamlParser for yaml::Parser {
    fn create() -> Self {
        yaml::Parser::new()
    }
    fn set_input_string(&mut self, input: &[u8]) {
        yaml::Parser::set_input_string(self, input)
    }
    fn set_input<R: Read + 'static>(&mut self, reader: R) {
        yaml::Parser::set_input(self, reader)
    }
    fn set_encoding(&mut self, encoding: Encoding) {
        yaml::Parser::set_encoding(self, encoding)
    }
    fn scan(&mut self) -> Result<Token, Error> {
        yaml::Parser::scan(self)
    }
    fn parse(&mut self) -> Result<Event, Error> {
        yaml::Parser::parse(self)
    }
    fn load(&mut self) -> Result<Option<Document>, Error> {
        yaml::Parser::load(self)
    }
    fn error(&self) -> Error {
        yaml::Parser::error(self).clone()
    }
    fn mark(&self) -> Mark {
        yaml::Parser::mark(self)
    }
    fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error> {
        yaml::Parser::reader_update_buffer(self, length)
    }
    fn reader_unread(&self) -> usize {
        self.reader_positions().2
    }
    fn reader_eof(&self) -> bool {
        yaml::Parser::reader_eof(self)
    }
    fn reader_buffer_pos(&self) -> usize {
        self.reader_positions().0
    }
    fn reader_buffer_bytes(&self) -> Vec<u8> {
        let (ptr, last, _) = self.reader_positions();
        self.reader_buffer()[ptr..last].to_vec()
    }
    fn reader_consume(&mut self, bytes: usize, chars: usize) {
        let (ptr, _, unread) = self.reader_positions();
        self.reader_set_positions(ptr + bytes, unread.wrapping_sub(chars));
    }
}

impl YamlParser for OracleParser {
    fn create() -> Self {
        OracleParser::new()
    }
    fn set_input_string(&mut self, input: &[u8]) {
        OracleParser::set_input_string(self, input)
    }
    fn set_input<R: Read + 'static>(&mut self, reader: R) {
        OracleParser::set_input(self, reader)
    }
    fn set_encoding(&mut self, encoding: Encoding) {
        OracleParser::set_encoding(self, encoding)
    }
    fn scan(&mut self) -> Result<Token, Error> {
        OracleParser::scan(self)
    }
    fn parse(&mut self) -> Result<Event, Error> {
        OracleParser::parse(self)
    }
    fn load(&mut self) -> Result<Option<Document>, Error> {
        OracleParser::load(self)
    }
    fn error(&self) -> Error {
        OracleParser::error(self)
    }
    fn mark(&self) -> Mark {
        OracleParser::mark(self)
    }
    fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error> {
        OracleParser::reader_update_buffer(self, length)
    }
    fn reader_unread(&self) -> usize {
        OracleParser::reader_unread(self)
    }
    fn reader_eof(&self) -> bool {
        OracleParser::reader_eof(self)
    }
    fn reader_buffer_pos(&self) -> usize {
        OracleParser::reader_buffer_pos(self)
    }
    fn reader_buffer_bytes(&self) -> Vec<u8> {
        OracleParser::reader_buffer_bytes(self)
    }
    fn reader_consume(&mut self, bytes: usize, chars: usize) {
        OracleParser::reader_consume(self, bytes, chars)
    }
}

impl YamlEmitter for yaml::Emitter {
    fn create() -> Self {
        yaml::Emitter::new()
    }
    fn set_output_string(&mut self, limit: usize) {
        yaml::Emitter::set_output_string(self, limit)
    }
    fn set_output<W: Write + 'static>(&mut self, writer: W) {
        yaml::Emitter::set_output(self, writer)
    }
    fn output_string(&self) -> Vec<u8> {
        yaml::Emitter::output_string(self).to_vec()
    }
    fn set_encoding(&mut self, encoding: Encoding) {
        yaml::Emitter::set_encoding(self, encoding)
    }
    fn set_canonical(&mut self, canonical: bool) {
        yaml::Emitter::set_canonical(self, canonical)
    }
    fn set_indent(&mut self, indent: i32) {
        yaml::Emitter::set_indent(self, indent)
    }
    fn set_width(&mut self, width: i32) {
        yaml::Emitter::set_width(self, width)
    }
    fn set_unicode(&mut self, unicode: bool) {
        yaml::Emitter::set_unicode(self, unicode)
    }
    fn set_break(&mut self, line_break: Break) {
        yaml::Emitter::set_break(self, line_break)
    }
    fn emit(&mut self, event: Event) -> Result<(), Error> {
        yaml::Emitter::emit(self, event)
    }
    fn open(&mut self) -> Result<(), Error> {
        yaml::Emitter::open(self)
    }
    fn close(&mut self) -> Result<(), Error> {
        yaml::Emitter::close(self)
    }
    fn dump(&mut self, document: Document) -> Result<(), Error> {
        yaml::Emitter::dump(self, document)
    }
    fn flush(&mut self) -> Result<(), Error> {
        yaml::Emitter::flush(self)
    }
    fn error(&self) -> Error {
        yaml::Emitter::error(self).clone()
    }
}

impl YamlEmitter for OracleEmitter {
    fn create() -> Self {
        OracleEmitter::new()
    }
    fn set_output_string(&mut self, limit: usize) {
        OracleEmitter::set_output_string(self, limit)
    }
    fn set_output<W: Write + 'static>(&mut self, writer: W) {
        OracleEmitter::set_output(self, writer)
    }
    fn output_string(&self) -> Vec<u8> {
        OracleEmitter::output_string(self).to_vec()
    }
    fn set_encoding(&mut self, encoding: Encoding) {
        OracleEmitter::set_encoding(self, encoding)
    }
    fn set_canonical(&mut self, canonical: bool) {
        OracleEmitter::set_canonical(self, canonical)
    }
    fn set_indent(&mut self, indent: i32) {
        OracleEmitter::set_indent(self, indent)
    }
    fn set_width(&mut self, width: i32) {
        OracleEmitter::set_width(self, width)
    }
    fn set_unicode(&mut self, unicode: bool) {
        OracleEmitter::set_unicode(self, unicode)
    }
    fn set_break(&mut self, line_break: Break) {
        OracleEmitter::set_break(self, line_break)
    }
    fn emit(&mut self, event: Event) -> Result<(), Error> {
        OracleEmitter::emit(self, event)
    }
    fn open(&mut self) -> Result<(), Error> {
        OracleEmitter::open(self)
    }
    fn close(&mut self) -> Result<(), Error> {
        OracleEmitter::close(self)
    }
    fn dump(&mut self, document: Document) -> Result<(), Error> {
        OracleEmitter::dump(self, document)
    }
    fn flush(&mut self) -> Result<(), Error> {
        OracleEmitter::flush(self)
    }
    fn error(&self) -> Error {
        OracleEmitter::error(self)
    }
    fn construct_failed(&self) -> bool {
        self.last_construct_failed()
    }
}

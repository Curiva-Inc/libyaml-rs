//! `OracleParser`: the C `yaml_parser_t` behind the same API shape as `yaml::Parser`.

use crate::convert::*;
use crate::ffi::*;
use std::ffi::c_void;
use std::io::Read;
use std::os::raw::c_int;
use std::panic::{catch_unwind, AssertUnwindSafe};
use yaml::*;

struct ReaderState {
    reader: Box<dyn Read>,
}

unsafe extern "C" fn read_trampoline(
    data: *mut c_void,
    buffer: *mut u8,
    size: usize,
    size_read: *mut usize,
) -> c_int {
    // SAFETY: `data` is the `ReaderState` boxed by `set_input`, alive as long as the parser.
    let state = &mut *(data as *mut ReaderState);
    let slice = std::slice::from_raw_parts_mut(buffer, size);
    match catch_unwind(AssertUnwindSafe(|| state.reader.read(slice))) {
        Ok(Ok(n)) => {
            *size_read = n.min(size);
            1
        }
        _ => {
            *size_read = 0;
            0
        }
    }
}

/// The original C parser.
pub struct OracleParser {
    raw: Box<yaml_parser_t>,
    input_string: Option<Box<[u8]>>,
    reader: Option<Box<ReaderState>>,
}

impl Default for OracleParser {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for OracleParser {
    fn drop(&mut self) {
        // SAFETY: initialised in `new`; deleted exactly once.
        unsafe { c_yaml_parser_delete(&mut *self.raw) };
    }
}

impl OracleParser {
    /// C: `yaml_parser_initialize`. The input buffers are zero-filled so that the C's look-ahead past the last
    /// decoded character (which reads whatever the buffer holds) is deterministic, like the port's zeroed `Vec`s.
    pub fn new() -> OracleParser {
        // SAFETY: yaml_parser_t is plain old data (pointers and integers); the C initialiser memsets it anyway.
        let mut raw: Box<yaml_parser_t> = Box::new(unsafe { std::mem::zeroed() });
        // SAFETY: valid pointer.
        let ok = unsafe { c_yaml_parser_initialize(&mut *raw) };
        assert!(ok != 0, "yaml_parser_initialize failed");
        // SAFETY: the buffers were allocated by the initialiser with these extents.
        unsafe {
            let b = &raw.buffer;
            std::ptr::write_bytes(b.start, 0, b.end.offset_from(b.start) as usize);
            let r = &raw.raw_buffer;
            std::ptr::write_bytes(r.start, 0, r.end.offset_from(r.start) as usize);
        }
        OracleParser {
            raw,
            input_string: None,
            reader: None,
        }
    }

    /// C: `yaml_parser_set_input_string`. The input is copied.
    pub fn set_input_string(&mut self, input: &[u8]) {
        assert!(
            self.input_string.is_none() && self.reader.is_none(),
            "You can set the source only once."
        );
        let copy: Box<[u8]> = input.to_vec().into_boxed_slice();
        // An empty boxed slice has a dangling, non-null pointer, which is what the C wants (it asserts non-NULL).
        let ptr = copy.as_ptr();
        let len = copy.len();
        self.input_string = Some(copy);
        // SAFETY: the copy lives as long as the parser.
        unsafe { c_yaml_parser_set_input_string(&mut *self.raw, ptr, len) };
    }

    /// C: `yaml_parser_set_input`: any reader. `Err` is the handler returning 0 ("input error"), `Ok(0)` is EOF.
    pub fn set_input<R: Read + 'static>(&mut self, reader: R) {
        assert!(
            self.input_string.is_none() && self.reader.is_none(),
            "You can set the source only once."
        );
        let mut state = Box::new(ReaderState {
            reader: Box::new(reader),
        });
        let ptr = &mut *state as *mut ReaderState as *mut c_void;
        self.reader = Some(state);
        // SAFETY: the state lives as long as the parser.
        unsafe { c_yaml_parser_set_input(&mut *self.raw, read_trampoline, ptr) };
    }

    /// C: `yaml_parser_set_encoding`.
    pub fn set_encoding(&mut self, encoding: Encoding) {
        // SAFETY: valid parser.
        unsafe { c_yaml_parser_set_encoding(&mut *self.raw, encoding as u32) };
    }

    /// C: `yaml_parser_scan`. `TokenData::None` once the stream ended or after an error.
    pub fn scan(&mut self) -> Result<Token, Error> {
        // SAFETY: zeroed token is the C's "no token".
        let mut tok: yaml_token_t = unsafe { std::mem::zeroed() };
        // SAFETY: valid pointers; the token is converted then deleted.
        unsafe {
            if c_yaml_parser_scan(&mut *self.raw, &mut tok) == 0 {
                return Err(self.error());
            }
            let t = token_from_c(&tok);
            c_yaml_token_delete(&mut tok);
            Ok(t)
        }
    }

    /// C: `yaml_parser_parse`. `EventData::None` once the stream ended or after an error.
    pub fn parse(&mut self) -> Result<Event, Error> {
        // SAFETY: as above.
        let mut ev: yaml_event_t = unsafe { std::mem::zeroed() };
        // SAFETY: valid pointers; the event is converted then deleted.
        unsafe {
            if c_yaml_parser_parse(&mut *self.raw, &mut ev) == 0 {
                return Err(self.error());
            }
            let e = event_from_c(&ev);
            c_yaml_event_delete(&mut ev);
            Ok(e)
        }
    }

    /// C: `yaml_parser_load`. `Ok(None)` is the empty document returned at the end of the stream.
    pub fn load(&mut self) -> Result<Option<Document>, Error> {
        // SAFETY: as above.
        let mut doc: yaml_document_t = unsafe { std::mem::zeroed() };
        // SAFETY: valid pointers; the document is converted then deleted.
        unsafe {
            if c_yaml_parser_load(&mut *self.raw, &mut doc) == 0 {
                return Err(self.error());
            }
            let empty = doc.nodes.start == doc.nodes.top;
            let d = if empty {
                None
            } else {
                Some(document_from_c(&doc))
            };
            c_yaml_document_delete(&mut doc);
            Ok(d)
        }
    }

    /// The C error fields as a `yaml::Error` (problem/context strings interned; compare by content).
    pub fn error(&self) -> Error {
        let p = &*self.raw;
        Error {
            kind: error_type(p.error),
            // SAFETY: `problem`/`context` are null or static C strings.
            problem: unsafe { intern(p.problem) },
            problem_offset: p.problem_offset,
            problem_value: p.problem_value,
            problem_mark: Mark {
                index: p.problem_mark.index,
                line: p.problem_mark.line,
                column: p.problem_mark.column,
            },
            context: unsafe { intern(p.context) },
            context_mark: Mark {
                index: p.context_mark.index,
                line: p.context_mark.line,
                column: p.context_mark.column,
            },
        }
    }

    /// C: `parser->mark`.
    pub fn mark(&self) -> Mark {
        let m = self.raw.mark;
        Mark {
            index: m.index,
            line: m.line,
            column: m.column,
        }
    }

    // ---- reader probes (the equivalent of tests/test-reader.c) ----

    /// C: `yaml_parser_update_buffer`.
    pub fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error> {
        // SAFETY: valid parser with a read handler set (the caller sets the input first).
        if unsafe { c_yaml_parser_update_buffer(&mut *self.raw, length) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// C: `parser->unread`.
    pub fn reader_unread(&self) -> usize {
        self.raw.unread
    }

    /// C: `parser->eof != 0`.
    pub fn reader_eof(&self) -> bool {
        self.raw.eof != 0
    }

    /// C: `parser->buffer.pointer - parser->buffer.start`.
    pub fn reader_buffer_pos(&self) -> usize {
        // SAFETY: both pointers lie in the same allocation.
        unsafe { self.raw.buffer.pointer.offset_from(self.raw.buffer.start) as usize }
    }

    /// The bytes `buffer.pointer..buffer.last`.
    pub fn reader_buffer_bytes(&self) -> Vec<u8> {
        let b = &self.raw.buffer;
        // SAFETY: pointer <= last, both in the buffer.
        unsafe {
            std::slice::from_raw_parts(b.pointer, b.last.offset_from(b.pointer) as usize).to_vec()
        }
    }

    /// Like tests/test-reader.c: `buffer.pointer += bytes; unread -= chars`.
    pub fn reader_consume(&mut self, bytes: usize, chars: usize) {
        // SAFETY: the caller consumes characters that are in the buffer.
        unsafe { self.raw.buffer.pointer = self.raw.buffer.pointer.add(bytes) };
        self.raw.unread = self.raw.unread.wrapping_sub(chars);
    }

    /// The detected or configured encoding (C: `parser->encoding`).
    pub fn reader_encoding(&self) -> Encoding {
        encoding_from(self.raw.encoding)
    }

    /// C: `parser->offset`.
    pub fn reader_offset(&self) -> usize {
        self.raw.offset
    }
}

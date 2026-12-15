//! `yaml_parser_*`: the parser object, its input sources, `scan`, `parse`, `load` and the reader internals.
//! C: src/api.c, src/reader.c, src/scanner.c, src/parser.c, src/loader.c.

use crate::document::document_to_c;
use crate::event::event_to_c;
use crate::io::*;
use crate::structs::*;
use crate::token::token_to_c;
use crate::util::*;
use libc::{c_int, c_void, FILE};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

/// The Rust side of a `yaml_parser_t`; its address lives in `parser->tokens.start`.
pub(crate) struct ParserState {
    parser: yaml::Parser,
    input_set: bool,
    panicked: bool,
}

/// The state behind `p`, or `None` for NULL / an uninitialised or deleted parser.
unsafe fn state<'a>(p: *mut yaml_parser_t) -> Option<&'a mut ParserState> {
    if p.is_null() {
        return None;
    }
    // SAFETY: `p` is a valid parser struct; the slot is NULL or the Box pointer set by yaml_parser_initialize.
    let s = unsafe { (*p).tokens.start } as *mut ParserState;
    if s.is_null() {
        None
    } else {
        // SAFETY: the pointer came from Box::into_raw and is only freed by yaml_parser_delete.
        Some(unsafe { &mut *s })
    }
}

/// Runs `f`; a panic marks the parser as failed (`YAML_MEMORY_ERROR`, "internal error: panic") and gives `default`.
fn guard_parser<T>(p: *mut yaml_parser_t, default: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            // SAFETY: `p` is the parser the panicking call was operating on (or NULL).
            unsafe {
                if let Some(st) = state(p) {
                    st.panicked = true;
                    sync_out(p, st);
                }
            }
            default
        }
    }
}

/// Copies the public result fields of the Rust parser into the C struct.
unsafe fn sync_out(p: *mut yaml_parser_t, st: &ParserState) {
    let pr = &st.parser;
    let e = pr.error();
    // SAFETY: `p` is a valid parser struct.
    unsafe {
        let c = &mut *p;
        if st.panicked {
            c.error = YAML_MEMORY_ERROR;
            c.problem = intern(PANIC_PROBLEM);
        } else {
            c.error = e.kind as c_int;
            c.problem = intern_opt(e.problem);
        }
        c.problem_offset = e.problem_offset;
        c.problem_value = e.problem_value;
        c.problem_mark = mark_to_c(e.problem_mark);
        c.context = intern_opt(e.context);
        c.context_mark = mark_to_c(e.context_mark);
        c.mark = mark_to_c(pr.mark());
        c.encoding = pr.encoding() as c_int;
        c.offset = pr.reader_offset();
        c.eof = pr.reader_eof() as c_int;
        let (start_produced, end_produced) = pr.stream_flags();
        c.stream_start_produced = start_produced as c_int;
        c.stream_end_produced = end_produced as c_int;
        let buf = pr.reader_buffer();
        let (ptr_off, last_off, unread) = pr.reader_positions();
        let start = buf.as_ptr() as *mut u8;
        c.buffer.start = start;
        c.buffer.end = start.add(buf.len());
        c.buffer.pointer = start.add(ptr_off.min(buf.len()));
        c.buffer.last = start.add(last_off.min(buf.len()));
        c.unread = unread;
    }
}

/// C: `yaml_parser_initialize`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_initialize(parser: *mut yaml_parser_t) -> c_int {
    guard(0, || {
        if parser.is_null() {
            return 0;
        }
        let st = Box::new(ParserState {
            parser: yaml::Parser::new(),
            input_set: false,
            panicked: false,
        });
        // SAFETY: `parser` is a valid out-struct; like the C it is zeroed first.
        unsafe {
            ptr::write_bytes(parser, 0, 1);
            let raw = Box::into_raw(st);
            (*parser).tokens.start = raw as *mut yaml_token_t;
            sync_out(parser, &*raw);
        }
        1
    })
}

/// C: `yaml_parser_delete`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_delete(parser: *mut yaml_parser_t) {
    guard((), || {
        if parser.is_null() {
            return;
        }
        // SAFETY: the slot is NULL or the Box pointer from yaml_parser_initialize; the struct is zeroed after.
        unsafe {
            let s = (*parser).tokens.start as *mut ParserState;
            if !s.is_null() {
                drop(Box::from_raw(s));
            }
            ptr::write_bytes(parser, 0, 1);
        }
    })
}

/// C: `yaml_parser_set_input_string`. The input is read directly from the caller's memory, which must stay valid
/// until the parser is deleted.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_set_input_string(
    parser: *mut yaml_parser_t,
    input: *const u8,
    size: usize,
) {
    guard_parser(parser, (), || {
        // SAFETY: `parser` is valid; the input pointer contract is documented above.
        unsafe {
            let Some(st) = state(parser) else { return };
            if st.input_set || input.is_null() {
                return;
            }
            st.input_set = true;
            st.parser.set_input(StringInput {
                ptr: input,
                len: size,
                pos: 0,
            });
            (*parser).input.string = InputString {
                start: input,
                end: input.add(size),
                current: input,
            };
        }
    })
}

/// C: `yaml_parser_set_input_file`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_set_input_file(parser: *mut yaml_parser_t, file: *mut FILE) {
    guard_parser(parser, (), || {
        // SAFETY: `parser` is valid.
        unsafe {
            let Some(st) = state(parser) else { return };
            if st.input_set || file.is_null() {
                return;
            }
            st.input_set = true;
            st.parser.set_input(FileInput { file });
            (*parser).input.file = file;
        }
    })
}

/// C: `yaml_parser_set_input`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_set_input(
    parser: *mut yaml_parser_t,
    handler: Option<yaml_read_handler_t>,
    data: *mut c_void,
) {
    guard_parser(parser, (), || {
        // SAFETY: `parser` is valid.
        unsafe {
            let Some(st) = state(parser) else { return };
            let Some(handler) = handler else { return };
            if st.input_set {
                return;
            }
            st.input_set = true;
            st.parser.set_input(HandlerInput { handler, data });
            (*parser).read_handler = Some(handler);
            (*parser).read_handler_data = data;
        }
    })
}

/// C: `yaml_parser_set_encoding`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_set_encoding(parser: *mut yaml_parser_t, encoding: c_int) {
    guard_parser(parser, (), || {
        // SAFETY: `parser` is valid.
        unsafe {
            let Some(st) = state(parser) else { return };
            if st.parser.encoding() != yaml::Encoding::Any {
                return; // C: assert(!parser->encoding)
            }
            st.parser.set_encoding(encoding_from_c(encoding));
            sync_out(parser, st);
        }
    })
}

/// C: `yaml_parser_scan`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_scan(
    parser: *mut yaml_parser_t,
    token: *mut yaml_token_t,
) -> c_int {
    guard_parser(parser, 0, || {
        // SAFETY: `parser` and `token` are valid for the call.
        unsafe {
            if token.is_null() {
                return 0;
            }
            ptr::write_bytes(token, 0, 1);
            let Some(st) = state(parser) else { return 0 };
            if st.panicked || !st.input_set {
                return 0; // C: assert(parser->read_handler)
            }
            let r = st.parser.scan();
            sync_out(parser, st);
            match r {
                Ok(tok) => {
                    token_to_c(&tok, token);
                    1
                }
                Err(_) => 0,
            }
        }
    })
}

/// C: `yaml_parser_parse`.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_parse(
    parser: *mut yaml_parser_t,
    event: *mut yaml_event_t,
) -> c_int {
    guard_parser(parser, 0, || {
        // SAFETY: `parser` and `event` are valid for the call.
        unsafe {
            if event.is_null() {
                return 0;
            }
            ptr::write_bytes(event, 0, 1);
            let Some(st) = state(parser) else { return 0 };
            if st.panicked || !st.input_set {
                return 0; // C: assert(parser->read_handler)
            }
            let r = st.parser.parse();
            sync_out(parser, st);
            match r {
                Ok(ev) => {
                    event_to_c(&ev, event);
                    1
                }
                Err(_) => 0,
            }
        }
    })
}

/// C: `yaml_parser_load`. `Ok(None)` (end of stream) leaves `document` zeroed and returns 1.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_load(
    parser: *mut yaml_parser_t,
    document: *mut yaml_document_t,
) -> c_int {
    guard_parser(parser, 0, || {
        // SAFETY: `parser` and `document` are valid for the call.
        unsafe {
            if document.is_null() {
                return 0;
            }
            ptr::write_bytes(document, 0, 1);
            let Some(st) = state(parser) else { return 0 };
            if st.panicked || !st.input_set {
                return 0; // C: assert(parser->read_handler)
            }
            let r = st.parser.load();
            sync_out(parser, st);
            match r {
                Ok(Some(doc)) => {
                    document_to_c(&doc, document);
                    1
                }
                Ok(None) => 1,
                Err(_) => 0,
            }
        }
    })
}

/// C: `yaml_parser_update_buffer` (src/reader.c), exported by the C library and used by tests/test-reader.c,
/// which advances `buffer.pointer` and `unread` by hand between calls.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_update_buffer(
    parser: *mut yaml_parser_t,
    length: usize,
) -> c_int {
    guard_parser(parser, 0, || {
        // SAFETY: `parser` is valid.
        unsafe {
            let Some(st) = state(parser) else { return 0 };
            if st.panicked {
                return 0;
            }
            // Sync IN: the caller may have moved buffer.pointer / unread.
            let c = &*parser;
            let start = c.buffer.start as usize;
            let off = (c.buffer.pointer as usize).wrapping_sub(start);
            if start != 0 && off <= st.parser.reader_buffer().len() {
                st.parser.reader_set_positions(off, c.unread);
            }
            let r = st.parser.reader_update_buffer(length);
            sync_out(parser, st);
            r.is_ok() as c_int
        }
    })
}

/// C: `yaml_parser_fetch_more_tokens` (src/scanner.c). See the DEVIATION note in the crate docs: the token queue
/// is private to the Rust scanner, so this only reports whether the parser is still error-free.
#[no_mangle]
pub unsafe extern "C" fn yaml_parser_fetch_more_tokens(parser: *mut yaml_parser_t) -> c_int {
    guard_parser(parser, 0, || {
        // SAFETY: `parser` is valid.
        unsafe {
            let Some(st) = state(parser) else { return 0 };
            (!st.panicked && st.parser.error().kind == yaml::ErrorType::NoError) as c_int
        }
    })
}

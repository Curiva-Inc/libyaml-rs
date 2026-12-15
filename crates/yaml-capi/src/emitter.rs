//! `yaml_emitter_*`: the emitter object, its output sinks, `emit`, `open`, `close`, `dump` and `flush`.
//! C: src/api.c, src/emitter.c, src/writer.c, src/dumper.c.

use crate::document::{document_from_c, yaml_document_delete};
use crate::event::{event_from_c, yaml_event_delete};
use crate::io::*;
use crate::structs::*;
use crate::util::*;
use libc::{c_int, c_void, FILE};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

/// The Rust side of a `yaml_emitter_t`; its address lives in `emitter->events.start`.
pub(crate) struct EmitterState {
    emitter: yaml::Emitter,
    /// An error raised by this crate (invalid UTF-8 in an event or document), sticky like a C error.
    extra_error: Option<(c_int, &'static str)>,
    output_set: bool,
    panicked: bool,
}

/// The state behind `e`, or `None` for NULL / an uninitialised or deleted emitter.
unsafe fn state<'a>(e: *mut yaml_emitter_t) -> Option<&'a mut EmitterState> {
    if e.is_null() {
        return None;
    }
    // SAFETY: `e` is a valid emitter struct; the slot is NULL or the Box pointer set by yaml_emitter_initialize.
    let s = unsafe { (*e).events.start } as *mut EmitterState;
    if s.is_null() {
        None
    } else {
        // SAFETY: the pointer came from Box::into_raw and is only freed by yaml_emitter_delete.
        Some(unsafe { &mut *s })
    }
}

fn guard_emitter<T>(e: *mut yaml_emitter_t, default: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            // SAFETY: `e` is the emitter the panicking call was operating on (or NULL).
            unsafe {
                if let Some(st) = state(e) {
                    st.panicked = true;
                    sync_out(e, st);
                }
            }
            default
        }
    }
}

/// Copies the public result fields (`error`, `problem`) into the C struct.
unsafe fn sync_out(e: *mut yaml_emitter_t, st: &EmitterState) {
    let err = st.emitter.error();
    // SAFETY: `e` is a valid emitter struct.
    unsafe {
        let c = &mut *e;
        if st.panicked {
            c.error = YAML_MEMORY_ERROR;
            c.problem = intern(PANIC_PROBLEM);
        } else if err.kind == yaml::ErrorType::NoError && st.extra_error.is_some() {
            let (kind, problem) = st.extra_error.unwrap_or((YAML_NO_ERROR, ""));
            c.error = kind;
            c.problem = intern(problem);
        } else {
            c.error = err.kind as c_int;
            c.problem = intern_opt(err.problem);
        }
    }
}

/// C: `yaml_emitter_initialize`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_initialize(emitter: *mut yaml_emitter_t) -> c_int {
    guard(0, || {
        if emitter.is_null() {
            return 0;
        }
        let st = Box::new(EmitterState {
            emitter: yaml::Emitter::new(),
            extra_error: None,
            output_set: false,
            panicked: false,
        });
        // SAFETY: `emitter` is a valid out-struct; like the C it is zeroed first.
        unsafe {
            ptr::write_bytes(emitter, 0, 1);
            let raw = Box::into_raw(st);
            (*emitter).events.start = raw as *mut yaml_event_t;
            sync_out(emitter, &*raw);
        }
        1
    })
}

/// C: `yaml_emitter_delete`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_delete(emitter: *mut yaml_emitter_t) {
    guard((), || {
        if emitter.is_null() {
            return;
        }
        // SAFETY: the slot is NULL or the Box pointer from yaml_emitter_initialize; the struct is zeroed after.
        unsafe {
            let s = (*emitter).events.start as *mut EmitterState;
            if !s.is_null() {
                drop(Box::from_raw(s));
            }
            ptr::write_bytes(emitter, 0, 1);
        }
    })
}

/// C: `yaml_emitter_set_output_string`. Writes go straight into the caller's buffer with the exact semantics of
/// `yaml_string_write_handler`: on overflow the part that fits is copied, `*size_written` becomes `size` and the
/// write fails.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_output_string(
    emitter: *mut yaml_emitter_t,
    output: *mut u8,
    size: usize,
    size_written: *mut usize,
) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid; the buffer contract is that of yaml.h.
        unsafe {
            let Some(st) = state(emitter) else { return };
            if st.output_set || output.is_null() || size_written.is_null() {
                return;
            }
            st.output_set = true;
            *size_written = 0;
            st.emitter.set_output(StringOutput {
                buffer: output,
                size,
                size_written,
            });
            (*emitter).output.string = OutputString {
                buffer: output,
                size,
                size_written,
            };
        }
    })
}

/// C: `yaml_emitter_set_output_file`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_output_file(
    emitter: *mut yaml_emitter_t,
    file: *mut FILE,
) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            if st.output_set || file.is_null() {
                return;
            }
            st.output_set = true;
            st.emitter.set_output(FileOutput { file });
            (*emitter).output.file = file;
        }
    })
}

/// C: `yaml_emitter_set_output`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_output(
    emitter: *mut yaml_emitter_t,
    handler: Option<yaml_write_handler_t>,
    data: *mut c_void,
) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            let Some(handler) = handler else { return };
            if st.output_set {
                return;
            }
            st.output_set = true;
            st.emitter.set_output(HandlerOutput { handler, data });
            (*emitter).write_handler = Some(handler);
            (*emitter).write_handler_data = data;
        }
    })
}

/// C: `yaml_emitter_set_encoding`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_encoding(emitter: *mut yaml_emitter_t, encoding: c_int) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            if (*emitter).encoding != 0 {
                return; // C: assert(!emitter->encoding)
            }
            (*emitter).encoding = encoding;
            st.emitter.set_encoding(encoding_from_c(encoding));
        }
    })
}

/// C: `yaml_emitter_set_canonical`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_canonical(
    emitter: *mut yaml_emitter_t,
    canonical: c_int,
) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            (*emitter).canonical = (canonical != 0) as c_int;
            st.emitter.set_canonical(canonical != 0);
        }
    })
}

/// C: `yaml_emitter_set_indent`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_indent(emitter: *mut yaml_emitter_t, indent: c_int) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            (*emitter).best_indent = if 1 < indent && indent < 10 { indent } else { 2 };
            st.emitter.set_indent(indent);
        }
    })
}

/// C: `yaml_emitter_set_width`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_width(emitter: *mut yaml_emitter_t, width: c_int) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            (*emitter).best_width = if width >= 0 { width } else { -1 };
            st.emitter.set_width(width);
        }
    })
}

/// C: `yaml_emitter_set_unicode`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_unicode(emitter: *mut yaml_emitter_t, unicode: c_int) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            (*emitter).unicode = (unicode != 0) as c_int;
            st.emitter.set_unicode(unicode != 0);
        }
    })
}

/// C: `yaml_emitter_set_break`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_set_break(emitter: *mut yaml_emitter_t, line_break: c_int) {
    guard_emitter(emitter, (), || {
        // SAFETY: `emitter` is valid.
        unsafe {
            let Some(st) = state(emitter) else { return };
            (*emitter).line_break = line_break;
            st.emitter.set_break(break_from_c(line_break));
        }
    })
}

/// C: `yaml_emitter_emit`. The emitter takes ownership of the event's content: the C event is freed and zeroed
/// whether or not the call succeeds.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_emit(
    emitter: *mut yaml_emitter_t,
    event: *mut yaml_event_t,
) -> c_int {
    guard_emitter(emitter, 0, || {
        // SAFETY: `emitter` and `event` are valid for the call.
        unsafe {
            if event.is_null() {
                return 0;
            }
            let converted = event_from_c(event);
            // The emitter owns the content now. The C leaves the caller's struct untouched (a shallow copy was
            // queued); here the strings are freed, but `type` and the marks stay readable and the payload is zeroed.
            let (kind, start_mark, end_mark) =
                ((*event).r#type, (*event).start_mark, (*event).end_mark);
            yaml_event_delete(event);
            (*event).r#type = kind;
            (*event).start_mark = start_mark;
            (*event).end_mark = end_mark;
            let Some(st) = state(emitter) else { return 0 };
            if st.panicked {
                return 0;
            }
            let Some(ev) = converted else {
                st.extra_error
                    .get_or_insert((YAML_EMITTER_ERROR, "event contains invalid UTF-8"));
                sync_out(emitter, st);
                return 0;
            };
            let r = st.emitter.emit(ev);
            sync_out(emitter, st);
            r.is_ok() as c_int
        }
    })
}

/// C: `yaml_emitter_open`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_open(emitter: *mut yaml_emitter_t) -> c_int {
    simple_call(emitter, |e| e.open())
}

/// C: `yaml_emitter_close`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_close(emitter: *mut yaml_emitter_t) -> c_int {
    simple_call(emitter, |e| e.close())
}

/// C: `yaml_emitter_flush`.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_flush(emitter: *mut yaml_emitter_t) -> c_int {
    simple_call(emitter, |e| e.flush())
}

fn simple_call(
    emitter: *mut yaml_emitter_t,
    f: impl FnOnce(&mut yaml::Emitter) -> Result<(), yaml::Error>,
) -> c_int {
    guard_emitter(emitter, 0, || {
        // SAFETY: `emitter` is valid for the call.
        unsafe {
            let Some(st) = state(emitter) else { return 0 };
            if st.panicked {
                return 0;
            }
            let r = f(&mut st.emitter);
            sync_out(emitter, st);
            r.is_ok() as c_int
        }
    })
}

/// C: `yaml_emitter_dump`. The document is deleted in every case, as the C does.
#[no_mangle]
pub unsafe extern "C" fn yaml_emitter_dump(
    emitter: *mut yaml_emitter_t,
    document: *mut yaml_document_t,
) -> c_int {
    guard_emitter(emitter, 0, || {
        // SAFETY: `emitter` and `document` are valid for the call.
        unsafe {
            if document.is_null() {
                return 0;
            }
            let converted = document_from_c(document);
            yaml_document_delete(document);
            let Some(st) = state(emitter) else { return 0 };
            if st.panicked {
                return 0;
            }
            let Some(doc) = converted else {
                st.extra_error
                    .get_or_insert((YAML_EMITTER_ERROR, "document contains invalid UTF-8"));
                sync_out(emitter, st);
                return 0;
            };
            let r = st.emitter.dump(doc);
            sync_out(emitter, st);
            r.is_ok() as c_int
        }
    })
}

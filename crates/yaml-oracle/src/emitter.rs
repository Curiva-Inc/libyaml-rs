//! `OracleEmitter`: the C `yaml_emitter_t` behind the same API shape as `yaml::Emitter`.

use crate::convert::*;
use crate::ffi::*;
use std::ffi::c_void;
use std::io::Write;
use std::os::raw::c_int;
use std::panic::{catch_unwind, AssertUnwindSafe};
use yaml::*;

/// The `problem` of the `Err` returned by [`OracleEmitter::emit`]/[`OracleEmitter::dump`] when the C constructors
/// refused to build the event/document (so nothing reached the C emitter). Port and oracle cannot be compared on
/// such input; the difftest harness treats it as "not comparable".
pub const CONSTRUCT_FAILED: &str = "oracle: C constructor refused the event or document";

struct WriterState {
    writer: Box<dyn Write>,
}

unsafe extern "C" fn write_trampoline(data: *mut c_void, buffer: *mut u8, size: usize) -> c_int {
    // SAFETY: `data` is the boxed `WriterState` owned by the emitter wrapper.
    let state = &mut *(data as *mut WriterState);
    let slice = std::slice::from_raw_parts(buffer, size);
    match catch_unwind(AssertUnwindSafe(|| state.writer.write_all(slice))) {
        Ok(Ok(())) => 1,
        _ => 0,
    }
}

/// The original C emitter.
pub struct OracleEmitter {
    raw: Box<yaml_emitter_t>,
    out_buffer: Option<Box<[u8]>>,
    out_written: Box<usize>,
    writer: Option<Box<WriterState>>,
    last_construct_failed: bool,
}

impl Default for OracleEmitter {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for OracleEmitter {
    fn drop(&mut self) {
        // SAFETY: initialised in `new`; deleted exactly once (before the output buffers drop).
        unsafe { c_yaml_emitter_delete(&mut *self.raw) };
    }
}

fn construct_error() -> Error {
    Error {
        kind: ErrorType::NoError,
        problem: Some(CONSTRUCT_FAILED),
        ..Error::default()
    }
}

impl OracleEmitter {
    /// C: `yaml_emitter_initialize` (buffers zero-filled for determinism).
    pub fn new() -> OracleEmitter {
        // SAFETY: plain old data, memset by the initialiser anyway.
        let mut raw: Box<yaml_emitter_t> = Box::new(unsafe { std::mem::zeroed() });
        // SAFETY: valid pointer.
        let ok = unsafe { c_yaml_emitter_initialize(&mut *raw) };
        assert!(ok != 0, "yaml_emitter_initialize failed");
        // SAFETY: buffers allocated by the initialiser.
        unsafe {
            let b = &raw.buffer;
            std::ptr::write_bytes(b.start, 0, b.end.offset_from(b.start) as usize);
            let r = &raw.raw_buffer;
            std::ptr::write_bytes(r.start, 0, r.end.offset_from(r.start) as usize);
        }
        OracleEmitter {
            raw,
            out_buffer: None,
            out_written: Box::new(0),
            writer: None,
            last_construct_failed: false,
        }
    }

    /// C: `yaml_emitter_set_output_string` on a buffer of `limit` bytes owned by the wrapper.
    pub fn set_output_string(&mut self, limit: usize) {
        assert!(
            self.out_buffer.is_none() && self.writer.is_none(),
            "You can set the output only once."
        );
        let mut buf = vec![0u8; limit].into_boxed_slice();
        let ptr = buf.as_mut_ptr();
        self.out_buffer = Some(buf);
        // SAFETY: the buffer and the counter live as long as the emitter (stable heap addresses).
        unsafe {
            c_yaml_emitter_set_output_string(&mut *self.raw, ptr, limit, &mut *self.out_written)
        };
    }

    /// C: `yaml_emitter_set_output`: any writer. A failed write is the handler returning 0.
    pub fn set_output<W: Write + 'static>(&mut self, writer: W) {
        assert!(
            self.out_buffer.is_none() && self.writer.is_none(),
            "You can set the output only once."
        );
        let mut state = Box::new(WriterState {
            writer: Box::new(writer),
        });
        let ptr = &mut *state as *mut WriterState as *mut c_void;
        self.writer = Some(state);
        // SAFETY: the state lives as long as the emitter.
        unsafe { c_yaml_emitter_set_output(&mut *self.raw, write_trampoline, ptr) };
    }

    /// The bytes written to a string output (`*size_written`).
    pub fn output_string(&self) -> &[u8] {
        match &self.out_buffer {
            Some(b) => &b[..(*self.out_written).min(b.len())],
            None => &[],
        }
    }

    pub fn set_encoding(&mut self, encoding: Encoding) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_encoding(&mut *self.raw, encoding as u32) }
    }

    pub fn set_canonical(&mut self, canonical: bool) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_canonical(&mut *self.raw, canonical as i32) }
    }

    pub fn set_indent(&mut self, indent: i32) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_indent(&mut *self.raw, indent) }
    }

    pub fn set_width(&mut self, width: i32) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_width(&mut *self.raw, width) }
    }

    pub fn set_unicode(&mut self, unicode: bool) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_unicode(&mut *self.raw, unicode as i32) }
    }

    pub fn set_break(&mut self, line_break: Break) {
        // SAFETY: valid emitter.
        unsafe { c_yaml_emitter_set_break(&mut *self.raw, line_break as u32) }
    }

    /// The error state: `kind` and `problem` only (the rest stays default, like the port's emitter).
    pub fn error(&self) -> Error {
        Error {
            kind: error_type(self.raw.error),
            // SAFETY: `problem` is null or a static C string.
            problem: unsafe { intern(self.raw.problem) },
            ..Error::default()
        }
    }

    /// True if the last `emit`/`dump` failed in the C constructors, before reaching the C emitter.
    pub fn last_construct_failed(&self) -> bool {
        self.last_construct_failed
    }

    /// C: `yaml_emitter_emit` (the event is built with the C constructors; the C emitter takes ownership).
    pub fn emit(&mut self, event: Event) -> Result<(), Error> {
        self.last_construct_failed = false;
        let mut ev = match event_to_c(&event) {
            Ok(e) => e,
            Err(_) => {
                self.last_construct_failed = true;
                return Err(construct_error());
            }
        };
        // SAFETY: ownership of `ev` passes to the emitter, also on failure.
        if unsafe { c_yaml_emitter_emit(&mut *self.raw, &mut ev) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// C: `yaml_emitter_open`.
    pub fn open(&mut self) -> Result<(), Error> {
        // SAFETY: valid emitter.
        if unsafe { c_yaml_emitter_open(&mut *self.raw) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// C: `yaml_emitter_close`.
    pub fn close(&mut self) -> Result<(), Error> {
        // SAFETY: valid emitter.
        if unsafe { c_yaml_emitter_close(&mut *self.raw) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// C: `yaml_emitter_dump`. The emitter takes the C document (also on failure). Like the C, a dump without a
    /// previous `open` is an API misuse (the C asserts `opened`; with `NDEBUG` it is undefined), so the wrapper
    /// opens the emitter itself in that case, as `yaml_emitter_dump` does when `!opened`.
    pub fn dump(&mut self, document: Document) -> Result<(), Error> {
        self.last_construct_failed = false;
        let mut d = match document_to_c(&document) {
            Ok(d) => d,
            Err(_) => {
                self.last_construct_failed = true;
                return Err(construct_error());
            }
        };
        // SAFETY: ownership of `d` passes to the emitter.
        if unsafe { c_yaml_emitter_dump(&mut *self.raw, &mut d) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }

    /// C: `yaml_emitter_flush`.
    pub fn flush(&mut self) -> Result<(), Error> {
        // SAFETY: valid emitter with an output set.
        if unsafe { c_yaml_emitter_flush(&mut *self.raw) } == 0 {
            Err(self.error())
        } else {
            Ok(())
        }
    }
}

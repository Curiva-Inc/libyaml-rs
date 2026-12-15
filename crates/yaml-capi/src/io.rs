//! `Read` / `Write` adapters over the C input and output sources. C: the read and write handlers of src/api.c.

use crate::structs::*;
use libc::{c_int, c_void, FILE};
use std::io::{self, Read, Write};

/// `yaml_string_read_handler`: reads straight from the caller's memory (no copy of the whole input).
pub(crate) struct StringInput {
    pub ptr: *const u8,
    pub len: usize,
    pub pos: usize,
}

impl Read for StringInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.len - self.pos);
        if n > 0 {
            // SAFETY: `ptr..ptr+len` is readable for the life of the parser (caller's contract); pos + n <= len.
            unsafe { std::ptr::copy_nonoverlapping(self.ptr.add(self.pos), buf.as_mut_ptr(), n) };
            self.pos += n;
        }
        Ok(n)
    }
}

/// `yaml_file_read_handler`: `*size_read = fread(...); return !ferror(file);`.
pub(crate) struct FileInput {
    pub file: *mut FILE,
}

impl Read for FileInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // SAFETY: `file` is a valid FILE* for the life of the parser (caller's contract); buf is writable.
        unsafe {
            let n = libc::fread(buf.as_mut_ptr() as *mut c_void, 1, buf.len(), self.file);
            if libc::ferror(self.file) != 0 {
                Err(io::Error::other("input error"))
            } else {
                Ok(n)
            }
        }
    }
}

/// A caller-supplied `yaml_read_handler_t`.
pub(crate) struct HandlerInput {
    pub handler: yaml_read_handler_t,
    pub data: *mut c_void,
}

impl Read for HandlerInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut size_read: usize = 0;
        // SAFETY: the handler contract of yaml.h: it fills at most `size` bytes of `buffer`.
        let ok = unsafe { (self.handler)(self.data, buf.as_mut_ptr(), buf.len(), &mut size_read) };
        if ok == 0 {
            Err(io::Error::other("input error"))
        } else {
            Ok(size_read.min(buf.len()))
        }
    }
}

/// `yaml_string_write_handler`, with exactly the C overflow semantics.
pub(crate) struct StringOutput {
    pub buffer: *mut u8,
    pub size: usize,
    pub size_written: *mut usize,
}

impl Write for StringOutput {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // SAFETY: `buffer..buffer+size` is writable and `size_written` valid (caller's contract of
        // yaml_emitter_set_output_string); written <= size is maintained below.
        unsafe {
            let written = *self.size_written;
            let room = self.size.wrapping_sub(written);
            if room < data.len() {
                // C: copy the part that fits, report the buffer as full, fail.
                std::ptr::copy_nonoverlapping(data.as_ptr(), self.buffer.add(written), room);
                *self.size_written = self.size;
                return Err(io::Error::other("write error"));
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.buffer.add(written), data.len());
            *self.size_written = written + data.len();
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `yaml_file_write_handler`: succeeds only if `fwrite` wrote everything.
pub(crate) struct FileOutput {
    pub file: *mut FILE,
}

impl Write for FileOutput {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // SAFETY: `file` is a valid FILE* for the life of the emitter (caller's contract).
        let n = unsafe { libc::fwrite(data.as_ptr() as *const c_void, 1, data.len(), self.file) };
        if n == data.len() {
            Ok(n)
        } else {
            Err(io::Error::other("write error"))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A caller-supplied `yaml_write_handler_t`.
pub(crate) struct HandlerOutput {
    pub handler: yaml_write_handler_t,
    pub data: *mut c_void,
}

impl Write for HandlerOutput {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // SAFETY: the handler contract of yaml.h; it only reads `size` bytes (the header's `unsigned char *` is
        // not const, but the C emitter hands it its own buffer).
        let ok: c_int = unsafe { (self.handler)(self.data, data.as_ptr() as *mut u8, data.len()) };
        if ok == 0 {
            Err(io::Error::other("write error"))
        } else {
            Ok(data.len())
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

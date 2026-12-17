//! Output buffering and UTF-8/UTF-16 encoding. C: src/writer.c.
//!
//! The C emitter appends to a fixed `OUTPUT_BUFFER_SIZE` buffer and calls `yaml_emitter_flush` when fewer than six
//! bytes are free; the write handler sees exactly those chunks (a string output overflows in the middle of a chunk,
//! see [`Emitter::write_out`]). `buf.len()` plays the role of `buffer.pointer - buffer.start`.

use crate::emitter::{Emitter, Output};
use crate::types::*;

/// C: `FLUSH`: `(pointer + 5 < end) || yaml_emitter_flush(emitter)`.
macro_rules! flush_check {
    ($e:expr) => {
        if !($e.buf.len() + 5 < OUTPUT_BUFFER_SIZE) {
            $e.flush_buffer()?;
        }
    };
}
pub(crate) use flush_check;

impl Emitter {
    /// C: `yaml_emitter_set_writer_error`.
    fn set_writer_error(&mut self, problem: &'static str) -> Fail {
        self.err.kind = ErrorType::Writer;
        self.err.problem = Some(problem);
        Fail
    }

    /// The write handler: C `yaml_string_write_handler`, `yaml_file_write_handler` or a user handler.
    /// Returns `false` when the C handler returns 0. With no output set the C asserts; here it is a failed write.
    fn write_out(&mut self, data: &[u8]) -> bool {
        match &mut self.output {
            Output::None => false,
            Output::String { limit } => {
                let remaining = *limit - self.out.len();
                if remaining < data.len() {
                    self.out.extend_from_slice(&data[..remaining]);
                    false
                } else {
                    self.out.extend_from_slice(data);
                    true
                }
            }
            Output::Writer(w) => w.write_all(data).is_ok(),
        }
    }

    /// C: `yaml_emitter_flush`.
    pub(crate) fn flush_buffer(&mut self) -> Result<(), Fail> {
        // `buffer.last = buffer.pointer; buffer.pointer = buffer.start;` Whatever happens next, the pointer is at
        // the start again (after a failed write the unwritten data is overwritten by later output).
        let data = std::mem::take(&mut self.buf);
        let result = self.flush_data(&data);
        let mut data = data;
        // After a failed UTF-16 write the C recode loop has already advanced `buffer.pointer` to `buffer.last`, so
        // the failed chunk stays pending and is re-sent by the next flush (the UTF-8 path leaves the pointer at the
        // start, so there the chunk is simply overwritten).
        if !(result.is_err() && self.encoding != Encoding::Utf8) {
            data.clear();
        }
        self.buf = data;
        result
    }

    fn flush_data(&mut self, data: &[u8]) -> Result<(), Fail> {
        if data.is_empty() {
            return Ok(());
        }

        if self.encoding == Encoding::Utf8 {
            if self.write_out(data) {
                return Ok(());
            }
            return Err(self.set_writer_error("write error"));
        }

        // Recode the buffer into the raw buffer. (As in C, the raw buffer is only emptied after a successful write,
        // so a failed write leaves stale data in front of the next chunk.)
        let (low, high) = if self.encoding == Encoding::Utf16Le {
            (0, 1)
        } else {
            (1, 0)
        };
        let mut raw = std::mem::take(&mut self.raw_buf);
        let mut p = 0;
        while p != data.len() {
            let octet = data[p];
            let width: usize = if octet & 0x80 == 0x00 {
                1
            } else if octet & 0xE0 == 0xC0 {
                2
            } else if octet & 0xF0 == 0xE0 {
                3
            } else if octet & 0xF8 == 0xF0 {
                4
            } else {
                0
            };
            let mut value: u32 = if octet & 0x80 == 0x00 {
                (octet & 0x7F) as u32
            } else if octet & 0xE0 == 0xC0 {
                (octet & 0x1F) as u32
            } else if octet & 0xF0 == 0xE0 {
                (octet & 0x0F) as u32
            } else if octet & 0xF8 == 0xF0 {
                (octet & 0x07) as u32
            } else {
                0
            };
            for k in 1..width {
                let o = data.get(p + k).copied().unwrap_or(0);
                value = (value << 6).wrapping_add((o & 0x3F) as u32);
            }
            // DEVIATION: the C loops forever on a byte that is not a UTF-8 lead byte (width 0); the buffer only
            // ever holds valid UTF-8 produced by the emitter, so this is unreachable. Skip the byte instead.
            p += width.max(1);

            let mut chunk = [0u8; 4];
            if value < 0x10000 {
                chunk[high] = (value >> 8) as u8;
                chunk[low] = (value & 0xFF) as u8;
                raw.extend_from_slice(&chunk[..2]);
            } else {
                // The C code computes the low surrogate's high byte as `0xDC + ((value >> 8) & 0xFF)` (not `& 3`),
                // so characters above U+FFFF come out wrong; reproduced as is.
                value -= 0x10000;
                chunk[high] = 0xD8u32.wrapping_add(value >> 18) as u8;
                chunk[low] = ((value >> 10) & 0xFF) as u8;
                chunk[high + 2] = 0xDCu32.wrapping_add((value >> 8) & 0xFF) as u8;
                chunk[low + 2] = (value & 0xFF) as u8;
                raw.extend_from_slice(&chunk);
            }
        }

        let ok = self.write_out(&raw);
        if ok {
            raw.clear();
        }
        self.raw_buf = raw;
        if ok {
            Ok(())
        } else {
            Err(self.set_writer_error("write error"))
        }
    }

    /// Writes out what is buffered. STREAM-END and [`Emitter::close`] do this themselves; call it to push a
    /// partial stream to the output. C: `yaml_emitter_flush`.
    pub fn flush(&mut self) -> Result<(), Error> {
        self.flush_buffer().map_err(|_| self.err.clone())
    }
}

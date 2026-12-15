//! Input reading and UTF-8/UTF-16 decoding. C: src/reader.c.

use crate::api::Parser;
use crate::types::*;
use std::io::ErrorKind;

const BOM_UTF8: [u8; 3] = [0xef, 0xbb, 0xbf];
const BOM_UTF16LE: [u8; 2] = [0xff, 0xfe];
const BOM_UTF16BE: [u8; 2] = [0xfe, 0xff];

impl Parser {
    /// C: `yaml_parser_set_reader_error` (src/reader.c:18).
    fn set_reader_error(&mut self, problem: &'static str, offset: usize, value: i32) -> Fail {
        self.err.kind = ErrorType::Reader;
        self.err.problem = Some(problem);
        self.err.problem_offset = offset;
        self.err.problem_value = value;
        Fail
    }

    /// C: `yaml_parser_determine_encoding` (src/reader.c:42). Determines the input stream encoding by checking the
    /// BOM; UTF-8 is assumed when there is none.
    fn determine_encoding(&mut self) -> Result<(), Fail> {
        // Ensure that we had enough bytes in the raw buffer.
        while !self.eof && self.raw_last - self.raw_ptr < 3 {
            self.update_raw_buffer()?;
        }

        let raw = &self.raw_buffer[self.raw_ptr..self.raw_last];
        if raw.len() >= 2 && raw[..2] == BOM_UTF16LE {
            self.encoding = Encoding::Utf16Le;
            self.raw_ptr += 2;
            self.offset += 2;
        } else if raw.len() >= 2 && raw[..2] == BOM_UTF16BE {
            self.encoding = Encoding::Utf16Be;
            self.raw_ptr += 2;
            self.offset += 2;
        } else if raw.len() >= 3 && raw[..3] == BOM_UTF8 {
            self.encoding = Encoding::Utf8;
            self.raw_ptr += 3;
            self.offset += 3;
        } else {
            self.encoding = Encoding::Utf8;
        }
        Ok(())
    }

    /// C: `yaml_parser_update_raw_buffer` (src/reader.c:93).
    fn update_raw_buffer(&mut self) -> Result<(), Fail> {
        // Return if the raw buffer is full.
        if self.raw_ptr == 0 && self.raw_last == self.raw_buffer.len() {
            return Ok(());
        }

        // Return on EOF.
        if self.eof {
            return Ok(());
        }

        // Move the remaining bytes in the raw buffer to the beginning.
        if 0 < self.raw_ptr && self.raw_ptr < self.raw_last {
            self.raw_buffer.copy_within(self.raw_ptr..self.raw_last, 0);
        }
        self.raw_last -= self.raw_ptr;
        self.raw_ptr = 0;

        // Call the read handler to fill the buffer.
        let end = self.raw_buffer.len();
        let last = self.raw_last;
        let size_read = match self.read_handler.as_mut() {
            Some(handler) => loop {
                match handler.read(&mut self.raw_buffer[last..end]) {
                    Ok(n) => break Some(n.min(end - last)),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break None,
                }
            },
            None => None,
        };
        let Some(size_read) = size_read else {
            let offset = self.offset;
            return Err(self.set_reader_error("input error", offset, -1));
        };
        self.raw_last += size_read;
        if size_read == 0 {
            self.eof = true;
        }
        Ok(())
    }

    /// C: `yaml_parser_update_buffer` (src/reader.c:134). Ensures that the buffer contains at least `length`
    /// characters. The length is supposed to be significantly less than the buffer size.
    pub(crate) fn update_buffer(&mut self, length: usize) -> Result<(), Fail> {
        debug_assert!(self.read_handler.is_some(), "Read handler must be set.");
        let mut first = true;

        // If the EOF flag is set and the raw buffer is empty, do nothing.
        if self.eof && self.raw_ptr == self.raw_last {
            return Ok(());
        }

        // Return if the buffer contains enough characters.
        if self.unread >= length {
            return Ok(());
        }

        // Determine the input encoding if it is not known yet.
        if self.encoding == Encoding::Any {
            self.determine_encoding()?;
        }

        // Move the unread characters to the beginning of the buffer.
        if 0 < self.buf_ptr && self.buf_ptr < self.buf_last {
            let size = self.buf_last - self.buf_ptr;
            self.buffer.copy_within(self.buf_ptr..self.buf_last, 0);
            self.buf_ptr = 0;
            self.buf_last = size;
        } else if self.buf_ptr == self.buf_last {
            self.buf_ptr = 0;
            self.buf_last = 0;
        }

        // Fill the buffer until it has enough characters.
        while self.unread < length {
            // Fill the raw buffer if necessary.
            if !first || self.raw_ptr == self.raw_last {
                self.update_raw_buffer()?;
            }
            first = false;

            // Decode the raw buffer.
            while self.raw_ptr != self.raw_last {
                let mut value: u32 = 0;
                let mut incomplete = false;
                let width: usize;
                let raw_unread = self.raw_last - self.raw_ptr;
                let raw = &self.raw_buffer[self.raw_ptr..self.raw_last];

                // Decode the next character.
                match self.encoding {
                    Encoding::Utf8 => {
                        // Determine the length of the UTF-8 sequence.
                        let octet = raw[0];
                        width = if octet & 0x80 == 0x00 {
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

                        // Check if the leading octet is valid.
                        if width == 0 {
                            let off = self.offset;
                            return Err(self.set_reader_error(
                                "invalid leading UTF-8 octet",
                                off,
                                octet as i32,
                            ));
                        }

                        // Check if the raw buffer contains an incomplete character.
                        if width > raw_unread {
                            if self.eof {
                                let off = self.offset;
                                return Err(self.set_reader_error(
                                    "incomplete UTF-8 octet sequence",
                                    off,
                                    -1,
                                ));
                            }
                            incomplete = true;
                        } else {
                            // Decode the leading octet.
                            value = if octet & 0x80 == 0x00 {
                                (octet & 0x7F) as u32
                            } else if octet & 0xE0 == 0xC0 {
                                (octet & 0x1F) as u32
                            } else if octet & 0xF0 == 0xE0 {
                                (octet & 0x0F) as u32
                            } else {
                                (octet & 0x07) as u32
                            };

                            // Check and decode the trailing octets.
                            for k in 1..width {
                                let octet = raw[k];
                                // Check if the octet is valid.
                                if octet & 0xC0 != 0x80 {
                                    let off = self.offset + k;
                                    return Err(self.set_reader_error(
                                        "invalid trailing UTF-8 octet",
                                        off,
                                        octet as i32,
                                    ));
                                }
                                // Decode the octet.
                                value = (value << 6).wrapping_add((octet & 0x3F) as u32);
                            }

                            // Check the length of the sequence against the value.
                            if !(width == 1
                                || (width == 2 && value >= 0x80)
                                || (width == 3 && value >= 0x800)
                                || (width == 4 && value >= 0x10000))
                            {
                                let off = self.offset;
                                return Err(self.set_reader_error(
                                    "invalid length of a UTF-8 sequence",
                                    off,
                                    -1,
                                ));
                            }

                            // Check the range of the value.
                            if (0xD800..=0xDFFF).contains(&value) || value > 0x10FFFF {
                                let off = self.offset;
                                return Err(self.set_reader_error(
                                    "invalid Unicode character",
                                    off,
                                    value as i32,
                                ));
                            }
                        }
                    }

                    Encoding::Utf16Le | Encoding::Utf16Be => {
                        let (low, high) = if self.encoding == Encoding::Utf16Le {
                            (0usize, 1usize)
                        } else {
                            (1usize, 0usize)
                        };

                        // Check for incomplete UTF-16 character.
                        if raw_unread < 2 {
                            if self.eof {
                                let off = self.offset;
                                return Err(self.set_reader_error(
                                    "incomplete UTF-16 character",
                                    off,
                                    -1,
                                ));
                            }
                            incomplete = true;
                            width = 0;
                        } else {
                            // Get the character.
                            value = raw[low] as u32 + ((raw[high] as u32) << 8);

                            // Check for unexpected low surrogate area.
                            if value & 0xFC00 == 0xDC00 {
                                let off = self.offset;
                                return Err(self.set_reader_error(
                                    "unexpected low surrogate area",
                                    off,
                                    value as i32,
                                ));
                            }

                            // Check for a high surrogate area.
                            if value & 0xFC00 == 0xD800 {
                                width = 4;

                                // Check for incomplete surrogate pair.
                                if raw_unread < 4 {
                                    if self.eof {
                                        let off = self.offset;
                                        return Err(self.set_reader_error(
                                            "incomplete UTF-16 surrogate pair",
                                            off,
                                            -1,
                                        ));
                                    }
                                    incomplete = true;
                                } else {
                                    // Get the next character.
                                    let value2 =
                                        raw[low + 2] as u32 + ((raw[high + 2] as u32) << 8);

                                    // Check for a low surrogate area.
                                    if value2 & 0xFC00 != 0xDC00 {
                                        let off = self.offset + 2;
                                        return Err(self.set_reader_error(
                                            "expected low surrogate area",
                                            off,
                                            value2 as i32,
                                        ));
                                    }

                                    // Generate the value of the surrogate pair.
                                    value = 0x10000 + ((value & 0x3FF) << 10) + (value2 & 0x3FF);
                                }
                            } else {
                                width = 2;
                            }
                        }
                    }

                    Encoding::Any => {
                        unreachable!("the encoding is determined above");
                    }
                }

                // Check if the raw buffer contains enough bytes to form a character.
                if incomplete {
                    break;
                }

                // Check if the character is in the allowed range:
                //      #x9 | #xA | #xD | [#x20-#x7E]               (8 bit)
                //      | #x85 | [#xA0-#xD7FF] | [#xE000-#xFFFD]    (16 bit)
                //      | [#x10000-#x10FFFF]                        (32 bit)
                if !(value == 0x09
                    || value == 0x0A
                    || value == 0x0D
                    || (0x20..=0x7E).contains(&value)
                    || value == 0x85
                    || (0xA0..=0xD7FF).contains(&value)
                    || (0xE000..=0xFFFD).contains(&value)
                    || (0x10000..=0x10FFFF).contains(&value))
                {
                    let off = self.offset;
                    return Err(self.set_reader_error(
                        "control characters are not allowed",
                        off,
                        value as i32,
                    ));
                }

                // DEVIATION: the C writes past the end of the buffer if it is too small for the decoded
                // characters (it cannot happen for the lengths the library asks for); here decoding stops.
                if self.buf_last + 4 > self.buffer.len() {
                    return Ok(());
                }

                // Move the raw pointers.
                self.raw_ptr += width;
                self.offset += width;

                // Finally put the character into the buffer.
                let last = self.buf_last;
                if value <= 0x7F {
                    // 0000 0000-0000 007F -> 0xxxxxxx
                    self.buffer[last] = value as u8;
                    self.buf_last += 1;
                } else if value <= 0x7FF {
                    // 0000 0080-0000 07FF -> 110xxxxx 10xxxxxx
                    self.buffer[last] = (0xC0 + (value >> 6)) as u8;
                    self.buffer[last + 1] = (0x80 + (value & 0x3F)) as u8;
                    self.buf_last += 2;
                } else if value <= 0xFFFF {
                    // 0000 0800-0000 FFFF -> 1110xxxx 10xxxxxx 10xxxxxx
                    self.buffer[last] = (0xE0 + (value >> 12)) as u8;
                    self.buffer[last + 1] = (0x80 + ((value >> 6) & 0x3F)) as u8;
                    self.buffer[last + 2] = (0x80 + (value & 0x3F)) as u8;
                    self.buf_last += 3;
                } else {
                    // 0001 0000-0010 FFFF -> 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx
                    self.buffer[last] = (0xF0 + (value >> 18)) as u8;
                    self.buffer[last + 1] = (0x80 + ((value >> 12) & 0x3F)) as u8;
                    self.buffer[last + 2] = (0x80 + ((value >> 6) & 0x3F)) as u8;
                    self.buffer[last + 3] = (0x80 + (value & 0x3F)) as u8;
                    self.buf_last += 4;
                }

                self.unread += 1;
            }

            // On EOF, put NUL into the buffer and return.
            if self.eof {
                if self.buf_last < self.buffer.len() {
                    self.buffer[self.buf_last] = 0;
                    self.buf_last += 1;
                }
                self.unread += 1;
                return Ok(());
            }
        }

        if self.offset >= MAX_FILE_SIZE {
            let off = self.offset;
            return Err(self.set_reader_error("input is too long", off, -1));
        }

        Ok(())
    }

    /// The public face of `yaml_parser_update_buffer`, for the C ABI crate and the `test-reader` port.
    #[doc(hidden)]
    pub fn reader_update_buffer(&mut self, length: usize) -> Result<(), Error> {
        self.update_buffer(length).map_err(|_| self.fail_error())
    }

    /// The whole fixed-size decoded-input buffer (C: `buffer.start .. buffer.end`). It is never reallocated, so
    /// the address is stable for the lifetime of the parser. For the C ABI crate and the `test-reader` port.
    #[doc(hidden)]
    pub fn reader_buffer(&self) -> &[u8] {
        &self.buffer
    }

    /// `(buffer.pointer - buffer.start, buffer.last - buffer.start, unread)`.
    #[doc(hidden)]
    pub fn reader_positions(&self) -> (usize, usize, usize) {
        (self.buf_ptr, self.buf_last, self.unread)
    }

    /// Sets `buffer.pointer` (offset from the start) and `unread`, as a C caller that advances
    /// `parser->buffer.pointer` and `parser->unread` by hand does (see tests/test-reader.c).
    #[doc(hidden)]
    pub fn reader_set_positions(&mut self, buf_ptr: usize, unread: usize) {
        self.buf_ptr = buf_ptr;
        self.unread = unread;
    }

    /// C: `parser->eof`.
    #[doc(hidden)]
    pub fn reader_eof(&self) -> bool {
        self.eof
    }

    /// C: `parser->encoding`.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// C: `parser->offset`.
    #[doc(hidden)]
    pub fn reader_offset(&self) -> usize {
        self.offset
    }

    /// C: `parser->stream_start_produced` / `stream_end_produced`.
    #[doc(hidden)]
    pub fn stream_flags(&self) -> (bool, bool) {
        (self.stream_start_produced, self.stream_end_produced)
    }
}

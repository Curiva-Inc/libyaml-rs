//! tests/test-reader.c
//!
//! Drives the reader through the `#[doc(hidden)]` accessors of `yaml::Parser`, the way the C test pokes at
//! `parser.buffer`, `parser.unread` and `parser.eof` and calls the non-public `yaml_parser_update_buffer`.
use super::test_reader_data::{BOMS, BOM_ORIGINAL, UTF8_SEQUENCES};
use crate::cutil::cstr;
use crate::{c_assert, cprintf};
use yaml::{ErrorType, Parser};

const LONG: usize = 100000;

fn reader_error(parser: &Parser) -> String {
    let e = parser.error();
    if e.problem_value != -1 {
        format!(
            "(reader error: {}: #{:X} at {})\n",
            e.problem.unwrap_or("(null)"),
            e.problem_value as u32,
            e.problem_offset as i64
        )
    } else {
        format!(
            "(reader error: {} at {})\n",
            e.problem.unwrap_or("(null)"),
            e.problem_offset as i64
        )
    }
}

fn check_utf8_sequences() -> i32 {
    let mut failed = 0;
    cprintf!("checking utf-8 sequences...\n");
    for (title, test, check) in UTF8_SEQUENCES {
        let mut start = 0;
        let mut end = 0;
        cprintf!("\t{}:\n", title);
        loop {
            while test[end] != b'|' && test[end] != b'!' {
                end += 1;
            }
            let mut parser = Parser::new();
            parser.set_input_string(&test[start..end]);
            let result = parser.reader_update_buffer(end - start).is_ok() as i32;
            if result != *check {
                cprintf!("\t\t- ");
                failed += 1;
            } else {
                cprintf!("\t\t+ ");
            }
            let e = parser.error();
            if e.kind == ErrorType::NoError {
                cprintf!("(no error)\n");
            } else if e.kind == ErrorType::Reader {
                cprintf!("{}", reader_error(&parser));
            }
            if test[end] == b'!' {
                break;
            }
            end += 1;
            start = end;
        }
        cprintf!("\n");
    }
    cprintf!("checking utf-8 sequences: {} fail(s)\n", failed);
    failed
}

fn check_boms() -> i32 {
    let mut failed = 0;
    cprintf!("checking boms...\n");
    for (title, test, check) in BOMS {
        let mut end = 0;
        while test[end] != b'!' {
            end += 1;
        }
        cprintf!("\t{}: ", title);
        let mut parser = Parser::new();
        parser.set_input_string(&test[..end]);
        let result = parser.reader_update_buffer(end);
        if result.is_err() {
            let e = parser.error();
            cprintf!(
                "- (reader error: {} at {})\n",
                e.problem.unwrap_or("(null)"),
                e.problem_offset as i64
            );
            failed += 1;
        } else {
            let (_, _, unread) = parser.reader_positions();
            let n = *check as usize;
            if unread as i64 != *check as i64 {
                cprintf!(
                    "- (length={} while expected length={})\n",
                    unread as i64,
                    check
                );
                failed += 1;
            } else if parser.reader_buffer()[..n] != BOM_ORIGINAL[..n] {
                cprintf!("- (value '");
                crate::cstdio::put(cstr(parser.reader_buffer()));
                cprintf!("' does not equal to the original value '");
                crate::cstdio::put(cstr(BOM_ORIGINAL));
                cprintf!("')\n");
                failed += 1;
            } else {
                cprintf!("+\n");
            }
        }
    }
    cprintf!("checking boms: {} fail(s)\n", failed);
    failed
}

/// The shared body of `check_long_utf8` and `check_long_utf16`.
fn check_long(input: &[u8], name: &str) -> i32 {
    let mut failed = 0;
    cprintf!("checking a long {} sequence...\n", name);
    let mut parser = Parser::new();
    parser.set_input_string(input);
    let fail_reader = |parser: &Parser| {
        let e = parser.error();
        cprintf!(
            "\treader error: {} at {}\n",
            e.problem.unwrap_or("(null)"),
            e.problem_offset as i64
        );
    };
    for k in 0..LONG {
        if parser.reader_positions().2 == 0 && parser.reader_update_buffer(1).is_err() {
            fail_reader(&parser);
            failed = 1;
            break;
        }
        if parser.reader_positions().2 == 0 {
            cprintf!("\tnot enough characters at {}\n", k);
            failed = 1;
            break;
        }
        let (ch0, ch1) = if k % 2 == 1 {
            (0xd0u8, 0x90u8)
        } else {
            (0xd0, 0xaf)
        };
        let (ptr, _, unread) = parser.reader_positions();
        let (b0, b1) = (parser.reader_buffer()[ptr], parser.reader_buffer()[ptr + 1]);
        if b0 != ch0 || b1 != ch1 {
            cprintf!(
                "\tincorrect UTF-8 sequence: {:X} {:X} instead of {:X} {:X}\n",
                b0,
                b1,
                ch0,
                ch1
            );
            failed = 1;
            break;
        }
        parser.reader_set_positions(ptr + 2, unread.wrapping_sub(1));
    }
    if failed == 0 {
        if parser.reader_update_buffer(1).is_err() {
            fail_reader(&parser);
            failed = 1;
        } else {
            let (ptr, _, unread) = parser.reader_positions();
            let c = parser.reader_buffer()[ptr];
            if c != 0 {
                cprintf!(
                    "\texpected NUL, found {:X} (eof={}, unread={})\n",
                    c,
                    parser.reader_eof() as i32,
                    unread as i64
                );
                failed = 1;
            }
        }
    }
    cprintf!("checking a long {} sequence: {} fail(s)\n", name, failed);
    failed
}

fn check_long_utf8() -> i32 {
    let mut buffer = vec![0xefu8, 0xbb, 0xbf];
    for j in 0..LONG {
        buffer.push(0xd0);
        buffer.push(if j % 2 == 1 { 0x90 } else { 0xaf });
    }
    check_long(&buffer, "utf8")
}

fn check_long_utf16() -> i32 {
    let mut buffer = vec![0xffu8, 0xfe];
    for j in 0..LONG {
        buffer.push(if j % 2 == 1 { 0x10 } else { b'/' });
        buffer.push(0x04);
    }
    check_long(&buffer, "utf16")
}

pub fn main(_argv: &[Vec<u8>]) -> i32 {
    c_assert!(true, "test-reader.c", 215, "check_long_utf8", "buffer");
    check_utf8_sequences() + check_boms() + check_long_utf8() + check_long_utf16()
}

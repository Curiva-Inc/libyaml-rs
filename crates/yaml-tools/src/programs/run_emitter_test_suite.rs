//! tests/run-emitter-test-suite.c
//!
//! Quirks kept: the persistent 1024-byte `line` buffer (`line+5` may read bytes left over from earlier lines),
//! anchors and tags found by `strchr` anywhere in the line (including inside the value), values cut at the first NUL
//! (`length = -1`), the abort on a line longer than 1022 bytes or on a last line without a newline.
use crate::cstdio;
use crate::cutil::{cstr, fopen_rb, read_all};
use crate::evt;
use crate::report;
use crate::{c_assert, ceprintf};
use yaml::*;

const FILE: &str = "run-emitter-test-suite.c";

struct Stdout;

impl std::io::Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        cstdio::put(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn usage(ret: i32) -> i32 {
    ceprintf!("Usage: run-emitter-test-suite [--directive (1.1|1.2)] [--flow (on|off|keep)] [<input-file>]\n");
    ret
}

fn starts(arg: &[u8], pat: &str) -> bool {
    crate::cutil::strncmp_eq(arg, pat.as_bytes(), pat.len())
}

/// Reads the C `fgets(line, 1023, input)` calls over the whole input.
struct LineReader {
    data: Vec<u8>,
    pos: usize,
}

impl LineReader {
    /// One `fgets`: up to 1022 bytes, stopping after a newline.
    fn fgets(&mut self) -> Option<&[u8]> {
        if self.pos >= self.data.len() {
            return None;
        }
        let rest = &self.data[self.pos..];
        let limit = rest.len().min(1022);
        let n = match rest[..limit].iter().position(|&c| c == b'\n') {
            Some(i) => i + 1,
            None => limit,
        };
        let r = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(r)
    }
}

struct Line {
    buf: [u8; 1024],
}

impl Line {
    fn cstr(&self) -> &[u8] {
        cstr(&self.buf)
    }
    /// `strncmp(line + off, pat, pat.len()) == 0`.
    fn at(&self, off: usize, pat: &str) -> bool {
        crate::cutil::strncmp_eq(&self.buf[off..], pat.as_bytes(), pat.len())
    }
    fn starts(&self, pat: &str) -> bool {
        self.at(0, pat)
    }

    /// `get_line`: false at end of input; aborts on "Line too long".
    fn get_line(&mut self, input: &mut LineReader) -> bool {
        let got = match input.fgets() {
            None => return false,
            Some(g) => g.to_vec(),
        };
        self.buf[..got.len()].copy_from_slice(&got);
        self.buf[got.len()] = 0;
        let s = cstr(&self.buf);
        match s.iter().position(|&c| c == b'\n') {
            None => {
                cstdio::eput(b"Line too long: '");
                cstdio::eput(s);
                cstdio::eput(b"'");
                cstdio::abort();
            }
            Some(i) => {
                self.buf[i] = 0;
            }
        }
        true
    }

    /// `get_anchor(sigil, line, anchor)`.
    fn get_anchor(&self, sigil: u8) -> Option<Vec<u8>> {
        let line = self.cstr();
        let start = line.iter().position(|&c| c == sigil)? + 1;
        let end = match line[start..].iter().position(|&c| c == b' ') {
            Some(i) => start + i,
            None => line.len(),
        };
        Some(line[start..end].to_vec())
    }

    /// `get_tag(line, tag)`.
    fn get_tag(&self) -> Option<Vec<u8>> {
        let line = self.cstr();
        let start = line.iter().position(|&c| c == b'<')?;
        let end = line.iter().position(|&c| c == b'>')?;
        if end < start + 1 {
            // C: memcpy with a negative (huge) size: undefined behaviour, a crash in practice.
            cstdio::abort();
        }
        Some(line[start + 1..end].to_vec())
    }

    /// `get_value`: the unescaped value (without the NUL cut) and its style.
    fn get_value(&self) -> (Vec<u8>, ScalarStyle) {
        let line = self.cstr();
        let end = line.len();
        let mut start: Option<usize> = None;
        let mut style = ScalarStyle::Any;
        let mut c = 4;
        while c < end {
            if line[c] == b' ' {
                let s = c + 1;
                let ch = line.get(s).copied().unwrap_or(0);
                let st = match ch {
                    b':' => ScalarStyle::Plain,
                    b'\'' => ScalarStyle::SingleQuoted,
                    b'"' => ScalarStyle::DoubleQuoted,
                    b'|' => ScalarStyle::Literal,
                    b'>' => ScalarStyle::Folded,
                    _ => {
                        start = None;
                        c += 1;
                        continue;
                    }
                };
                style = st;
                start = Some(s + 1);
                break;
            }
            c += 1;
        }
        let Some(start) = start else {
            cstdio::abort();
        };
        let mut value = Vec::new();
        let mut c = start;
        while c < end {
            if line[c] == b'\\' {
                c += 1;
                match line.get(c).copied().unwrap_or(0) {
                    b'\\' => value.push(b'\\'),
                    b'0' => value.push(0),
                    b'b' => value.push(8),
                    b'n' => value.push(b'\n'),
                    b'r' => value.push(b'\r'),
                    b't' => value.push(b'\t'),
                    _ => cstdio::abort(),
                }
            } else {
                value.push(line[c]);
            }
            c += 1;
        }
        (value, style)
    }
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    let mut input: Option<Box<dyn std::io::Read>> = None;
    let mut version_directive: Option<VersionDirective> = None;
    let mut foundfile = false;
    let mut minor = 0;
    let mut flow: i32 = -1;

    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        if starts(a, "--help") {
            return usage(0);
        }
        if starts(a, "-h") {
            return usage(0);
        }
        if starts(a, "--flow") {
            if i + 1 == argv.len() {
                return usage(1);
            }
            i += 1;
            let v = &argv[i];
            if starts(v, "keep") {
                flow = 0;
            } else if starts(v, "on") {
                flow = 1;
            } else if starts(v, "off") {
                flow = -1;
            } else {
                return usage(1);
            }
        } else if starts(a, "--directive") {
            if i + 1 == argv.len() {
                return usage(1);
            }
            i += 1;
            let v = &argv[i];
            if starts(v, "1.1") {
                minor = 1;
            } else if starts(v, "1.2") {
                minor = 2;
            } else {
                return usage(1);
            }
        } else if !foundfile {
            input = fopen_rb(a).map(|f| Box::new(f) as Box<dyn std::io::Read>);
            foundfile = true;
        }
        i += 1;
    }
    if minor != 0 {
        version_directive = Some(VersionDirective { major: 1, minor });
    }
    if !foundfile {
        input = Some(Box::new(std::io::stdin()));
    }
    c_assert!(input.is_some(), FILE, 72, "main", "input");
    let mut input = LineReader {
        data: read_all(input.unwrap()),
        pos: 0,
    };

    let mut emitter = Emitter::new();
    emitter.set_output(Stdout);
    emitter.set_canonical(false);
    emitter.set_unicode(false);

    let mut line = Line { buf: [0; 1024] };
    while line.get_line(&mut input) {
        let ev: Option<Event> = if line.starts("+STR") {
            evt::stream_start(Encoding::Utf8)
        } else if line.starts("-STR") {
            evt::stream_end()
        } else if line.starts("+DOC") {
            let implicit = !line.at(4, " ---");
            evt::document_start(version_directive, &[], implicit)
        } else if line.starts("-DOC") {
            let implicit = !line.at(4, " ...");
            evt::document_end(implicit)
        } else if line.starts("+MAP") {
            let mut style = MappingStyle::Block;
            if flow == 1 || (flow == 0 && line.at(5, "{}")) {
                style = MappingStyle::Flow;
            }
            let anchor = line.get_anchor(b'&');
            let tag = line.get_tag();
            evt::mapping_start(anchor.as_deref(), tag.as_deref(), false, style)
        } else if line.starts("-MAP") {
            evt::mapping_end()
        } else if line.starts("+SEQ") {
            let mut style = SequenceStyle::Block;
            if flow == 1 || (flow == 0 && line.at(5, "[]")) {
                style = SequenceStyle::Flow;
            }
            let anchor = line.get_anchor(b'&');
            let tag = line.get_tag();
            evt::sequence_start(anchor.as_deref(), tag.as_deref(), false, style)
        } else if line.starts("-SEQ") {
            evt::sequence_end()
        } else if line.starts("=VAL") {
            let (value, style) = line.get_value();
            let implicit = line.get_tag().is_none();
            let anchor = line.get_anchor(b'&');
            let tag = line.get_tag();
            evt::scalar_c(
                anchor.as_deref(),
                tag.as_deref(),
                &value,
                implicit,
                implicit,
                style,
            )
        } else if line.starts("=ALI") {
            match line.get_anchor(b'*') {
                // yaml_alias_event_initialize: assert(anchor)
                None => cstdio::assert_fail(
                    "src/api.c",
                    803,
                    "yaml_alias_event_initialize",
                    "anchor",
                ),
                Some(a) => evt::alias(&a),
            }
        } else {
            ceprintf!("Unknown event: '");
            cstdio::eput(line.cstr());
            ceprintf!("'\n");
            cstdio::flush();
            return 1;
        };

        let Some(event) = ev else {
            ceprintf!("Memory error: Not enough memory for creating an event\n");
            return 1;
        };
        if emitter.emit(event).is_err() {
            let text = report::emitter_error(emitter.error());
            cstdio::eput(text.as_bytes());
            return 1;
        }
    }
    cstdio::flush();
    0
}

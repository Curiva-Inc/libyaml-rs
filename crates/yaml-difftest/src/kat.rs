//! Known-answer helpers: the C library's own test programs (tests/run-parser-test-suite.c and
//! tests/run-emitter-test-suite.c) compiled against the renamed oracle objects, and the Rust re-implementation of
//! their text formats. They give ground truth for the oracle wrapper that does not go through the wrapper.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use yaml::*;

fn find_lib() -> PathBuf {
    let out = PathBuf::from(yaml_oracle::OUT_DIR);
    std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("libyaml_c_oracle")
                && p.extension().is_some_and(|e| e == "a")
        })
        .expect("oracle static library not found")
}

/// Builds the two C test programs once; returns (parser_tool, emitter_tool).
pub fn c_tools() -> &'static (PathBuf, PathBuf) {
    static TOOLS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let dir = PathBuf::from(yaml_oracle::OUT_DIR).join("c-tools");
        std::fs::create_dir_all(&dir).unwrap();
        let oracle = crate::corpus::oracle_dir();
        let lib = find_lib();
        let rename = PathBuf::from(yaml_oracle::OUT_DIR).join("oracle_rename.h");
        let build = |src: &str, out: &str| -> PathBuf {
            let exe = dir.join(out);
            let status = Command::new("cc")
                .arg("-O1")
                .arg("-w")
                .arg("-DYAML_DECLARE_STATIC")
                .arg("-include")
                .arg(&rename)
                .arg("-include")
                .arg("string.h")
                .arg(format!("-I{}", oracle.join("include").display()))
                .arg(oracle.join("tests").join(src))
                .arg(&lib)
                .arg("-o")
                .arg(&exe)
                .status()
                .expect("cc not available");
            assert!(status.success(), "building {src} failed");
            exe
        };
        (
            build("run-parser-test-suite.c", "run-parser-test-suite"),
            build("run-emitter-test-suite.c", "run-emitter-test-suite"),
        )
    })
}

/// Runs a tool with `input` on stdin: (stdout, success).
pub fn run_tool(tool: &Path, input: &[u8]) -> (Vec<u8>, bool) {
    let mut child = Command::new(tool)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    let _ = writer.join();
    (out.stdout, out.status.success())
}

fn push_escaped(out: &mut Vec<u8>, s: &[u8]) {
    for &c in s {
        match c {
            b'\\' => out.extend(b"\\\\"),
            0 => out.extend(b"\\0"),
            8 => out.extend(b"\\b"),
            b'\n' => out.extend(b"\\n"),
            b'\r' => out.extend(b"\\r"),
            b'\t' => out.extend(b"\\t"),
            c => out.push(c),
        }
    }
}

fn cstr_prefix(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]
}

/// One event in the format of run-parser-test-suite.c (default `--flow off`). Tags print with `%s` (up to a NUL).
pub fn format_event(ev: &Event, out: &mut Vec<u8>) {
    match &ev.data {
        EventData::None => out.push(b'\n'),
        EventData::StreamStart { .. } => out.extend(b"+STR\n"),
        EventData::StreamEnd => out.extend(b"-STR\n"),
        EventData::DocumentStart { implicit, .. } => {
            out.extend(b"+DOC");
            if !*implicit {
                out.extend(b" ---");
            }
            out.push(b'\n');
        }
        EventData::DocumentEnd { implicit } => {
            out.extend(b"-DOC");
            if !*implicit {
                out.extend(b" ...");
            }
            out.push(b'\n');
        }
        EventData::MappingStart { anchor, tag, .. }
        | EventData::SequenceStart { anchor, tag, .. } => {
            out.extend(if matches!(ev.data, EventData::MappingStart { .. }) {
                &b"+MAP"[..]
            } else {
                &b"+SEQ"[..]
            });
            if let Some(a) = anchor {
                out.extend(format!(" &{a}").bytes());
            }
            if let Some(t) = tag {
                out.extend(b" <");
                out.extend(cstr_prefix(t));
                out.push(b'>');
            }
            out.push(b'\n');
        }
        EventData::MappingEnd => out.extend(b"-MAP\n"),
        EventData::SequenceEnd => out.extend(b"-SEQ\n"),
        EventData::Scalar {
            anchor,
            tag,
            value,
            style,
            ..
        } => {
            out.extend(b"=VAL");
            if let Some(a) = anchor {
                out.extend(format!(" &{a}").bytes());
            }
            if let Some(t) = tag {
                out.extend(b" <");
                out.extend(cstr_prefix(t));
                out.push(b'>');
            }
            out.extend(match style {
                ScalarStyle::Plain => &b" :"[..],
                ScalarStyle::SingleQuoted => b" '",
                ScalarStyle::DoubleQuoted => b" \"",
                ScalarStyle::Literal => b" |",
                ScalarStyle::Folded => b" >",
                ScalarStyle::Any => panic!("scalar event with ANY style"),
            });
            push_escaped(out, value.as_bytes());
            out.push(b'\n');
        }
        EventData::Alias { anchor } => out.extend(format!("=ALI *{anchor}\n").bytes()),
    }
}

/// What run-parser-test-suite prints for `input`, built from the wrapper's events: the events up to the first error
/// (or stream end), and whether the run succeeded.
pub fn parser_tool_output_via_wrapper(input: &[u8]) -> (Vec<u8>, bool) {
    let mut p = yaml_oracle::OracleParser::new();
    p.set_input_string(input);
    let mut out = Vec::new();
    loop {
        match p.parse() {
            Err(_) => return (out, false),
            Ok(ev) => {
                format_event(&ev, &mut out);
                if ev.data == EventData::StreamEnd || ev.data == EventData::None {
                    return (out, true);
                }
            }
        }
    }
}

/// Builds the events the way run-emitter-test-suite.c does from its input text. `None` when the text contains
/// something the C program mishandles (long lines, `<>&*` inside values, escapes it aborts on).
pub fn events_from_text(text: &[u8]) -> Option<Vec<Event>> {
    let mut events = Vec::new();
    for line in text.split(|c| *c == b'\n') {
        if line.is_empty() {
            continue;
        }
        if line.len() >= 1000 {
            return None;
        }
        let s = std::str::from_utf8(line).ok()?;
        let get_anchor = |sigil: char| -> Option<String> {
            let i = s.find(sigil)?;
            let rest = &s[i + 1..];
            Some(rest[..rest.find(' ').unwrap_or(rest.len())].to_string())
        };
        let get_tag = || -> Option<Vec<u8>> {
            let a = s.find('<')?;
            let b = s.find('>')?;
            if b < a {
                return None;
            }
            Some(s.as_bytes()[a + 1..b].to_vec())
        };
        let data = if s.starts_with("+STR") {
            EventData::StreamStart {
                encoding: Encoding::Utf8,
            }
        } else if s.starts_with("-STR") {
            EventData::StreamEnd
        } else if let Some(rest) = s.strip_prefix("+DOC") {
            EventData::DocumentStart {
                version_directive: None,
                tag_directives: Vec::new(),
                implicit: !rest.starts_with(" ---"),
            }
        } else if let Some(rest) = s.strip_prefix("-DOC") {
            EventData::DocumentEnd {
                implicit: !rest.starts_with(" ..."),
            }
        } else if s.starts_with("+MAP") {
            EventData::MappingStart {
                anchor: get_anchor('&'),
                tag: get_tag(),
                implicit: false,
                style: MappingStyle::Block,
            }
        } else if s.starts_with("-MAP") {
            EventData::MappingEnd
        } else if s.starts_with("+SEQ") {
            EventData::SequenceStart {
                anchor: get_anchor('&'),
                tag: get_tag(),
                implicit: false,
                style: SequenceStyle::Block,
            }
        } else if s.starts_with("-SEQ") {
            EventData::SequenceEnd
        } else if s.starts_with("=VAL") {
            // Find the style marker as get_value does.
            let b = s.as_bytes();
            let mut start = None;
            let mut style = ScalarStyle::Any;
            for i in 4..b.len() {
                if b[i] == b' ' && i + 1 < b.len() {
                    let st = match b[i + 1] {
                        b':' => ScalarStyle::Plain,
                        b'\'' => ScalarStyle::SingleQuoted,
                        b'"' => ScalarStyle::DoubleQuoted,
                        b'|' => ScalarStyle::Literal,
                        b'>' => ScalarStyle::Folded,
                        _ => continue,
                    };
                    style = st;
                    start = Some(i + 2);
                    break;
                }
            }
            let start = start?;
            let raw = &b[start..];
            if raw.iter().any(|c| b"<>&*".contains(c)) {
                return None;
            }
            let mut value = Vec::new();
            let mut it = raw.iter();
            while let Some(&c) = it.next() {
                if c == b'\\' {
                    match it.next()? {
                        b'\\' => value.push(b'\\'),
                        b'0' => value.push(0),
                        b'b' => value.push(8),
                        b'n' => value.push(b'\n'),
                        b'r' => value.push(b'\r'),
                        b't' => value.push(b'\t'),
                        _ => return None,
                    }
                } else {
                    value.push(c);
                }
            }
            let value = String::from_utf8(cstr_prefix(&value).to_vec()).ok()?;
            let tag = get_tag();
            let implicit = tag.is_none();
            // The anchor is searched in the whole line: only the part before the style marker may hold one.
            let anchor = get_anchor('&');
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit: implicit,
                quoted_implicit: implicit,
                style,
            }
        } else if s.starts_with("=ALI") {
            EventData::Alias {
                anchor: get_anchor('*')?,
            }
        } else {
            return None;
        };
        events.push(Event {
            data,
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        });
    }
    Some(events)
}

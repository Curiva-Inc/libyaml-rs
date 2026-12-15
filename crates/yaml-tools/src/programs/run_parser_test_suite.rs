//! tests/run-parser-test-suite.c
use crate::cstdio;
use crate::cutil::{cstr, file_input, fopen_rb};
use crate::{c_assert, ceprintf};
use yaml::*;

const FILE: &str = "run-parser-test-suite.c";

fn starts(arg: &[u8], pat: &str) -> bool {
    crate::cutil::strncmp_eq(arg, pat.as_bytes(), pat.len())
}

fn usage(ret: i32) -> i32 {
    ceprintf!("Usage: libyaml-parser [--flow (on|off|keep)] [<input-file>]\n");
    ret
}

fn print_escaped(s: &[u8]) {
    let mut out = Vec::with_capacity(s.len());
    for &c in s {
        match c {
            b'\\' => out.extend_from_slice(b"\\\\"),
            0 => out.extend_from_slice(b"\\0"),
            8 => out.extend_from_slice(b"\\b"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            c => out.push(c),
        }
    }
    cstdio::put(&out);
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    let mut flow: i32 = -1;
    let mut foundfile = false;
    let mut input: Option<Box<dyn std::io::Read>> = None;
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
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
        } else if starts(a, "--help") {
            return usage(0);
        } else if starts(a, "-h") {
            return usage(0);
        } else if !foundfile {
            input = fopen_rb(a).map(|f| Box::new(f) as Box<dyn std::io::Read>);
            foundfile = true;
        } else {
            return usage(1);
        }
        i += 1;
    }
    if !foundfile {
        input = Some(Box::new(std::io::stdin()));
    }
    c_assert!(input.is_some(), FILE, 46, "main", "input");

    let mut parser = Parser::new();
    parser.set_input(file_input(input.unwrap()));

    loop {
        let event = match parser.parse() {
            Ok(e) => e,
            Err(_) => {
                let e = parser.error();
                if e.problem_mark.line != 0 || e.problem_mark.column != 0 {
                    ceprintf!(
                        "Parse error: {}\nLine: {} Column: {}\n",
                        e.problem.unwrap_or("(null)"),
                        (e.problem_mark.line as u64).wrapping_add(1),
                        (e.problem_mark.column as u64).wrapping_add(1)
                    );
                } else {
                    ceprintf!("Parse error: {}\n", e.problem.unwrap_or("(null)"));
                }
                return 1;
            }
        };
        let mut is_end = false;
        match &event.data {
            EventData::None => cstdio::put(b"???\n"),
            EventData::StreamStart { .. } => cstdio::put(b"+STR\n"),
            EventData::StreamEnd => {
                cstdio::put(b"-STR\n");
                is_end = true;
            }
            EventData::DocumentStart { implicit, .. } => {
                cstdio::put(b"+DOC");
                if !*implicit {
                    cstdio::put(b" ---");
                }
                cstdio::put(b"\n");
            }
            EventData::DocumentEnd { implicit } => {
                cstdio::put(b"-DOC");
                if !*implicit {
                    cstdio::put(b" ...");
                }
                cstdio::put(b"\n");
            }
            EventData::MappingStart {
                anchor, tag, style, ..
            } => {
                cstdio::put(b"+MAP");
                if (flow == 0 && *style == MappingStyle::Flow) || flow == 1 {
                    cstdio::put(b" {}");
                }
                if let Some(a) = anchor {
                    cstdio::put(b" &");
                    cstdio::put(cstr(a.as_bytes()));
                }
                if let Some(t) = tag {
                    cstdio::put(b" <");
                    cstdio::put(cstr(t));
                    cstdio::put(b">");
                }
                cstdio::put(b"\n");
            }
            EventData::MappingEnd => cstdio::put(b"-MAP\n"),
            EventData::SequenceStart {
                anchor, tag, style, ..
            } => {
                cstdio::put(b"+SEQ");
                if (flow == 0 && *style == SequenceStyle::Flow) || flow == 1 {
                    cstdio::put(b" []");
                }
                if let Some(a) = anchor {
                    cstdio::put(b" &");
                    cstdio::put(cstr(a.as_bytes()));
                }
                if let Some(t) = tag {
                    cstdio::put(b" <");
                    cstdio::put(cstr(t));
                    cstdio::put(b">");
                }
                cstdio::put(b"\n");
            }
            EventData::SequenceEnd => cstdio::put(b"-SEQ\n"),
            EventData::Scalar {
                anchor,
                tag,
                value,
                style,
                ..
            } => {
                cstdio::put(b"=VAL");
                if let Some(a) = anchor {
                    cstdio::put(b" &");
                    cstdio::put(cstr(a.as_bytes()));
                }
                if let Some(t) = tag {
                    cstdio::put(b" <");
                    cstdio::put(cstr(t));
                    cstdio::put(b">");
                }
                match style {
                    ScalarStyle::Plain => cstdio::put(b" :"),
                    ScalarStyle::SingleQuoted => cstdio::put(b" '"),
                    ScalarStyle::DoubleQuoted => cstdio::put(b" \""),
                    ScalarStyle::Literal => cstdio::put(b" |"),
                    ScalarStyle::Folded => cstdio::put(b" >"),
                    ScalarStyle::Any => cstdio::abort(),
                }
                print_escaped(value.as_bytes());
                cstdio::put(b"\n");
            }
            EventData::Alias { anchor } => {
                cstdio::put(b"=ALI *");
                cstdio::put(cstr(anchor.as_bytes()));
                cstdio::put(b"\n");
            }
        }
        if is_end {
            break;
        }
    }
    cstdio::flush();
    0
}


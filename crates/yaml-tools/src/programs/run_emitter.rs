//! tests/run-emitter.c
use super::roundtrip::{parse_options, print_output, PrintLines, BUFFER_SIZE};
use crate::cstdio;
use crate::cutil::{cstr, file_input, fopen_rb, strcmp_eq};
use crate::evt;
use crate::{c_assert, cprintf};
use yaml::*;

const FILE: &str = "run-emitter.c";
const MAX_EVENTS: usize = 1024;
const PL: PrintLines = PrintLines {
    file: FILE,
    fopen: 198,
    ferror: 201,
    fwrite: 203,
    what: "event",
};

/// `copy_event`: `None` is the C "return 0".
fn copy_event(from: &Event) -> Option<Event> {
    match &from.data {
        EventData::StreamStart { encoding } => evt::stream_start(*encoding),
        EventData::StreamEnd => evt::stream_end(),
        EventData::DocumentStart {
            version_directive,
            tag_directives,
            implicit,
        } => evt::document_start(*version_directive, tag_directives, *implicit),
        EventData::DocumentEnd { implicit } => evt::document_end(*implicit),
        EventData::Alias { anchor } => evt::alias(anchor.as_bytes()),
        EventData::Scalar {
            anchor,
            tag,
            value,
            plain_implicit,
            quoted_implicit,
            style,
        } => evt::scalar(
            anchor.as_deref().map(str::as_bytes),
            tag.as_deref(),
            value.as_bytes(),
            *plain_implicit,
            *quoted_implicit,
            *style,
        ),
        EventData::SequenceStart {
            anchor,
            tag,
            implicit,
            style,
        } => evt::sequence_start(
            anchor.as_deref().map(str::as_bytes),
            tag.as_deref(),
            *implicit,
            *style,
        ),
        EventData::SequenceEnd => evt::sequence_end(),
        EventData::MappingStart {
            anchor,
            tag,
            implicit,
            style,
        } => evt::mapping_start(
            anchor.as_deref().map(str::as_bytes),
            tag.as_deref(),
            *implicit,
            *style,
        ),
        EventData::MappingEnd => evt::mapping_end(),
        EventData::None => None,
    }
}

fn same_anchor(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => strcmp_eq(x.as_bytes(), y.as_bytes()),
        _ => false,
    }
}

fn same_tag(a: &Option<Vec<u8>>, b: &Option<Vec<u8>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => strcmp_eq(x, y),
        _ => false,
    }
}

/// `compare_events`.
fn compare_events(e1: &Event, e2: &Event) -> bool {
    if std::mem::discriminant(&e1.data) != std::mem::discriminant(&e2.data) {
        return false;
    }
    match (&e1.data, &e2.data) {
        (
            EventData::DocumentStart {
                version_directive: v1,
                tag_directives: t1,
                ..
            },
            EventData::DocumentStart {
                version_directive: v2,
                tag_directives: t2,
                ..
            },
        ) => {
            if v1 != v2 || t1.len() != t2.len() {
                return false;
            }
            for (a, b) in t1.iter().zip(t2) {
                if !strcmp_eq(a.handle.as_bytes(), b.handle.as_bytes())
                    || !strcmp_eq(&a.prefix, &b.prefix)
                {
                    return false;
                }
            }
            true
        }
        (EventData::Alias { anchor: a }, EventData::Alias { anchor: b }) => {
            strcmp_eq(a.as_bytes(), b.as_bytes())
        }
        (
            EventData::Scalar {
                anchor: a1,
                tag: t1,
                value: v1,
                plain_implicit: p1,
                quoted_implicit: q1,
                ..
            },
            EventData::Scalar {
                anchor: a2,
                tag: t2,
                value: v2,
                plain_implicit: p2,
                quoted_implicit: q2,
                ..
            },
        ) => {
            if !same_anchor(a1, a2) {
                return false;
            }
            let tag_bad = match (t1, t2) {
                (Some(x), None) => !strcmp_eq(x, b"!"),
                (None, Some(y)) => !strcmp_eq(y, b"!"),
                (Some(x), Some(y)) => !strcmp_eq(x, y),
                (None, None) => false,
            };
            if tag_bad {
                return false;
            }
            if v1.len() != v2.len() || v1.as_bytes() != v2.as_bytes() {
                return false;
            }
            p1 == p2 && q1 == q2
        }
        (
            EventData::SequenceStart {
                anchor: a1,
                tag: t1,
                implicit: i1,
                ..
            },
            EventData::SequenceStart {
                anchor: a2,
                tag: t2,
                implicit: i2,
                ..
            },
        ) => same_anchor(a1, a2) && same_tag(t1, t2) && i1 == i2,
        (
            EventData::MappingStart {
                anchor: a1,
                tag: t1,
                implicit: i1,
                ..
            },
            EventData::MappingStart {
                anchor: a2,
                tag: t2,
                implicit: i2,
                ..
            },
        ) => same_anchor(a1, a2) && same_tag(t1, t2) && i1 == i2,
        _ => true,
    }
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    let (canonical, unicode, argv) = match parse_options(argv) {
        Ok(v) => v,
        Err(code) => return code,
    };

    for number in 1..argv.len() {
        let name = &argv[number];
        let mut events: Vec<Event> = Vec::new();
        let mut done = false;
        let mut count: i64 = 0;
        let mut error = false;

        cprintf!("[{}] Parsing, emitting, and parsing again '", number);
        cstdio::put(cstr(name));
        cstdio::put(b"': ");
        cstdio::flush();

        let file = fopen_rb(name);
        c_assert!(file.is_some(), FILE, 269, "main", "file");

        let mut parser = Parser::new();
        parser.set_input(file_input(file.unwrap()));
        let mut emitter = Emitter::new();
        if canonical {
            emitter.set_canonical(true);
        }
        if unicode {
            emitter.set_unicode(true);
        }
        emitter.set_output_string(BUFFER_SIZE);

        while !done {
            let event = match parser.parse() {
                Ok(e) => e,
                Err(_) => {
                    error = true;
                    break;
                }
            };
            done = matches!(event.data, EventData::StreamEnd);
            c_assert!(
                events.len() < MAX_EVENTS,
                FILE,
                290,
                "main",
                "event_number < MAX_EVENTS"
            );
            let copy = copy_event(&event);
            c_assert!(
                copy.is_some(),
                FILE,
                291,
                "main",
                "copy_event(&(events[event_number++]), &event)"
            );
            events.push(copy.unwrap());
            if emitter.emit(event).is_err() {
                let out = emitter.output_string().to_vec();
                print_output(&PL, name, &out, out.len(), count);
                cstdio::assert_fail(
                    FILE,
                    292,
                    "main",
                    "yaml_emitter_emit(&emitter, &event) || print_output(argv[number], buffer, written, count)",
                );
            }
            count += 1;
        }
        drop(parser);
        let written: Vec<u8> = emitter.output_string().to_vec();
        drop(emitter);

        if !error {
            count = 0;
            done = false;
            let mut parser = Parser::new();
            parser.set_input_string(&written);
            while !done {
                let event = match parser.parse() {
                    Ok(e) => e,
                    Err(_) => {
                        print_output(&PL, name, &written, written.len(), count);
                        cstdio::assert_fail(
                            FILE,
                            309,
                            "main",
                            "yaml_parser_parse(&parser, &event) || print_output(argv[number], buffer, written, count)",
                        );
                    }
                };
                done = matches!(event.data, EventData::StreamEnd);
                let same = events
                    .get(count as usize)
                    .map(|e| compare_events(e, &event))
                    .unwrap_or(false);
                if !same {
                    print_output(&PL, name, &written, written.len(), count);
                    cstdio::assert_fail(
                        FILE,
                        311,
                        "main",
                        "compare_events(events+count, &event) || print_output(argv[number], buffer, written, count)",
                    );
                }
                count += 1;
            }
        }

        cprintf!("PASSED (length: {})\n", written.len());
        print_output(&PL, name, &written, written.len(), -1);
    }
    0
}

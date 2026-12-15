//! Oracle-vs-oracle determinism and known-answer checks of the oracle wrapper itself (no port involved).

use yaml::*;
use yaml_difftest::compare::{setup_parser, Chunking};
use yaml_difftest::corpus::*;
use yaml_difftest::harness::*;
use yaml_difftest::kat::*;
use yaml_oracle::*;

fn full_corpus() -> Vec<Input> {
    corpus_with_reencodings()
}

#[test]
fn oracle_is_deterministic() {
    let corpus = full_corpus();
    let stage = Stage::new("oracle-determinism");
    stage.run_all(
        &corpus,
        |i| i.name.clone(),
        |i| {
            let run = || {
                let mut toks = Vec::new();
                let mut p = OracleParser::new();
                setup_parser(&mut p, &i.data, None, Chunking::Whole);
                for _ in 0..(i.data.len() * 4 + 100) {
                    let r = p.scan();
                    let done = !matches!(&r, Ok(t) if t.data != TokenData::None);
                    toks.push(r);
                    if done {
                        break;
                    }
                }
                let mut evs = Vec::new();
                let mut p = OracleParser::new();
                setup_parser(&mut p, &i.data, None, Chunking::Whole);
                for _ in 0..(i.data.len() * 4 + 100) {
                    let r = p.parse();
                    let done = !matches!(&r, Ok(t) if t.data != EventData::None);
                    evs.push(r);
                    if done {
                        break;
                    }
                }
                let mut docs = Vec::new();
                let mut p = OracleParser::new();
                setup_parser(&mut p, &i.data, None, Chunking::Whole);
                for _ in 0..(i.data.len() + 10) {
                    let r = p.load();
                    let done = !matches!(&r, Ok(Some(_)));
                    docs.push(r);
                    if done {
                        break;
                    }
                }
                (toks, evs, docs, p.error())
            };
            if run() == run() {
                Ok(Outcome::Compared)
            } else {
                Err("two oracle runs differ".to_string())
            }
        },
    );
    stage.finish();
}

#[test]
fn parser_tool_matches_wrapper() {
    // The C repository's own run-parser-test-suite.c, compiled against the renamed objects, is ground truth for the
    // wrapper's event conversion (strings, flags, styles, anchors, tags) and error/EOF behaviour.
    let tool = &c_tools().0;
    let corpus: Vec<Input> = full_corpus()
        .into_iter()
        .filter(|i| i.data.len() < 200_000 && i.encoding.is_none())
        .collect();
    let stage = Stage::new("oracle-vs-c-parser-tool");
    stage.run_all(
        &corpus,
        |i| i.name.clone(),
        |i| {
            let (tool_out, tool_ok) = run_tool(tool, &i.data);
            let (wrap_out, wrap_ok) = parser_tool_output_via_wrapper(&i.data);
            if tool_ok != wrap_ok {
                return Err(format!("tool success={tool_ok}, wrapper success={wrap_ok}"));
            }
            if tool_out != wrap_out {
                let n = tool_out
                    .iter()
                    .zip(&wrap_out)
                    .take_while(|(a, b)| a == b)
                    .count();
                return Err(format!(
                    "stdout differs at byte {n}: tool {:?} wrapper {:?}",
                    String::from_utf8_lossy(
                        &tool_out[n.saturating_sub(30)..(n + 60).min(tool_out.len())]
                    ),
                    String::from_utf8_lossy(
                        &wrap_out[n.saturating_sub(30)..(n + 60).min(wrap_out.len())]
                    )
                ));
            }
            Ok(Outcome::Compared)
        },
    );
    stage.finish();
}

/// The suite's test.event marks flow collections (`+MAP {}`, `+SEQ []`), which the C program's output format does not
/// carry.
fn normalise_suite_events(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let l = line
            .strip_suffix(" {}")
            .or_else(|| line.strip_suffix(" []"))
            .unwrap_or(line);
        out.push_str(l);
        out.push('\n');
    }
    out
}

#[test]
fn suite_test_event_files() {
    // The suite's test.event files describe YAML 1.2; libyaml (a YAML 1.1 parser) legitimately differs on some
    // cases. This checks the wrapper against the data: at least three quarters of the valid cases must match exactly (the exact check against the C tool is parser_tool_matches_wrapper), and
    // the number is printed so a wrapper regression (e.g. a swapped style or flag) shows up as a drop.
    let cases = suite_cases();
    let (mut valid, mut matched, mut err_cases, mut err_detected) = (0, 0, 0, 0);
    let mut mismatching = Vec::new();
    for c in &cases {
        let (out, ok) = parser_tool_output_via_wrapper(&c.input);
        if c.expect_error {
            err_cases += 1;
            if !ok {
                err_detected += 1;
            }
            continue;
        }
        let Some(expected) = &c.test_event else {
            continue;
        };
        valid += 1;
        if ok && out == normalise_suite_events(expected).as_bytes() {
            matched += 1;
        } else {
            mismatching.push(c.id.clone());
        }
    }
    println!("suite test.event: {matched}/{valid} valid cases match exactly; errors detected {err_detected}/{err_cases}");
    println!(
        "  (libyaml deviates from YAML 1.2 on: {})",
        mismatching.join(" ")
    );
    assert!(valid > 300, "suite not found?");
    assert!(
        matched * 100 >= valid * 75,
        "only {matched}/{valid} suite cases match their test.event"
    );
}

#[test]
fn emitter_tool_matches_wrapper() {
    // run-emitter-test-suite.c (C) vs the wrapper emitter, fed the events built the way that program builds them
    // from the C parser's own output text.
    let tool = &c_tools().1;
    let (parser_tool, _) = (&c_tools().0, ());
    // Only inputs the C parser tool accepts can be turned into an event text for the emitter tool; the rest (error
    // cases, and the few inputs whose events the C constructors refuse) are not part of this comparison.
    let corpus: Vec<Input> = suite_inputs()
        .into_iter()
        .chain(c_repo_inputs())
        .filter(|i| i.data.len() < 50_000)
        .filter(|i| {
            let (text, ok) = run_tool(parser_tool, &i.data);
            ok && events_from_text(&text)
                .is_some_and(|ev| yaml_difftest::eventgen::events_constructible(&ev))
        })
        .collect();
    let stage = Stage::new("oracle-emitter-vs-c-emitter-tool");
    stage.run_all(
        &corpus,
        |i| i.name.clone(),
        |i| {
            let (text, ok) = run_tool(parser_tool, &i.data);
            if !ok {
                return Ok(Outcome::NotComparable);
            }
            let Some(events) = events_from_text(&text) else {
                return Ok(Outcome::NotComparable);
            };
            let (tool_out, tool_ok) = run_tool(tool, &text);
            let mut e = OracleEmitter::new();
            e.set_output_string(1 << 24);
            let mut all_ok = true;
            for ev in events {
                if e.emit(ev).is_err() {
                    all_ok = false;
                    break;
                }
            }
            if e.last_construct_failed() {
                return Ok(Outcome::NotComparable);
            }
            if all_ok != tool_ok {
                return Err(format!("tool success={tool_ok}, wrapper success={all_ok}"));
            }
            if all_ok && e.output_string() != tool_out.as_slice() {
                return Err(format!(
                    "emitted bytes differ: tool {:?} wrapper {:?}",
                    String::from_utf8_lossy(&tool_out[..tool_out.len().min(200)]),
                    String::from_utf8_lossy(&e.output_string()[..e.output_string().len().min(200)])
                ));
            }
            Ok(Outcome::Compared)
        },
    );
    stage.finish();
}

fn emit_all(events: Vec<Event>, canonical: bool) -> Vec<u8> {
    let mut e = OracleEmitter::new();
    e.set_output_string(100_000);
    e.set_canonical(canonical);
    for ev in events {
        e.emit(ev).unwrap();
    }
    e.output_string().to_vec()
}

fn events_of(input: &[u8]) -> Vec<Event> {
    yaml_difftest::eventgen::events_from_input(input).unwrap()
}

#[test]
fn known_answers() {
    assert_eq!(version_string(), "0.2.5");
    assert_eq!(version(), (0, 2, 5));
    assert_eq!(emit_all(events_of(b"- a\n- b\n"), false), b"- a\n- b\n");
    assert_eq!(emit_all(events_of(b"a: [1, 2]\n"), false), b"a: [1, 2]\n");
    assert_eq!(
        emit_all(events_of(b"a: &x b\nc: *x\n"), true),
        b"---\n{\n  ? ! \"a\"\n  : &x ! \"b\",\n  ? ! \"c\"\n  : *x,\n}\n"
    );
    // Marks and values from the parser.
    let evs = events_of(b"k: v\n");
    assert_eq!(
        evs[0].data,
        EventData::StreamStart {
            encoding: Encoding::Utf8
        }
    );
    assert_eq!(
        evs[3].start_mark,
        Mark {
            index: 0,
            line: 0,
            column: 0
        }
    );
    match &evs[3].data {
        EventData::Scalar {
            value,
            style,
            plain_implicit,
            quoted_implicit,
            anchor,
            tag,
        } => {
            assert_eq!(value, "k");
            assert_eq!(*style, ScalarStyle::Plain);
            assert!(*plain_implicit && !*quoted_implicit);
            assert!(anchor.is_none() && tag.is_none());
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        evs[3].end_mark,
        Mark {
            index: 1,
            line: 0,
            column: 1
        }
    );
    // Tags with %-escapes decode to bytes (and stop at a NUL, like the C string).
    let evs = events_of(b"!<%e2%82%ac> x\n");
    match &evs[2].data {
        EventData::Scalar { tag, .. } => assert_eq!(tag.as_deref(), Some("\u{20ac}".as_bytes())),
        other => panic!("{other:?}"),
    }
    let evs = events_of(b"!<a%00b> x\n");
    match &evs[2].data {
        EventData::Scalar { tag, .. } => assert_eq!(tag.as_deref(), Some(&b"a"[..])),
        other => panic!("{other:?}"),
    }
}

#[test]
fn errors_and_handlers() {
    // Scanner error with context.
    let mut p = OracleParser::new();
    p.set_input_string(b"a: 'unterminated");
    let err = loop {
        match p.scan() {
            Err(e) => break e,
            Ok(t) if t.data == TokenData::None => panic!("no error"),
            Ok(_) => {}
        }
    };
    assert_eq!(err.kind, ErrorType::Scanner);
    assert_eq!(err.context, Some("while scanning a quoted scalar"));
    assert_eq!(err.problem, Some("found unexpected end of stream"));
    assert_eq!(p.error(), err);
    // Reader error values.
    let mut p = OracleParser::new();
    p.set_input_string(b"a\xffb");
    let e = p.reader_update_buffer(3).unwrap_err();
    assert_eq!(e.kind, ErrorType::Reader);
    assert_eq!(e.problem, Some("invalid leading UTF-8 octet"));
    assert_eq!(e.problem_offset, 1);
    assert_eq!(e.problem_value, 0xff);
    // A failing reader is "input error".
    struct Failing;
    impl std::io::Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("boom"))
        }
    }
    let mut p = OracleParser::new();
    p.set_input(Failing);
    let e = p.scan().unwrap_err();
    assert_eq!(
        (e.kind, e.problem),
        (ErrorType::Reader, Some("input error"))
    );
    // A reader giving the input one byte at a time.
    let mut p = OracleParser::new();
    setup_parser(&mut p, b"- a\n- b\n", None, Chunking::Chunk(1));
    let mut n = 0;
    while p.parse().unwrap().data != EventData::None {
        n += 1;
    }
    assert_eq!(n, 8);
    // Loader: documents, None at the end.
    let mut p = OracleParser::new();
    p.set_input_string(b"--- a\n--- [b]\n");
    let d1 = p.load().unwrap().unwrap();
    assert_eq!(d1.nodes.len(), 1);
    assert!(!d1.start_implicit);
    let d2 = p.load().unwrap().unwrap();
    assert_eq!(d2.nodes.len(), 2);
    assert_eq!(
        d2.nodes[0].data,
        NodeData::Sequence {
            items: vec![2],
            style: SequenceStyle::Flow
        }
    );
    assert_eq!(p.load().unwrap(), None);
    // Output limits and writers.
    let mut e = OracleEmitter::new();
    e.set_output_string(3);
    for ev in events_of(b"- abcdef\n") {
        let _ = e.emit(ev);
    }
    let _ = e.flush();
    assert_eq!(e.error().kind, ErrorType::Writer);
    assert_eq!(e.error().problem, Some("write error"));
    assert_eq!(e.output_string(), b"- a");
    struct FailW;
    impl std::io::Write for FailW {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("boom"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut e = OracleEmitter::new();
    e.set_output(FailW);
    // The write fails at the flush in DOCUMENT-END (the C leaves an empty buffer behind, so STREAM-END succeeds).
    let results: Vec<_> = events_of(b"a\n")
        .into_iter()
        .map(|ev| e.emit(ev).is_err())
        .collect();
    assert_eq!(results, [false, false, false, true, false]);
    assert_eq!(e.error().problem, Some("write error"));
    // Emitter errors keep kind + problem.
    let mut e = OracleEmitter::new();
    e.set_output_string(100);
    let err = e.emit(Event::stream_end()).unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Emitter, Some("expected STREAM-START"))
    );
    // Dump of a document built through the C constructors.
    let mut doc = Document::new(None, &[], true, true);
    let seq = doc.add_sequence(None, SequenceStyle::Block);
    let a = doc.add_scalar(None, "a", ScalarStyle::Any);
    let b = doc.add_scalar(None, "b c", ScalarStyle::Any);
    assert!(doc.append_sequence_item(seq, a));
    assert!(doc.append_sequence_item(seq, b));
    let mut e = OracleEmitter::new();
    e.set_output_string(1000);
    e.open().unwrap();
    e.dump(doc).unwrap();
    e.close().unwrap();
    e.flush().unwrap();
    assert_eq!(e.output_string(), b"- a\n- b c\n");
    // C constructor refusal is reported through the sentinel.
    let mut e = OracleEmitter::new();
    e.set_output_string(100);
    e.emit(Event::stream_start(Encoding::Utf8)).unwrap();
    let bad = Event::document_start(
        None,
        &[TagDirective {
            handle: String::new(),
            prefix: b"\xff".to_vec(),
        }],
        true,
    );
    let err = e.emit(bad).unwrap_err();
    assert!(e.last_construct_failed());
    assert_eq!(err.problem, Some(CONSTRUCT_FAILED));
}

#[test]
fn utf16_inputs_roundtrip() {
    // A UTF-16 re-encoded input parses to the same events as the UTF-8 original (marks count characters).
    let base = b"- a\n- \"b\\u00e9\"\n- [c, d]\n";
    let want: Vec<EventData> = events_of(base).into_iter().map(|e| e.data).collect();
    for inp in reencodings(&[Input::new("x", base.to_vec())]) {
        let mut p = OracleParser::new();
        if let Some(enc) = inp.encoding {
            p.set_encoding(enc);
        }
        p.set_input_string(&inp.data);
        let mut got = Vec::new();
        loop {
            let e = p.parse().unwrap();
            if e.data == EventData::None {
                break;
            }
            got.push(match e.data {
                EventData::StreamStart { .. } => EventData::StreamStart {
                    encoding: Encoding::Utf8,
                },
                d => d,
            });
        }
        assert_eq!(got, want, "{}", inp.name);
    }
}

//! Self-contained tests of the public API: scan, parse and load YAML with the port, emit and dump with the port,
//! read the output back and compare.
//!
//! These need no C oracle, no downloads and no corpus, so they run in a bare `cargo test -p curiva-libyaml`. They do not show
//! equality with the C library (that is the job of `scanner_diff.rs`, `emitter_*.rs` and `yaml-difftest`); they show
//! that the documented entry points work together and that bad input is reported as an error with a position.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::rc::Rc;
use yaml::{
    Break, Document, Emitter, Encoding, Error, ErrorType, Event, EventData, MappingStyle, Mark,
    Node, NodeData, NodeItem, Parser, ScalarStyle, SequenceStyle, TagDirective, Token, TokenData,
    VersionDirective, MAP_TAG, SEQ_TAG, STR_TAG,
};

// ---- helpers ----

fn parser_for(input: &[u8]) -> Parser {
    let mut parser = Parser::new();
    parser.set_input_string(input);
    parser
}

/// All tokens up to and including STREAM-END.
fn scan_all(input: &[u8]) -> Result<Vec<Token>, Error> {
    let mut parser = parser_for(input);
    let mut tokens = Vec::new();
    loop {
        let token = parser.scan()?;
        if token.data == TokenData::None {
            return Ok(tokens);
        }
        tokens.push(token);
    }
}

fn drain_events(parser: &mut Parser) -> Result<Vec<Event>, Error> {
    let mut events = Vec::new();
    loop {
        let event = parser.parse()?;
        if event.data == EventData::None {
            return Ok(events);
        }
        events.push(event);
    }
}

/// All events up to and including STREAM-END.
fn parse_all(input: &[u8]) -> Result<Vec<Event>, Error> {
    drain_events(&mut parser_for(input))
}

fn load_all(input: &[u8]) -> Result<Vec<Document>, Error> {
    let mut parser = parser_for(input);
    let mut documents = Vec::new();
    while let Some(document) = parser.load()? {
        documents.push(document);
    }
    Ok(documents)
}

fn emit_with(events: &[Event], configure: impl FnOnce(&mut Emitter)) -> Result<Vec<u8>, Error> {
    let mut emitter = Emitter::new();
    emitter.set_output_string(usize::MAX);
    configure(&mut emitter);
    for event in events {
        emitter.emit(event.clone())?;
    }
    Ok(emitter.output_string().to_vec())
}

fn emit(events: &[Event]) -> Vec<u8> {
    emit_with(events, |_| {}).expect("emit")
}

fn dump_with(
    documents: &[Document],
    configure: impl FnOnce(&mut Emitter),
) -> Result<Vec<u8>, Error> {
    let mut emitter = Emitter::new();
    emitter.set_output_string(usize::MAX);
    configure(&mut emitter);
    emitter.open()?;
    for document in documents {
        emitter.dump(document.clone())?;
    }
    emitter.close()?;
    Ok(emitter.output_string().to_vec())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
}

fn tag_text(tag: &Option<Vec<u8>>) -> String {
    match tag {
        Some(tag) => format!(" <{}>", String::from_utf8_lossy(tag)),
        None => String::new(),
    }
}

fn anchor_text(anchor: &Option<String>) -> String {
    match anchor {
        Some(anchor) => format!(" &{anchor}"),
        None => String::new(),
    }
}

/// What a round trip has to keep: structure, anchors, aliases, explicit tags, values, directives. Styles, implicit
/// flags, marks and the encoding are left out, because the emitter is free to change them.
fn shape(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .map(|event| match &event.data {
            EventData::None => "NONE".to_string(),
            EventData::StreamStart { .. } => "+STR".to_string(),
            EventData::StreamEnd => "-STR".to_string(),
            EventData::DocumentStart {
                version_directive,
                tag_directives,
                ..
            } => {
                let mut s = "+DOC".to_string();
                if let Some(v) = version_directive {
                    s += &format!(" %YAML {}.{}", v.major, v.minor);
                }
                for d in tag_directives {
                    s += &format!(" %TAG {} {}", d.handle, String::from_utf8_lossy(&d.prefix));
                }
                s
            }
            EventData::DocumentEnd { .. } => "-DOC".to_string(),
            EventData::Alias { anchor } => format!("=ALI *{anchor}"),
            EventData::Scalar {
                anchor, tag, value, ..
            } => {
                format!("=VAL{}{} {value:?}", anchor_text(anchor), tag_text(tag))
            }
            EventData::SequenceStart { anchor, tag, .. } => {
                format!("+SEQ{}{}", anchor_text(anchor), tag_text(tag))
            }
            EventData::SequenceEnd => "-SEQ".to_string(),
            EventData::MappingStart { anchor, tag, .. } => {
                format!("+MAP{}{}", anchor_text(anchor), tag_text(tag))
            }
            EventData::MappingEnd => "-MAP".to_string(),
        })
        .collect()
}

/// [`shape`] without the non-specific tag `!`. When the emitter has to quote a scalar that was plain (a line break
/// or, without `set_unicode`, a non-ASCII character in it), it writes `! "..."` so that the scalar is still resolved
/// like a plain one; the parser reports that `!` as the tag, and the loader treats it as no tag.
fn loose(events: &[Event]) -> Vec<String> {
    shape(events)
        .into_iter()
        .map(|line| line.replace(" <!>", ""))
        .collect()
}

/// The scalar values of an event stream, in order.
fn scalars(events: &[Event]) -> Vec<(String, ScalarStyle)> {
    events
        .iter()
        .filter_map(|event| match &event.data {
            EventData::Scalar { value, style, .. } => Some((value.clone(), *style)),
            _ => None,
        })
        .collect()
}

/// A document as nested text, with aliases followed (shared nodes are printed again at each use).
fn tree(document: &Document) -> String {
    fn walk(document: &Document, index: NodeItem, stack: &mut Vec<NodeItem>, out: &mut String) {
        if stack.contains(&index) {
            out.push_str("<cycle>");
            return;
        }
        let node = document
            .get_node(index)
            .expect("node index inside the document");
        let tag = String::from_utf8_lossy(&node.tag).into_owned();
        stack.push(index);
        match &node.data {
            NodeData::Scalar { value, .. } => out.push_str(&format!("<{tag}>{value:?}")),
            NodeData::Sequence { items, .. } => {
                out.push_str(&format!("<{tag}>["));
                for &item in items {
                    walk(document, item, stack, out);
                    out.push(',');
                }
                out.push(']');
            }
            NodeData::Mapping { pairs, .. } => {
                out.push_str(&format!("<{tag}>{{"));
                for pair in pairs {
                    walk(document, pair.key, stack, out);
                    out.push(':');
                    walk(document, pair.value, stack, out);
                    out.push(',');
                }
                out.push('}');
            }
        }
        stack.pop();
    }
    let mut out = String::new();
    if document.get_root_node().is_some() {
        walk(document, 1, &mut Vec::new(), &mut out);
    }
    out
}

/// Sequence and mapping starts and ends must nest properly, inside documents, inside one stream.
fn assert_balanced(events: &[Event]) {
    let mut stack = Vec::new();
    for event in events {
        match &event.data {
            EventData::StreamStart { .. } => stack.push("STR"),
            EventData::DocumentStart { .. } => stack.push("DOC"),
            EventData::SequenceStart { .. } => stack.push("SEQ"),
            EventData::MappingStart { .. } => stack.push("MAP"),
            EventData::StreamEnd => assert_eq!(stack.pop(), Some("STR")),
            EventData::DocumentEnd { .. } => assert_eq!(stack.pop(), Some("DOC")),
            EventData::SequenceEnd => assert_eq!(stack.pop(), Some("SEQ")),
            EventData::MappingEnd => assert_eq!(stack.pop(), Some("MAP")),
            _ => {}
        }
    }
    assert!(stack.is_empty(), "unclosed: {stack:?}");
}

fn utf16(text: &str, big_endian: bool, bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let units = bom
        .then_some(0xFEFFu16)
        .into_iter()
        .chain(text.encode_utf16());
    for unit in units {
        out.extend_from_slice(&if big_endian {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        });
    }
    out
}

fn mark(index: usize, line: usize, column: usize) -> Mark {
    Mark {
        index,
        line,
        column,
    }
}

/// Documents that exercise every node kind, style, property and directive.
const SAMPLES: &[&str] = &[
    "a: 1\nb:\n  - x\n  - y\nc: {d: e, f: [g, h]}\n",
    "- plain\n- 'single ''quoted'''\n- \"double \\\"quoted\\\"\\n\\ttab \\u263A\"\n- |\n  literal\n  text\n- >\n  folded\n  text\n\n  paragraph\n- |-\n  strip\n- |+\n  keep\n\n- ''\n",
    "base: &base {x: 1, y: 2}\nuse: *base\nlist: &l [*base, &s str]\nagain: [*l, *s]\n",
    "%YAML 1.1\n%TAG !e! tag:example.com,2000:app/\n---\n!e!thing {a: !!int 1, b: !local x, c: !<tag:other.org,2000:v> y}\n",
    "--- a\n...\n--- !!map {}\n---\n- []\n- {}\n- ~\n...\n",
    "? [complex, key]\n: value\n? |\n  block key\n: - item\n",
    "empty:\nnested:\n  deeper:\n    deepest: [1, [2, [3, [4]]]]\n",
    "names: [Zo\u{eb}, \u{65e5}\u{672c}\u{8a9e}, \"\u{1F600}\"]\n",
    "- - - a\n    - b\n  - c\n- d\n",
    "# only a comment\n",
    "",
];

// ---- scanner ----

#[test]
fn scanner_gives_tokens_with_marks() {
    let tokens = scan_all(b"key: [a, b]\n").unwrap();
    let scalar = |value: &str| TokenData::Scalar {
        value: value.to_string(),
        style: ScalarStyle::Plain,
    };
    let kinds: Vec<TokenData> = tokens.iter().map(|t| t.data.clone()).collect();
    assert_eq!(
        kinds,
        [
            TokenData::StreamStart {
                encoding: Encoding::Utf8
            },
            TokenData::BlockMappingStart,
            TokenData::Key,
            scalar("key"),
            TokenData::Value,
            TokenData::FlowSequenceStart,
            scalar("a"),
            TokenData::FlowEntry,
            scalar("b"),
            TokenData::FlowSequenceEnd,
            TokenData::BlockEnd,
            TokenData::StreamEnd,
        ]
    );
    // "key" covers characters 0..3 of line 0, "b" is at column 9.
    assert_eq!(
        (tokens[3].start_mark, tokens[3].end_mark),
        (mark(0, 0, 0), mark(3, 0, 3))
    );
    assert_eq!(
        (tokens[8].start_mark, tokens[8].end_mark),
        (mark(9, 0, 9), mark(10, 0, 10))
    );
    // The stream ends on line 1.
    assert_eq!(tokens[11].start_mark, mark(12, 1, 0));
}

#[test]
fn scanner_keeps_returning_no_token_after_the_end() {
    let mut parser = parser_for(b"a");
    while parser.scan().unwrap().data != TokenData::None {}
    for _ in 0..3 {
        assert_eq!(parser.scan().unwrap(), Token::default());
    }
    assert_eq!(parser.error().kind, ErrorType::NoError);
}

#[test]
fn scanner_reports_scalar_styles_and_property_tokens() {
    let input = "- plain\n- 'it''s'\n- \"a\\tb\"\n- |\n  lit\n- >\n  fold\n- &anc !!str v\n- *anc\n- !local w\n";
    let tokens = scan_all(input.as_bytes()).unwrap();
    let found: Vec<(String, ScalarStyle)> = tokens
        .iter()
        .filter_map(|t| match &t.data {
            TokenData::Scalar { value, style } => Some((value.clone(), *style)),
            _ => None,
        })
        .collect();
    let expected = [
        ("plain", ScalarStyle::Plain),
        ("it's", ScalarStyle::SingleQuoted),
        ("a\tb", ScalarStyle::DoubleQuoted),
        ("lit\n", ScalarStyle::Literal),
        ("fold\n", ScalarStyle::Folded),
        ("v", ScalarStyle::Plain),
        ("w", ScalarStyle::Plain),
    ];
    assert_eq!(found, expected.map(|(v, s)| (v.to_string(), s)));

    let has = |data: TokenData| tokens.iter().any(|t| t.data == data);
    assert!(has(TokenData::Anchor {
        value: "anc".into()
    }));
    assert!(has(TokenData::Alias {
        value: "anc".into()
    }));
    // The scanner leaves tags unresolved: handle and suffix.
    assert!(has(TokenData::Tag {
        handle: "!!".into(),
        suffix: b"str".to_vec()
    }));
    assert!(has(TokenData::Tag {
        handle: "!".into(),
        suffix: b"local".to_vec()
    }));
    assert_eq!(
        tokens
            .iter()
            .filter(|t| t.data == TokenData::BlockEntry)
            .count(),
        8
    );
}

#[test]
fn scanner_reports_directives_and_document_markers() {
    let tokens = scan_all(b"%YAML 1.1\n%TAG !e! tag:example.com,2000:\n--- x\n...\n").unwrap();
    let kinds: Vec<TokenData> = tokens.into_iter().map(|t| t.data).collect();
    assert_eq!(
        kinds,
        [
            TokenData::StreamStart {
                encoding: Encoding::Utf8
            },
            TokenData::VersionDirective { major: 1, minor: 1 },
            TokenData::TagDirective {
                handle: "!e!".into(),
                prefix: b"tag:example.com,2000:".to_vec()
            },
            TokenData::DocumentStart,
            TokenData::Scalar {
                value: "x".into(),
                style: ScalarStyle::Plain
            },
            TokenData::DocumentEnd,
            TokenData::StreamEnd,
        ]
    );
}

// ---- parser ----

#[test]
fn parser_gives_events_with_marks_and_implicit_flags() {
    let events = parse_all(b"- a\n- 'b'\n").unwrap();
    let data: Vec<EventData> = events.iter().map(|e| e.data.clone()).collect();
    assert_eq!(
        data,
        [
            EventData::StreamStart {
                encoding: Encoding::Utf8
            },
            EventData::DocumentStart {
                version_directive: None,
                tag_directives: vec![],
                implicit: true
            },
            EventData::SequenceStart {
                anchor: None,
                tag: None,
                implicit: true,
                style: SequenceStyle::Block
            },
            EventData::Scalar {
                anchor: None,
                tag: None,
                value: "a".into(),
                plain_implicit: true,
                quoted_implicit: false,
                style: ScalarStyle::Plain,
            },
            EventData::Scalar {
                anchor: None,
                tag: None,
                value: "b".into(),
                plain_implicit: false,
                quoted_implicit: true,
                style: ScalarStyle::SingleQuoted,
            },
            EventData::SequenceEnd,
            EventData::DocumentEnd { implicit: true },
            EventData::StreamEnd,
        ]
    );
    assert_eq!(
        (events[3].start_mark, events[3].end_mark),
        (mark(2, 0, 2), mark(3, 0, 3))
    );
    assert_eq!(
        (events[4].start_mark, events[4].end_mark),
        (mark(6, 1, 2), mark(9, 1, 5))
    );
    // After the end the parser keeps answering "no event", without an error.
    let mut parser = parser_for(b"a");
    drain_events(&mut parser).unwrap();
    assert_eq!(parser.parse().unwrap(), Event::default());
    assert_eq!(parser.error().kind, ErrorType::NoError);
}

#[test]
fn parser_decodes_every_scalar_style() {
    let input = concat!(
        "- plain  text\n",
        "- multi\n  line   plain\n",
        "- 'single ''quoted'''\n",
        "- \"esc \\x41\\u00e9\\U0001F600\\t\\n\\\\ \\\" \\/\"\n",
        "- \"folded\n  double\\\n  joined\"\n",
        "- |\n  keep\n   indent\n\n",
        "- |-\n  strip\n\n",
        "- |+\n  keep all\n\n",
        "- >\n  folded\n  text\n\n  next\n",
        "- |2\n    two more\n",
        "- ''\n",
        "-\n",
    );
    let events = parse_all(input.as_bytes()).unwrap();
    let expected = [
        ("plain  text", ScalarStyle::Plain),
        ("multi line   plain", ScalarStyle::Plain),
        ("single 'quoted'", ScalarStyle::SingleQuoted),
        ("esc A\u{e9}\u{1F600}\t\n\\ \" /", ScalarStyle::DoubleQuoted),
        ("folded doublejoined", ScalarStyle::DoubleQuoted),
        ("keep\n indent\n", ScalarStyle::Literal),
        ("strip", ScalarStyle::Literal),
        ("keep all\n\n", ScalarStyle::Literal),
        ("folded text\nnext\n", ScalarStyle::Folded),
        ("  two more\n", ScalarStyle::Literal),
        ("", ScalarStyle::SingleQuoted),
        ("", ScalarStyle::Plain),
    ];
    assert_eq!(scalars(&events), expected.map(|(v, s)| (v.to_string(), s)));
}

#[test]
fn parser_reports_collection_styles() {
    let events = parse_all(b"block:\n  - [flow, seq]\n  - {flow: map}\n").unwrap();
    let styles: Vec<String> = events
        .iter()
        .filter_map(|e| match &e.data {
            EventData::SequenceStart { style, .. } => Some(format!("seq {style:?}")),
            EventData::MappingStart { style, .. } => Some(format!("map {style:?}")),
            _ => None,
        })
        .collect();
    assert_eq!(styles, ["map Block", "seq Block", "seq Flow", "map Flow"]);
    assert_balanced(&events);
}

#[test]
fn parser_resolves_tags_and_keeps_anchors() {
    let input = concat!(
        "%TAG !e! tag:example.com,2000:app/\n",
        "---\n",
        "- &a !!str one\n",
        "- *a\n",
        "- !local two\n",
        "- !e!thing three\n",
        "- !<tag:other.org,2000:v> four\n",
        "- ! five\n",
        "- &m !!map {k: v}\n",
        "- &s !e!list [x]\n",
    );
    let events = parse_all(input.as_bytes()).unwrap();
    assert_eq!(
        shape(&events),
        [
            "+STR",
            "+DOC %TAG !e! tag:example.com,2000:app/",
            "+SEQ",
            "=VAL &a <tag:yaml.org,2002:str> \"one\"",
            "=ALI *a",
            "=VAL <!local> \"two\"",
            "=VAL <tag:example.com,2000:app/thing> \"three\"",
            "=VAL <tag:other.org,2000:v> \"four\"",
            "=VAL <!> \"five\"",
            "+MAP &m <tag:yaml.org,2002:map>",
            "=VAL \"k\"",
            "=VAL \"v\"",
            "-MAP",
            "+SEQ &s <tag:example.com,2000:app/list>",
            "=VAL \"x\"",
            "-SEQ",
            "-SEQ",
            "-DOC",
            "-STR",
        ]
    );
}

#[test]
fn parser_separates_documents() {
    let events = parse_all(b"first\n--- second\n...\n%YAML 1.1\n---\nthird\n").unwrap();
    let documents: Vec<(Option<VersionDirective>, bool)> = events
        .iter()
        .filter_map(|e| match &e.data {
            EventData::DocumentStart {
                version_directive,
                implicit,
                ..
            } => Some((*version_directive, *implicit)),
            _ => None,
        })
        .collect();
    assert_eq!(
        documents,
        [
            (None, true),
            (None, false),
            (Some(VersionDirective { major: 1, minor: 1 }), false)
        ]
    );
    let ends: Vec<bool> = events
        .iter()
        .filter_map(|e| match &e.data {
            EventData::DocumentEnd { implicit } => Some(*implicit),
            _ => None,
        })
        .collect();
    assert_eq!(ends, [true, false, true]);
    let values: Vec<String> = scalars(&events).into_iter().map(|(v, _)| v).collect();
    assert_eq!(values, ["first", "second", "third"]);
}

#[test]
fn parser_handles_empty_streams_and_comments() {
    for input in ["", "\n\n", "# comment\n", "   # indented comment"] {
        assert_eq!(
            shape(&parse_all(input.as_bytes()).unwrap()),
            ["+STR", "-STR"],
            "{input:?}"
        );
        assert!(load_all(input.as_bytes()).unwrap().is_empty(), "{input:?}");
    }
    // An explicit document with no content holds one empty plain scalar.
    assert_eq!(
        shape(&parse_all(b"---\n").unwrap()),
        ["+STR", "+DOC", "=VAL \"\"", "-DOC", "-STR"]
    );
}

// ---- input sources and encodings ----

/// Hands out the input one byte per `read` call.
struct OneByte(Vec<u8>, usize);

impl Read for OneByte {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1 == self.0.len() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.0[self.1];
        self.1 += 1;
        Ok(1)
    }
}

/// Fails after `0` good bytes.
struct FailingReader(usize);

impl Read for FailingReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0 == 0 {
            return Err(std::io::Error::other("disk on fire"));
        }
        let n = self.0.min(buf.len()).min(4);
        buf[..n].copy_from_slice(&b"- a\n"[..n]);
        self.0 -= n;
        Ok(n)
    }
}

#[test]
fn reader_input_gives_the_same_events_as_string_input() {
    for sample in SAMPLES {
        let expected = parse_all(sample.as_bytes()).unwrap();
        let mut parser = Parser::new();
        parser.set_input(OneByte(sample.as_bytes().to_vec(), 0));
        assert_eq!(drain_events(&mut parser).unwrap(), expected, "{sample:?}");

        let mut parser = Parser::new();
        parser.set_input(std::io::Cursor::new(sample.as_bytes().to_vec()));
        assert_eq!(drain_events(&mut parser).unwrap(), expected, "{sample:?}");
    }
}

#[test]
fn read_failure_is_a_reader_error() {
    let mut parser = Parser::new();
    parser.set_input(FailingReader(8));
    let err = drain_events(&mut parser).unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Reader, Some("input error"))
    );
    assert_eq!(parser.error(), &err);
}

#[test]
fn utf8_and_utf16_inputs_decode_to_the_same_events() {
    let source =
        "name: Zo\u{eb}\nkanji: \u{65e5}\u{672c}\u{8a9e}\nface: \"\u{1F600}\"\nlist: [a, b]\n";
    let expected = parse_all(source.as_bytes()).unwrap();
    assert!(shape(&expected).contains(&"=VAL \"\u{1F600}\"".to_string()));

    let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
    utf8_bom.extend_from_slice(source.as_bytes());
    let cases = [
        (utf8_bom, Encoding::Utf8),
        (utf16(source, false, true), Encoding::Utf16Le),
        (utf16(source, true, true), Encoding::Utf16Be),
    ];
    for (bytes, encoding) in cases {
        let events = parse_all(&bytes).unwrap();
        assert_eq!(
            events[0].data,
            EventData::StreamStart { encoding },
            "{encoding:?}"
        );
        assert_eq!(shape(&events), shape(&expected), "{encoding:?}");
        // Marks count characters, not bytes, so they agree across encodings once the BOM is set aside.
        let last = events.last().unwrap().start_mark;
        let expected_last = expected.last().unwrap().start_mark;
        assert_eq!(
            (last.line, last.column),
            (expected_last.line, expected_last.column),
            "{encoding:?}"
        );
        assert_eq!(
            tree(&load_all(&bytes).unwrap()[0]),
            tree(&load_all(source.as_bytes()).unwrap()[0])
        );
    }
}

#[test]
fn utf16_without_a_bom_needs_set_encoding() {
    let source = "a: [b, \u{e9}]\n";
    for (big_endian, encoding) in [(false, Encoding::Utf16Le), (true, Encoding::Utf16Be)] {
        let mut parser = Parser::new();
        parser.set_input_string(&utf16(source, big_endian, false));
        parser.set_encoding(encoding);
        let events = drain_events(&mut parser).unwrap();
        assert_eq!(
            shape(&events),
            shape(&parse_all(source.as_bytes()).unwrap())
        );
        assert_eq!(parser.encoding(), encoding);
    }
}

#[test]
fn input_larger_than_the_read_buffers() {
    // The raw input buffer is 16384 bytes; this is about 30 times that, with multi-byte characters across the seams.
    let mut source = String::new();
    for i in 0..40000 {
        source += &format!("- item \u{e9}\u{65e5} {i}\n");
    }
    assert!(source.len() > 30 * yaml::INPUT_RAW_BUFFER_SIZE);
    let events = parse_all(source.as_bytes()).unwrap();
    let values = scalars(&events);
    assert_eq!(values.len(), 40000);
    assert_eq!(values[39999].0, "item \u{e9}\u{65e5} 39999");
    assert_eq!(events[events.len() - 4].start_mark.line, 39999);

    let documents = load_all(source.as_bytes()).unwrap();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0].nodes.len(), 40001);

    // And an output larger than the 16384-byte output buffer.
    let out = emit_with(&events, |e| e.set_unicode(true)).unwrap();
    assert_eq!(text(&out), source);
}

// ---- loader ----

#[test]
fn loader_builds_a_document_tree() {
    let documents = load_all(b"name: demo\nitems:\n  - 1\n  - 'two'\n").unwrap();
    assert_eq!(documents.len(), 1);
    let doc = &documents[0];

    let root = doc.get_root_node().unwrap();
    assert_eq!(root.tag, MAP_TAG.as_bytes());
    let NodeData::Mapping { pairs, style } = &root.data else {
        panic!("root is not a mapping")
    };
    assert_eq!(*style, MappingStyle::Block);
    assert_eq!(pairs.len(), 2);

    let scalar = |index: NodeItem| match &doc.get_node(index).unwrap().data {
        NodeData::Scalar { value, style } => (value.as_str(), *style),
        other => panic!("node {index} is not a scalar: {other:?}"),
    };
    assert_eq!(scalar(pairs[0].key), ("name", ScalarStyle::Plain));
    assert_eq!(scalar(pairs[0].value), ("demo", ScalarStyle::Plain));
    assert_eq!(scalar(pairs[1].key), ("items", ScalarStyle::Plain));

    let list = doc.get_node(pairs[1].value).unwrap();
    assert_eq!(list.tag, SEQ_TAG.as_bytes());
    let NodeData::Sequence { items, style } = &list.data else {
        panic!("items is not a sequence")
    };
    assert_eq!(*style, SequenceStyle::Block);
    assert_eq!(
        items.iter().map(|&i| scalar(i)).collect::<Vec<_>>(),
        [
            ("1", ScalarStyle::Plain),
            ("two", ScalarStyle::SingleQuoted)
        ]
    );
    // Untagged scalars get the string tag: libyaml does not resolve `1` to an integer.
    assert_eq!(doc.get_node(items[0]).unwrap().tag, STR_TAG.as_bytes());

    // Node indices are 1-based; 0 and anything past the end is "no node".
    assert_eq!(doc.nodes.len(), 7);
    assert!(std::ptr::eq(doc.get_node(1).unwrap(), root));
    assert!(doc.get_node(0).is_none());
    assert!(doc.get_node(8).is_none());
    assert!(doc.get_node(-1).is_none());

    // Marks: the document spans the input, the `items` sequence starts at its first dash.
    assert_eq!(doc.start_mark, mark(0, 0, 0));
    assert_eq!(list.start_mark, mark(20, 2, 2));
    assert!(doc.start_implicit && doc.end_implicit);
}

#[test]
fn loader_turns_aliases_into_shared_nodes() {
    let doc =
        &load_all(b"base: &b {x: 1}\nfirst: *b\nsecond: *b\nscalar: &s v\nagain: *s\n").unwrap()[0];
    let NodeData::Mapping { pairs, .. } = &doc.get_root_node().unwrap().data else {
        panic!()
    };
    assert_eq!(pairs.len(), 5);
    assert_eq!(pairs[0].value, pairs[1].value);
    assert_eq!(pairs[0].value, pairs[2].value);
    assert_eq!(pairs[3].value, pairs[4].value);
    assert_ne!(pairs[0].value, pairs[3].value);
    assert!(matches!(
        doc.get_node(pairs[1].value).unwrap().data,
        NodeData::Mapping { .. }
    ));

    // An anchored collection may contain an alias to itself.
    let doc = &load_all(b"&loop [a, *loop]\n").unwrap()[0];
    let NodeData::Sequence { items, .. } = &doc.get_root_node().unwrap().data else {
        panic!()
    };
    assert_eq!(items[1], 1);
    assert_eq!(
        tree(doc),
        "<tag:yaml.org,2002:seq>[<tag:yaml.org,2002:str>\"a\",<cycle>,]"
    );
}

#[test]
fn loader_keeps_tags_and_directives() {
    let input = b"%YAML 1.1\n%TAG !e! tag:example.com,2000:\n--- !e!root\n- !!int 1\n- !local x\n- plain\n- ! 'non-specific'\n...\n";
    let doc = &load_all(input).unwrap()[0];
    assert_eq!(
        doc.version_directive,
        Some(VersionDirective { major: 1, minor: 1 })
    );
    assert_eq!(
        doc.tag_directives,
        [TagDirective {
            handle: "!e!".into(),
            prefix: b"tag:example.com,2000:".to_vec()
        }]
    );
    assert!(!doc.start_implicit && !doc.end_implicit);
    assert_eq!(
        tree(doc),
        "<tag:example.com,2000:root>[<tag:yaml.org,2002:int>\"1\",<!local>\"x\",<tag:yaml.org,2002:str>\"plain\",<tag:yaml.org,2002:str>\"non-specific\",]"
    );
}

#[test]
fn loader_returns_documents_one_by_one_then_none() {
    let mut parser = parser_for(b"one\n---\n- two\n---\nthree: 3\n");
    let mut trees = Vec::new();
    while let Some(doc) = parser.load().unwrap() {
        trees.push(tree(&doc));
    }
    assert_eq!(
        trees,
        [
            "<tag:yaml.org,2002:str>\"one\"",
            "<tag:yaml.org,2002:seq>[<tag:yaml.org,2002:str>\"two\",]",
            "<tag:yaml.org,2002:map>{<tag:yaml.org,2002:str>\"three\":<tag:yaml.org,2002:str>\"3\",}",
        ]
    );
    assert!(parser.load().unwrap().is_none());
    assert!(parser.load().unwrap().is_none());
}

#[test]
fn loader_reports_alias_and_anchor_errors() {
    let err = load_all(b"a: 1\nb: *missing\n").unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Composer, Some("found undefined alias"))
    );
    assert_eq!(err.problem_mark, mark(8, 1, 3));

    let err = load_all(b"- &x 1\n- &x 2\n").unwrap_err();
    assert_eq!(err.kind, ErrorType::Composer);
    assert_eq!(
        err.context,
        Some("found duplicate anchor; first occurrence")
    );
    assert_eq!(err.problem, Some("second occurrence"));
    assert_eq!((err.context_mark.line, err.problem_mark.line), (0, 1));

    // The event parser alone does not check aliases.
    assert!(parse_all(b"a: 1\nb: *missing\n").is_ok());
}

// ---- emitter ----

fn plain(value: &str) -> Event {
    Event::scalar(None, None, value, true, true, ScalarStyle::Any)
}

fn document(body: Vec<Event>) -> Vec<Event> {
    let mut events = vec![
        Event::stream_start(Encoding::Utf8),
        Event::document_start(None, &[], true),
    ];
    events.extend(body);
    events.push(Event::document_end(true));
    events.push(Event::stream_end());
    events
}

#[test]
fn emitter_writes_hand_built_events() {
    let events = document(vec![
        Event::mapping_start(None, None, true, MappingStyle::Block),
        plain("name"),
        plain("libyaml"),
        plain("flow"),
        Event::sequence_start(None, None, true, SequenceStyle::Flow),
        plain("1"),
        plain("2"),
        Event::sequence_end(),
        plain("block"),
        Event::sequence_start(None, None, true, SequenceStyle::Block),
        plain("x"),
        Event::mapping_start(None, None, true, MappingStyle::Flow),
        plain("k"),
        plain("v"),
        Event::mapping_end(),
        Event::sequence_end(),
        plain("empty"),
        plain(""),
        plain(""),
        plain("empty key"),
        Event::mapping_end(),
    ]);
    let out = emit(&events);
    assert_eq!(
        text(&out),
        "name: libyaml\nflow: [1, 2]\nblock:\n- x\n- {k: v}\nempty:\n'': empty key\n"
    );
    assert_eq!(shape(&parse_all(&out).unwrap()), shape(&events));
}

#[test]
fn emitter_writes_anchors_aliases_tags_and_directives() {
    let directives = [TagDirective {
        handle: "!e!".into(),
        prefix: b"tag:example.com,2000:".to_vec(),
    }];
    let events = vec![
        Event::stream_start(Encoding::Utf8),
        Event::document_start(
            Some(VersionDirective { major: 1, minor: 1 }),
            &directives,
            false,
        ),
        Event::sequence_start(
            Some("top"),
            Some("tag:example.com,2000:list"),
            false,
            SequenceStyle::Block,
        ),
        Event::scalar(
            Some("a"),
            Some("tag:yaml.org,2002:int"),
            "1",
            false,
            false,
            ScalarStyle::Plain,
        ),
        Event::alias("a"),
        Event::scalar(None, Some("!local"), "x", false, false, ScalarStyle::Plain),
        Event::scalar(
            None,
            Some("tag:unknown.org,2000:t"),
            "y",
            false,
            false,
            ScalarStyle::Plain,
        ),
        Event::mapping_start(
            Some("m"),
            Some("tag:yaml.org,2002:map"),
            false,
            MappingStyle::Flow,
        ),
        Event::mapping_end(),
        Event::sequence_end(),
        Event::document_end(false),
        Event::stream_end(),
    ];
    let out = emit(&events);
    assert_eq!(
        text(&out),
        "%YAML 1.1\n%TAG !e! tag:example.com,2000:\n--- &top !e!list\n- &a !!int 1\n- *a\n- !local x\n- !<tag:unknown.org,2000:t> y\n- &m !!map {}\n...\n"
    );
    assert_eq!(shape(&parse_all(&out).unwrap()), shape(&events));
}

#[test]
fn emitter_honours_requested_scalar_styles() {
    let value = "first line\nsecond line\n";
    let cases = [
        (ScalarStyle::SingleQuoted, "'"),
        (ScalarStyle::DoubleQuoted, "\""),
        (ScalarStyle::Literal, "|"),
        (ScalarStyle::Folded, ">"),
    ];
    for (style, indicator) in cases {
        let events = document(vec![Event::scalar(None, None, value, true, true, style)]);
        let out = emit(&events);
        assert!(
            text(&out).starts_with(indicator),
            "{style:?}: {:?}",
            text(&out)
        );
        assert_eq!(
            scalars(&parse_all(&out).unwrap()),
            [(value.to_string(), style)],
            "{style:?}"
        );
    }
    // A plain scalar cannot hold a line break at the end, so the emitter picks another style and keeps the value.
    let events = document(vec![Event::scalar(
        None,
        None,
        value,
        true,
        true,
        ScalarStyle::Plain,
    )]);
    let reparsed = scalars(&parse_all(&emit(&events)).unwrap());
    assert_eq!(reparsed.len(), 1);
    assert_eq!(reparsed[0].0, value);
    assert_ne!(reparsed[0].1, ScalarStyle::Plain);
}

#[test]
fn emitter_quotes_values_that_would_not_read_back_as_plain_scalars() {
    let values = [
        "",
        " leading space",
        "trailing space ",
        "# not a comment",
        "a # b",
        "key: value",
        "- dash",
        "[flow",
        "{flow",
        "a, b",
        "*alias",
        "&anchor",
        "!tag",
        "| literal",
        "> folded",
        "'single'",
        "\"double\"",
        "%directive",
        "@at",
        "`tick",
        "---",
        "...",
        "tab\there",
        "line\nbreak",
        "\nleading break",
        "trailing break\n",
        "trailing breaks\n\n\n",
        "  indented\n text\n",
        "bell\u{7}",
        "nul\u{0}byte",
        "nbsp\u{a0}",
        "next line\u{85}",
        "line sep\u{2028}",
        "bom\u{feff}",
        "caf\u{e9} \u{65e5}\u{672c} \u{1F600}",
        "back\\slash",
        "?",
        ":",
        "-",
        "~",
    ];
    for style in [
        ScalarStyle::Any,
        ScalarStyle::Plain,
        ScalarStyle::SingleQuoted,
        ScalarStyle::DoubleQuoted,
        ScalarStyle::Literal,
        ScalarStyle::Folded,
    ] {
        for unicode in [false, true] {
            // As a sequence item, as a mapping key and value, and inside a flow sequence.
            let mut body = vec![Event::sequence_start(
                None,
                None,
                true,
                SequenceStyle::Block,
            )];
            for value in values {
                body.push(Event::scalar(None, None, value, true, true, style));
            }
            body.push(Event::mapping_start(None, None, true, MappingStyle::Block));
            for value in values {
                body.push(Event::scalar(None, None, value, true, true, style));
                body.push(Event::scalar(None, None, value, true, true, style));
            }
            body.push(Event::mapping_end());
            body.push(Event::sequence_start(None, None, true, SequenceStyle::Flow));
            for value in values {
                body.push(Event::scalar(None, None, value, true, true, style));
            }
            body.push(Event::sequence_end());
            body.push(Event::sequence_end());
            let events = document(body);
            let out = emit_with(&events, |e| e.set_unicode(unicode)).unwrap();
            let reparsed =
                parse_all(&out).unwrap_or_else(|e| panic!("{style:?}: {e}\n{}", text(&out)));
            let got: Vec<String> = scalars(&reparsed).into_iter().map(|(v, _)| v).collect();
            let want: Vec<String> = scalars(&events).into_iter().map(|(v, _)| v).collect();
            assert_eq!(got, want, "{style:?} unicode={unicode}");
            assert_eq!(
                shape(&reparsed),
                shape(&events),
                "{style:?} unicode={unicode}"
            );
            if !unicode {
                assert!(
                    out.is_ascii(),
                    "without set_unicode the output is escaped to ASCII"
                );
            }
        }
    }
}

#[test]
fn emitter_options_change_the_text_but_not_the_content() {
    let source = "name: caf\u{e9}\nlist:\n  - one\n  - two words that go on for a while and then some more words after that\nnested:\n  a: [1, 2]\n  b:\n    c: d\n";
    let events = parse_all(source.as_bytes()).unwrap();
    let reparsed_shape = |out: &[u8]| loose(&parse_all(out).unwrap());

    // Line breaks.
    let crlf = emit_with(&events, |e| e.set_break(Break::CrLn)).unwrap();
    assert!(text(&crlf).contains("\r\n"));
    assert_eq!(
        text(&crlf)
            .replace("\r\n", "")
            .matches(['\r', '\n'])
            .count(),
        0
    );
    let cr = emit_with(&events, |e| e.set_break(Break::Cr)).unwrap();
    assert!(cr.contains(&b'\r') && !cr.contains(&b'\n'));
    let lf = emit_with(&events, |e| e.set_break(Break::Ln)).unwrap();
    assert!(lf.contains(&b'\n') && !lf.contains(&b'\r'));

    // Unicode: escaped by default, written as is on request.
    assert!(
        text(&lf).contains("name: ! \"caf\\xE9\"\n"),
        "{}",
        text(&lf)
    );
    let unicode = emit_with(&events, |e| e.set_unicode(true)).unwrap();
    assert!(text(&unicode).contains("name: caf\u{e9}\n"));

    // Indentation.
    let indent4 = emit_with(&events, |e| e.set_indent(4)).unwrap();
    assert!(
        text(&indent4).ends_with("nested:\n    a: [1, 2]\n    b:\n        c: d\n"),
        "{}",
        text(&indent4)
    );
    assert!(
        text(&lf).ends_with("nested:\n  a: [1, 2]\n  b:\n    c: d\n"),
        "{}",
        text(&lf)
    );

    // Width: long plain scalars are folded at spaces.
    let narrow = emit_with(&events, |e| e.set_width(20)).unwrap();
    assert!(text(&narrow).lines().count() > text(&lf).lines().count());
    let unlimited = emit_with(&events, |e| e.set_width(-1)).unwrap();
    assert!(text(&unlimited)
        .contains("- two words that go on for a while and then some more words after that\n"));

    // Canonical: explicit document, double-quoted scalars, flow collections, one node per line. The events came
    // from plain untagged scalars, hence the non-specific tag `!` (see `loose`).
    let canonical = emit_with(&events, |e| e.set_canonical(true)).unwrap();
    assert!(
        text(&canonical).starts_with(
            "---\n{\n  ? ! \"name\"\n  : ! \"caf\\xE9\",\n  ? ! \"list\"\n  : [\n    ! \"one\",\n"
        ),
        "{}",
        text(&canonical)
    );

    for out in [&crlf, &cr, &lf, &unicode, &indent4, &narrow, &unlimited] {
        assert_eq!(reparsed_shape(out), shape(&events));
    }
    assert_eq!(reparsed_shape(&canonical), shape(&events));
}

#[test]
fn emitter_writes_utf16_with_a_bom() {
    let source = "name: Zo\u{eb}\nkanji: \u{65e5}\u{672c}\u{8a9e}\n";
    let events = parse_all(source.as_bytes()).unwrap();
    // Characters outside the BMP are always written as escapes; read back, they are surrogate pairs in the input.
    let astral = parse_all("\"\u{1F600}\"\n".as_bytes()).unwrap();
    for (encoding, bom, big_endian) in [
        (Encoding::Utf16Le, [0xFF, 0xFE], false),
        (Encoding::Utf16Be, [0xFE, 0xFF], true),
    ] {
        let out = emit_with(&events, |e| {
            e.set_encoding(encoding);
            e.set_unicode(true);
        })
        .unwrap();
        assert_eq!(out[..2], bom);
        assert_eq!(out, utf16(source, big_endian, true), "{encoding:?}");
        let reparsed = parse_all(&out).unwrap();
        assert_eq!(reparsed[0].data, EventData::StreamStart { encoding });
        assert_eq!(shape(&reparsed), shape(&events));

        let out = emit_with(&astral, |e| e.set_encoding(encoding)).unwrap();
        assert_eq!(
            out,
            utf16("\"\\U0001F600\"\n", big_endian, true),
            "{encoding:?}"
        );
        assert_eq!(scalars(&parse_all(&out).unwrap()), scalars(&astral));
    }
    // UTF-8 output has no BOM, and the encoding of the STREAM-START event is used when none was set.
    assert_eq!(
        text(&emit_with(&events, |e| e.set_unicode(true)).unwrap()),
        source
    );
    let from_utf16 = parse_all(&utf16(source, false, true)).unwrap();
    assert_eq!(emit(&from_utf16)[..2], [0xFF, 0xFE]);
}

/// A `Write` whose bytes the test can read back.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("disk full"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn emitter_writer_output_matches_string_output() {
    for sample in SAMPLES {
        let events = parse_all(sample.as_bytes()).unwrap();
        let sink = Shared::default();
        let mut emitter = Emitter::new();
        emitter.set_output(sink.clone());
        for event in &events {
            emitter.emit(event.clone()).unwrap();
        }
        emitter.flush().unwrap();
        assert_eq!(*sink.0.borrow(), emit(&events), "{sample:?}");
    }
}

#[test]
fn emitter_reports_write_failures_and_bad_event_order() {
    // A failing writer.
    let events = parse_all(b"a: 1\n").unwrap();
    let mut emitter = Emitter::new();
    emitter.set_output(FailingWriter);
    let err = events
        .iter()
        .try_for_each(|e| emitter.emit(e.clone()))
        .unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Writer, Some("write error"))
    );
    assert_eq!(emitter.error(), &err);

    // A string output that is too small keeps what fits.
    let mut emitter = Emitter::new();
    emitter.set_output_string(3);
    let err = events
        .iter()
        .try_for_each(|e| emitter.emit(e.clone()))
        .unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Writer, Some("write error"))
    );
    assert_eq!(emitter.output_string(), b"a: ");

    // Events out of order.
    let cases: [(Vec<Event>, &str); 4] = [
        (
            vec![Event::document_start(None, &[], true), plain("x")],
            "expected STREAM-START",
        ),
        (
            vec![
                Event::stream_start(Encoding::Utf8),
                plain("x"),
                Event::stream_end(),
            ],
            "expected DOCUMENT-START or STREAM-END",
        ),
        (
            vec![
                Event::stream_start(Encoding::Utf8),
                Event::document_start(None, &[], true),
                Event::document_end(true),
                Event::stream_end(),
            ],
            "expected SCALAR, SEQUENCE-START, MAPPING-START, or ALIAS",
        ),
        (
            vec![
                Event::stream_start(Encoding::Utf8),
                Event::document_start(None, &[], true),
                plain("x"),
                plain("y"),
                Event::stream_end(),
            ],
            "expected DOCUMENT-END",
        ),
    ];
    for (events, problem) in cases {
        let err = emit_with(&events, |_| {}).unwrap_err();
        assert_eq!((err.kind, err.problem), (ErrorType::Emitter, Some(problem)));
    }

    // Values the emitter cannot write.
    let err = emit_with(&document(vec![Event::alias("")]), |_| {}).unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Emitter, Some("alias value must not be empty"))
    );
    let err = emit_with(
        &document(vec![Event::scalar(
            Some("a b"),
            None,
            "x",
            true,
            true,
            ScalarStyle::Any,
        )]),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (
            ErrorType::Emitter,
            Some("anchor value must contain alphanumerical characters only")
        )
    );
    let err = emit_with(
        &document(vec![Event::scalar(
            None,
            None,
            "x",
            false,
            false,
            ScalarStyle::Any,
        )]),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(
        (err.kind, err.problem),
        (
            ErrorType::Emitter,
            Some("neither tag nor implicit flags are specified")
        )
    );
}

// ---- round trips ----

#[test]
fn events_survive_emit_and_reparse() {
    for sample in SAMPLES {
        let events = parse_all(sample.as_bytes()).unwrap();
        assert_balanced(&events);
        let out = emit_with(&events, |e| e.set_unicode(true)).unwrap();
        let reparsed =
            parse_all(&out).unwrap_or_else(|e| panic!("{sample:?} -> {:?}: {e}", text(&out)));
        assert_eq!(
            shape(&reparsed),
            shape(&events),
            "{sample:?} -> {:?}",
            text(&out)
        );
        // Scalar styles are kept too for these samples.
        assert_eq!(
            scalars(&reparsed),
            scalars(&events),
            "{sample:?} -> {:?}",
            text(&out)
        );
        // The emitter's own output is a fixed point: emitting it again gives the same bytes.
        let again = emit_with(&reparsed, |e| e.set_unicode(true)).unwrap();
        assert_eq!(text(&again), text(&out), "{sample:?}");
    }
}

#[test]
fn events_survive_every_emitter_configuration() {
    for sample in SAMPLES {
        let events = parse_all(sample.as_bytes()).unwrap();
        for canonical in [false, true] {
            for indent in [2, 7] {
                for width in [-1, 10, 80] {
                    for unicode in [false, true] {
                        for line_break in [Break::Ln, Break::CrLn] {
                            let out = emit_with(&events, |e| {
                                e.set_canonical(canonical);
                                e.set_indent(indent);
                                e.set_width(width);
                                e.set_unicode(unicode);
                                e.set_break(line_break);
                            })
                            .unwrap();
                            let reparsed =
                                parse_all(&out).unwrap_or_else(|e| panic!("{:?}: {e}", text(&out)));
                            let values = |ev: &[Event]| {
                                scalars(ev).into_iter().map(|(v, _)| v).collect::<Vec<_>>()
                            };
                            assert_eq!(values(&reparsed), values(&events), "{:?}", text(&out));
                            if !canonical {
                                assert_eq!(loose(&reparsed), loose(&events), "{:?}", text(&out));
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn documents_survive_dump_and_reload() {
    for sample in SAMPLES {
        let documents = load_all(sample.as_bytes()).unwrap();
        let out = dump_with(&documents, |e| e.set_unicode(true)).unwrap();
        let reloaded =
            load_all(&out).unwrap_or_else(|e| panic!("{sample:?} -> {:?}: {e}", text(&out)));
        assert_eq!(reloaded.len(), documents.len(), "{sample:?}");
        for (a, b) in documents.iter().zip(&reloaded) {
            assert_eq!(tree(b), tree(a), "{sample:?} -> {:?}", text(&out));
            // The loader numbers nodes in document order and the dumper writes them in that order.
            assert_eq!(b.nodes.len(), a.nodes.len());
            assert_eq!(b.version_directive, a.version_directive);
            assert_eq!(b.tag_directives, a.tag_directives);
        }
        // Dumping the reloaded documents gives the same bytes.
        assert_eq!(
            text(&dump_with(&reloaded, |e| e.set_unicode(true)).unwrap()),
            text(&out),
            "{sample:?}"
        );
    }
}

#[test]
fn dumper_writes_shared_nodes_as_anchors_and_aliases() {
    let documents = load_all(b"base: &b {x: 1}\nuse: *b\nloop: &l [*l]\n").unwrap();
    let out = text(&dump_with(&documents, |_| {}).unwrap());
    // The dumper names anchors itself.
    assert_eq!(
        out,
        "base: &id001 {x: 1}\nuse: *id001\nloop: &id002 [*id002]\n"
    );
    assert_eq!(
        tree(&load_all(out.as_bytes()).unwrap()[0]),
        tree(&documents[0])
    );
}

#[test]
fn document_api_builds_what_the_dumper_writes() {
    let mut doc = Document::new(None, &[], true, true);
    let root = doc.add_mapping(None, MappingStyle::Block);
    assert_eq!(root, 1);
    let name_key = doc.add_scalar(None, "name", ScalarStyle::Plain);
    let name = doc.add_scalar(None, "built by hand", ScalarStyle::Plain);
    let tags_key = doc.add_scalar(None, "tags", ScalarStyle::Plain);
    let tags = doc.add_sequence(None, SequenceStyle::Flow);
    let fast = doc.add_scalar(None, "fast", ScalarStyle::Plain);
    let count = doc.add_scalar(Some(yaml::INT_TAG), "3", ScalarStyle::Plain);
    let text_key = doc.add_scalar(None, "text", ScalarStyle::Plain);
    let literal = doc.add_scalar(None, "two\nlines\n", ScalarStyle::Literal);
    let again_key = doc.add_scalar(None, "again", ScalarStyle::Plain);
    assert!(doc.append_mapping_pair(root, name_key, name));
    assert!(doc.append_mapping_pair(root, tags_key, tags));
    assert!(doc.append_sequence_item(tags, fast));
    assert!(doc.append_sequence_item(tags, count));
    assert!(doc.append_mapping_pair(root, text_key, literal));
    // The same node used twice becomes an anchor and an alias.
    assert!(doc.append_mapping_pair(root, again_key, tags));

    // Wrong ids and wrong node kinds are refused and change nothing.
    let before = doc.clone();
    assert!(!doc.append_sequence_item(tags, 0));
    assert!(!doc.append_sequence_item(tags, 99));
    assert!(!doc.append_sequence_item(root, fast));
    assert!(!doc.append_sequence_item(name, fast));
    assert!(!doc.append_mapping_pair(tags, name_key, name));
    assert!(!doc.append_mapping_pair(root, 0, name));
    assert!(!doc.append_mapping_pair(root, name_key, 99));
    assert!(!doc.append_mapping_pair(99, name_key, name));
    assert_eq!(doc, before);

    let out = text(&dump_with(std::slice::from_ref(&doc), |_| {}).unwrap());
    assert_eq!(
        out,
        "name: built by hand\ntags: &id001 [fast, !!int 3]\ntext: |\n  two\n  lines\nagain: *id001\n"
    );
    let reloaded = &load_all(out.as_bytes()).unwrap()[0];
    assert_eq!(tree(reloaded), tree(&doc));
    let node: &Node = reloaded.get_node(reloaded.nodes.len() as NodeItem).unwrap();
    assert!(matches!(&node.data, NodeData::Scalar { value, .. } if value == "again"));
}

#[test]
fn dumper_handles_empty_and_multiple_documents() {
    // open + close with nothing in between is an empty stream.
    assert_eq!(dump_with(&[], |_| {}).unwrap(), b"");

    let mut first = Document::new(
        Some(VersionDirective { major: 1, minor: 1 }),
        &[],
        false,
        false,
    );
    first.add_scalar(None, "one", ScalarStyle::Plain);
    let mut second = Document::new(None, &[], true, true);
    let seq = second.add_sequence(None, SequenceStyle::Block);
    let item = second.add_scalar(None, "two", ScalarStyle::DoubleQuoted);
    assert!(second.append_sequence_item(seq, item));
    let out = text(&dump_with(&[first.clone(), second.clone()], |_| {}).unwrap());
    assert_eq!(out, "%YAML 1.1\n--- one\n...\n---\n- \"two\"\n");
    let reloaded = load_all(out.as_bytes()).unwrap();
    assert_eq!(
        reloaded.iter().map(tree).collect::<Vec<_>>(),
        [tree(&first), tree(&second)]
    );

    // dump() opens the stream itself when open() was not called.
    let mut emitter = Emitter::new();
    emitter.set_output_string(usize::MAX);
    emitter.dump(second).unwrap();
    emitter.close().unwrap();
    assert_eq!(emitter.output_string(), b"- \"two\"\n");
}

// ---- errors ----

#[test]
fn malformed_input_gives_errors_with_positions() {
    struct Case {
        input: &'static [u8],
        kind: ErrorType,
        problem: &'static str,
        context: Option<&'static str>,
        /// (line, column) of `problem_mark`.
        at: (usize, usize),
    }
    let case = |input, kind, problem, context, at| Case {
        input,
        kind,
        problem,
        context,
        at,
    };
    use ErrorType::{Parser as P, Scanner as S};
    let cases = [
        case(
            b"a: \"unterminated\n" as &[u8],
            S,
            "found unexpected end of stream",
            Some("while scanning a quoted scalar"),
            (1, 0),
        ),
        case(
            b"'unterminated",
            S,
            "found unexpected end of stream",
            Some("while scanning a quoted scalar"),
            (0, 13),
        ),
        case(
            b"a: b: c\n",
            S,
            "mapping values are not allowed in this context",
            None,
            (0, 4),
        ),
        case(
            b"a: 1\n\tb: 2\n",
            S,
            "found a tab character that violates indentation",
            Some("while scanning a plain scalar"),
            (1, 0),
        ),
        case(
            b"key: @value\n",
            S,
            "found character that cannot start any token",
            Some("while scanning for the next token"),
            (0, 5),
        ),
        case(
            b"a: \"bad \\q escape\"\n",
            S,
            "found unknown escape character",
            Some("while parsing a quoted scalar"),
            (0, 8),
        ),
        case(
            b"a: \"\\xZZ\"\n",
            S,
            "did not find expected hexdecimal number",
            Some("while parsing a quoted scalar"),
            (0, 6),
        ),
        case(
            b"a\nb: 1\n",
            S,
            "mapping values are not allowed in this context",
            None,
            (1, 1),
        ),
        case(
            b"- a\nb\n",
            S,
            "could not find expected ':'",
            Some("while scanning a simple key"),
            (2, 0),
        ),
        case(
            b"- |x\n  text\n",
            S,
            "did not find expected comment or line break",
            Some("while scanning a block scalar"),
            (0, 3),
        ),
        case(
            b"a: &\n",
            S,
            "did not find expected alphabetic or numeric character",
            Some("while scanning an anchor"),
            (0, 4),
        ),
        case(
            b"%YAML 1.x\n---\n",
            S,
            "did not find expected version number",
            Some("while scanning a %YAML directive"),
            (0, 8),
        ),
        case(
            b"[a, b\n",
            P,
            "did not find expected ',' or ']'",
            Some("while parsing a flow sequence"),
            (1, 0),
        ),
        case(
            b"{a: 1, b\n",
            P,
            "did not find expected ',' or '}'",
            Some("while parsing a flow mapping"),
            (1, 0),
        ),
        case(
            b"- a\nb: 1\n",
            P,
            "did not find expected '-' indicator",
            Some("while parsing a block collection"),
            (1, 0),
        ),
        case(
            b"a: 1\n- b\n",
            P,
            "did not find expected key",
            Some("while parsing a block mapping"),
            (1, 0),
        ),
        case(
            b"a: ]\n",
            P,
            "did not find expected node content",
            Some("while parsing a block node"),
            (0, 3),
        ),
        case(
            b"- !e!x y\n",
            P,
            "found undefined tag handle",
            Some("while parsing a node"),
            (0, 2),
        ),
        case(
            b"%YAML 2.0\n---\na\n",
            P,
            "found incompatible YAML document",
            None,
            (0, 0),
        ),
        case(
            b"%YAML 1.1\n%YAML 1.1\n---\n",
            P,
            "found duplicate %YAML directive",
            None,
            (1, 0),
        ),
        case(
            b"%TAG !a! x:\n%TAG !a! y:\n---\n",
            P,
            "found duplicate %TAG directive",
            None,
            (1, 0),
        ),
        case(
            b"a\n--- b\n... c\n",
            P,
            "did not find expected <document start>",
            None,
            (2, 4),
        ),
    ];
    let mut wrong = Vec::new();
    for c in cases {
        let shown = String::from_utf8_lossy(c.input).into_owned();
        let mut parser = parser_for(c.input);
        let err = drain_events(&mut parser).expect_err(&shown);
        let got = (
            err.kind,
            err.problem,
            err.context,
            (err.problem_mark.line, err.problem_mark.column),
        );
        if got != (c.kind, Some(c.problem), c.context, c.at) {
            wrong.push(format!("{shown:?}: {got:?}"));
            continue;
        }
        assert!(err.problem_mark.index <= c.input.len(), "{shown:?}");
        assert!(
            err.context_mark.index <= err.problem_mark.index,
            "{shown:?}"
        );
        // The error stays readable on the parser, and later calls give "no event" instead of repeating it.
        assert_eq!(parser.error(), &err);
        assert_eq!(parser.parse().unwrap(), Event::default());
        assert_eq!(parser.scan().unwrap(), Token::default());
        // The loader reports the same error.
        assert_eq!(load_all(c.input).unwrap_err(), err, "{shown:?}");
        // Display names the kind and the problem.
        assert_eq!(err.to_string(), format!("{:?}: {}", c.kind, c.problem));
    }
    assert!(wrong.is_empty(), "unexpected errors:\n{}", wrong.join("\n"));
}

#[test]
fn scanner_errors_reach_scan_directly() {
    let mut parser = parser_for(b"ok: 1\nbad: 'open\n");
    let mut seen = 0;
    let err = loop {
        match parser.scan() {
            Ok(token) => {
                assert_ne!(token.data, TokenData::None);
                seen += 1;
            }
            Err(err) => break err,
        }
    };
    // STREAM-START, BLOCK-MAPPING-START, KEY, ok, VALUE, 1, KEY, bad, VALUE come out before the error.
    assert_eq!(seen, 9);
    assert_eq!(
        (err.kind, err.problem),
        (ErrorType::Scanner, Some("found unexpected end of stream"))
    );
    assert_eq!(err.context_mark, mark(11, 1, 5));
}

#[test]
fn undecodable_input_gives_reader_errors_with_byte_offsets() {
    struct Case {
        input: Vec<u8>,
        problem: &'static str,
        offset: usize,
        value: i32,
    }
    let case = |input: &[u8], problem, offset, value| Case {
        input: input.to_vec(),
        problem,
        offset,
        value,
    };
    let cases = [
        case(b"a: \xff\n", "invalid leading UTF-8 octet", 3, 0xff),
        case(
            b"a: \xc3(\n",
            "invalid trailing UTF-8 octet",
            4,
            b'(' as i32,
        ),
        case(b"a: \xe6\x97", "incomplete UTF-8 octet sequence", 3, -1),
        case(
            b"a: \xc0\x80\n",
            "invalid length of a UTF-8 sequence",
            3,
            -1,
        ),
        case(b"a: \xed\xa0\x80\n", "invalid Unicode character", 3, 0xd800),
        case(b"a: \x01\n", "control characters are not allowed", 3, 1),
        case(b"\xff\xfea\x00:", "incomplete UTF-16 character", 4, -1),
        case(
            b"\xff\xfe\x00\xdc",
            "unexpected low surrogate area",
            2,
            0xdc00,
        ),
        case(
            b"\xff\xfe\x3d\xd8",
            "incomplete UTF-16 surrogate pair",
            2,
            -1,
        ),
        case(
            b"\xff\xfe\x3d\xd8a\x00",
            "expected low surrogate area",
            4,
            0x61,
        ),
    ];
    let mut wrong = Vec::new();
    for c in cases {
        let mut parser = parser_for(&c.input);
        let err = drain_events(&mut parser).expect_err(c.problem);
        let got = (err.kind, err.problem, err.problem_offset, err.problem_value);
        if got != (ErrorType::Reader, Some(c.problem), c.offset, c.value) {
            wrong.push(format!("{:?}: {got:?}", c.input));
            continue;
        }
        assert!(err.problem_offset <= c.input.len());
        assert_eq!(load_all(&c.input).unwrap_err(), err);
        assert_eq!(scan_all(&c.input).unwrap_err(), err);
    }
    assert!(wrong.is_empty(), "unexpected errors:\n{}", wrong.join("\n"));
}

/// Parses with all three layers and checks what must hold whether the input is valid or not.
fn check_any_input(input: &[u8]) {
    let tokens = scan_all(input);
    let events = parse_all(input);
    let loaded = load_all(input);
    let check_error = |err: &Error| {
        assert_ne!(err.kind, ErrorType::NoError);
        assert!(err.problem.is_some_and(|p| !p.is_empty()), "{err:?}");
        // Positions never point past the input.
        assert!(
            err.problem_mark.index <= input.len(),
            "{err:?} in {input:?}"
        );
        assert!(
            err.context_mark.index <= input.len(),
            "{err:?} in {input:?}"
        );
        assert!(err.problem_offset <= input.len(), "{err:?} in {input:?}");
    };
    match &tokens {
        Ok(tokens) => {
            assert!(matches!(
                tokens.first().unwrap().data,
                TokenData::StreamStart { .. }
            ));
            assert_eq!(tokens.last().unwrap().data, TokenData::StreamEnd);
            for pair in tokens.windows(2) {
                assert!(pair[0].start_mark.index <= pair[1].start_mark.index);
            }
        }
        Err(err) => {
            check_error(err);
            // What the scanner refuses, the parser refuses too (it may stop earlier, at a grammar error).
            assert!(matches!(err.kind, ErrorType::Reader | ErrorType::Scanner));
            assert!(events.is_err(), "{input:?}");
        }
    }
    match &events {
        Ok(events) => {
            assert_balanced(events);
            for event in events {
                assert!(event.start_mark.index <= event.end_mark.index);
                assert!(event.end_mark.index <= input.len());
            }
            // Valid events can be emitted and read back.
            let out = emit_with(events, |_| {}).unwrap();
            let reparsed = parse_all(&out).unwrap_or_else(|e| panic!("{input:?} -> {out:?}: {e}"));
            assert_eq!(loose(&reparsed), loose(events), "{input:?}");
        }
        Err(err) => {
            check_error(err);
            assert!(matches!(
                err.kind,
                ErrorType::Reader | ErrorType::Scanner | ErrorType::Parser
            ));
            assert!(loaded.is_err(), "{input:?}");
        }
    }
    match &loaded {
        Ok(documents) => {
            for document in documents {
                let n = document.nodes.len() as NodeItem;
                for node in &document.nodes {
                    match &node.data {
                        NodeData::Scalar { .. } => {}
                        NodeData::Sequence { items, .. } => {
                            assert!(items.iter().all(|&i| i >= 1 && i <= n))
                        }
                        NodeData::Mapping { pairs, .. } => {
                            assert!(pairs
                                .iter()
                                .all(|p| p.key >= 1 && p.key <= n && p.value >= 1 && p.value <= n))
                        }
                    }
                }
            }
        }
        Err(err) => {
            check_error(err);
            // Only alias and anchor problems are the loader's own.
            assert!(
                events.is_err() || err.kind == ErrorType::Composer,
                "{input:?}"
            );
        }
    }
}

#[test]
fn truncated_input_is_parsed_or_refused_cleanly() {
    let mut inputs: Vec<Vec<u8>> = SAMPLES.iter().map(|s| s.as_bytes().to_vec()).collect();
    let rich = "%YAML 1.1\n%TAG !e! tag:example.com,2000:\n--- !e!doc\nkey: &a [one, \"tw\\u00e9o\", 'thr''ee']\n? {x: *a}\n: !!str |\n  lit\u{e9}ral\n\u{65e5}: >-\n  folded \u{1F600}\n...\n";
    inputs.push(rich.as_bytes().to_vec());
    inputs.push(utf16(rich, false, true));
    inputs.push(utf16(rich, true, true));
    let mut refused = 0;
    let mut accepted = 0;
    for input in &inputs {
        // Every prefix, including cuts inside multi-byte characters, escapes, quotes and directives.
        for cut in 0..=input.len() {
            let prefix = &input[..cut];
            check_any_input(prefix);
            match parse_all(prefix) {
                Ok(_) => accepted += 1,
                Err(_) => refused += 1,
            }
        }
    }
    // Both outcomes must really occur, or the test would say nothing.
    assert!(refused > 100, "refused {refused}");
    assert!(accepted > 100, "accepted {accepted}");
}

#[test]
fn corrupted_input_is_parsed_or_refused_cleanly() {
    let base = "%TAG !e! tag:example.com,2000:\n---\nkey: &a [one, \"t\\x41wo\", 'three']\n? {x: *a}\n: !e!t |\n  literal\nlast: >-\n  folded\n";
    let replacements: &[u8] = b"\x00\t\n\r !\"#%&'*,-:>?[]{}|\\\x7f\x80\xc3\xe6\xf0\xff";
    let mut refused = 0;
    let mut state = 0x2545F491u32;
    for position in 0..base.len() {
        for &byte in replacements {
            // Replace one byte.
            let mut input = base.as_bytes().to_vec();
            input[position] = byte;
            check_any_input(&input);
            refused += parse_all(&input).is_err() as usize;
        }
        // Delete a run, and duplicate a run, at fixed pseudo-random lengths.
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let run = 1 + (state >> 28) as usize;
        let end = (position + run).min(base.len());
        let mut deleted = base.as_bytes().to_vec();
        deleted.drain(position..end);
        check_any_input(&deleted);
        let mut doubled = base.as_bytes()[..end].to_vec();
        doubled.extend_from_slice(&base.as_bytes()[position..]);
        check_any_input(&doubled);
    }
    assert!(refused > 500, "refused {refused}");
}

#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    let depth = 2000;
    let flow = "[".repeat(depth) + &"]".repeat(depth);
    let mut block = String::new();
    for level in 0..depth {
        block += &format!("{}k:\n", " ".repeat(level));
    }
    for input in [flow, block] {
        let events = parse_all(input.as_bytes()).unwrap();
        assert_balanced(&events);
        let documents = load_all(input.as_bytes()).unwrap();
        assert!(documents[0].nodes.len() >= depth);
        let out = dump_with(&documents, |_| {}).unwrap();
        assert_eq!(
            load_all(&out).unwrap()[0].nodes.len(),
            documents[0].nodes.len()
        );
        // Unclosed at every level: an error, not a crash.
        let unclosed = &input.as_bytes()[..input.len() / 2];
        check_any_input(unclosed);
    }
}

// ---- version ----

#[test]
fn version_is_that_of_the_ported_library() {
    assert_eq!(yaml::get_version(), (0, 2, 5));
    assert_eq!(yaml::get_version_string(), "0.2.5");
}

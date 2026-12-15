//! The code under test. Every function must return normally for every input; the driver treats a panic as a bug.
//! No result is "expected" here beyond termination and absence of panics: differential checks live in
//! `yaml-difftest`.

use crate::Rng;
use std::io::{self, Read, Write};
use yaml::*;

/// A reader that hands out the input in chunks of a fixed size and can fail after some bytes.
struct Chunked {
    data: Vec<u8>,
    pos: usize,
    chunk: usize,
    fail_after: Option<usize>,
}

impl Read for Chunked {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(f) = self.fail_after {
            if self.pos >= f {
                return Err(io::Error::other("injected read error"));
            }
        }
        let n = buf.len().min(self.chunk).min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn new_parser(data: &[u8], rng: &mut Rng) -> Parser {
    let mut p = Parser::new();
    if rng.chance(8) {
        p.set_encoding(*rng.pick(&[Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be]));
    }
    match rng.below(4) {
        0 => p.set_input_string(data),
        1 => p.set_input(Chunked {
            data: data.to_vec(),
            pos: 0,
            chunk: *rng.pick(&[1, 2, 3, 7, 4096, 16384, 16385]),
            fail_after: None,
        }),
        2 if !data.is_empty() => p.set_input(Chunked {
            data: data.to_vec(),
            pos: 0,
            chunk: *rng.pick(&[1, 5, 100]),
            fail_after: Some(rng.below(data.len())),
        }),
        _ => p.set_input(Chunked {
            data: data.to_vec(),
            pos: 0,
            chunk: usize::MAX,
            fail_after: None,
        }),
    }
    p
}

/// Scan, parse and load `data` three times (each with a fresh parser), then call the entry points again after
/// the stream ended or an error occurred.
pub fn parser_target(data: &[u8], rng: &mut Rng) {
    let cap = data.len() * 4 + 1000;

    // Scanner.
    let mut p = new_parser(data, rng);
    let mut n = 0;
    loop {
        match p.scan() {
            Ok(t) if t.data == TokenData::None => break,
            Ok(_) => {}
            Err(_) => break,
        }
        n += 1;
        assert!(n <= cap, "scanner does not terminate");
    }
    for _ in 0..3 {
        let _ = p.scan();
        let _ = p.parse();
        let _ = p.load();
    }

    // Parser.
    let mut p = new_parser(data, rng);
    let mut n = 0;
    let mut depth: i64 = 0;
    while let Ok(e) = p.parse() {
        match e.data {
            EventData::None => break,
            EventData::SequenceStart { .. } | EventData::MappingStart { .. } => depth += 1,
            EventData::SequenceEnd | EventData::MappingEnd => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0, "unbalanced collection events");
        n += 1;
        assert!(n <= cap, "parser does not terminate");
    }
    for _ in 0..3 {
        let _ = p.parse();
    }

    // Loader.
    let mut p = new_parser(data, rng);
    let mut docs = 0;
    while let Ok(Some(d)) = p.load() {
        // Every item index must be valid.
        for node in &d.nodes {
            match &node.data {
                NodeData::Sequence { items, .. } => {
                    for &i in items {
                        assert!(d.get_node(i).is_some(), "bad item index");
                    }
                }
                NodeData::Mapping { pairs, .. } => {
                    for pr in pairs {
                        assert!(
                            d.get_node(pr.key).is_some() && d.get_node(pr.value).is_some(),
                            "bad pair index"
                        );
                    }
                }
                NodeData::Scalar { .. } => {}
            }
        }
        docs += 1;
        assert!(docs <= cap, "loader does not terminate");
    }
    let _ = p.load();
    let _ = p.load();

    // The reader on its own.
    let mut p = new_parser(data, rng);
    for len in [1usize, 2, 4, 100, 1000] {
        if p.reader_update_buffer(len).is_err() {
            break;
        }
        let (ptr, last, unread) = p.reader_positions();
        assert!(ptr <= last && last <= p.reader_buffer().len() && unread <= last);
        // Consume the characters the way a consumer would: one ASCII-aware step at a time.
        let take = unread.min(len);
        let mut bytes = 0;
        for _ in 0..take {
            let b = p.reader_buffer()[ptr + bytes];
            bytes += if b < 0x80 {
                1
            } else if b < 0xE0 {
                2
            } else if b < 0xF0 {
                3
            } else {
                4
            };
        }
        p.reader_set_positions(ptr + bytes.min(last - ptr), unread - take);
    }
}

/// A `Write` that fails after a number of bytes.
struct Sink {
    limit: usize,
    written: usize,
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written + buf.len() > self.limit {
            return Err(io::Error::other("injected write error"));
        }
        self.written += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn new_emitter(rng: &mut Rng) -> Emitter {
    let mut e = Emitter::new();
    match rng.below(4) {
        0 => e.set_output_string(rng.below(200)),
        1 => e.set_output(Sink {
            limit: rng.below(500),
            written: 0,
        }),
        2 => e.set_output_string(1 << 24),
        _ => e.set_output(io::sink()),
    }
    if rng.chance(3) {
        e.set_encoding(*rng.pick(&[Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be]));
    }
    e.set_canonical(rng.chance(4));
    e.set_unicode(rng.chance(2));
    e.set_indent(*rng.pick(&[-1, 0, 1, 2, 3, 4, 8, 9, 10, 100]));
    e.set_width(*rng.pick(&[-5, -1, 0, 1, 2, 3, 10, 20, 40, 80, 1000]));
    e.set_break(*rng.pick(&[Break::Any, Break::Cr, Break::Ln, Break::CrLn]));
    e
}

const WORDS: &[&str] = &[
    "",
    "a",
    "abc",
    " lead",
    "trail ",
    "two  spaces",
    "multi\nline",
    "multi\n\nblank",
    "tab\there",
    "colon: x",
    "- dash",
    "? q",
    "# hash",
    " #h",
    "x #h",
    "!bang",
    "&amp",
    "*star",
    "%pct",
    "@at",
    "`bt",
    "'q'",
    "\"dq\"",
    "[a]",
    "{a}",
    "a,b",
    "|",
    ">",
    "---",
    "...",
    "null",
    "~",
    "true",
    "123",
    "1.5",
    "caf\u{e9}",
    "\u{263a}",
    "\u{1F600}",
    "\u{85}",
    "\u{2028}",
    "\u{2029}",
    "\u{feff}",
    "\u{0}",
    "\u{7}",
    "\u{1b}",
    "\u{7f}",
    "\r",
    "\r\n",
    "end\n",
    "\n",
    "\n\n",
    " ",
    "  ",
    "a\u{a0}b",
];

const TAGS: &[&str] = &[
    "!",
    "!local",
    "!!str",
    "!e!foo",
    "tag:yaml.org,2002:str",
    "tag:yaml.org,2002:int",
    "tag:example.com,2000:x y",
    "!<x>",
    "a b",
    "%41",
    "!!",
    "tag:a,b:c",
    "",
    "tag:yaml.org,2002:",
    "tag:\u{e9}",
    "[x]",
    "x,y",
];

const ANCHORS: &[&str] = &[
    "a", "anchor", "x1", "a b", "", "a:b", "\u{e9}", "a-b_c", "*", "[", "A",
];

fn word(rng: &mut Rng) -> String {
    if rng.chance(12) {
        // Long values: past the 128-byte simple-key limit and the best_width, and past 1024.
        let unit = *rng.pick(&["x", "k", "word ", "a: ", "\n", "\u{e9}"]);
        return unit.repeat(*rng.pick(&[100, 130, 1100, 5000]));
    }
    let mut s = String::new();
    for _ in 0..1 + rng.below(2) {
        s.push_str(rng.pick(WORDS));
    }
    s
}

fn opt_pick(rng: &mut Rng, items: &[&str]) -> Option<String> {
    let v = rng.pick(items).to_string();
    if rng.chance(3) {
        Some(v)
    } else {
        None
    }
}

fn scalar_style(rng: &mut Rng) -> ScalarStyle {
    *rng.pick(&[
        ScalarStyle::Any,
        ScalarStyle::Plain,
        ScalarStyle::SingleQuoted,
        ScalarStyle::DoubleQuoted,
        ScalarStyle::Literal,
        ScalarStyle::Folded,
    ])
}

fn gen_node(rng: &mut Rng, out: &mut Vec<Event>, depth: usize, anchors: &mut Vec<String>) {
    let kind = if depth > 6 {
        rng.below(2)
    } else {
        rng.below(5)
    };
    match kind {
        0 if !anchors.is_empty() && rng.chance(4) => {
            let a = rng.pick(anchors).clone();
            out.push(Event::alias(&a));
        }
        0 | 1 => {
            let anchor = opt_pick(rng, ANCHORS);
            if let Some(a) = &anchor {
                anchors.push(a.clone());
            }
            let tag = opt_pick(rng, TAGS);
            let value = word(rng);
            out.push(Event::scalar(
                anchor.as_deref(),
                tag.as_deref(),
                &value,
                rng.chance(2),
                rng.chance(2),
                scalar_style(rng),
            ));
        }
        2 | 3 => {
            let anchor = opt_pick(rng, ANCHORS);
            if let Some(a) = &anchor {
                anchors.push(a.clone());
            }
            let tag = opt_pick(rng, TAGS);
            out.push(Event::sequence_start(
                anchor.as_deref(),
                tag.as_deref(),
                rng.chance(2),
                *rng.pick(&[
                    SequenceStyle::Any,
                    SequenceStyle::Block,
                    SequenceStyle::Flow,
                ]),
            ));
            for _ in 0..rng.below(4) {
                gen_node(rng, out, depth + 1, anchors);
            }
            out.push(Event::sequence_end());
        }
        _ => {
            let anchor = opt_pick(rng, ANCHORS);
            if let Some(a) = &anchor {
                anchors.push(a.clone());
            }
            let tag = opt_pick(rng, TAGS);
            out.push(Event::mapping_start(
                anchor.as_deref(),
                tag.as_deref(),
                rng.chance(2),
                *rng.pick(&[MappingStyle::Any, MappingStyle::Block, MappingStyle::Flow]),
            ));
            for _ in 0..rng.below(4) {
                gen_node(rng, out, depth + 1, anchors);
                gen_node(rng, out, depth + 1, anchors);
            }
            out.push(Event::mapping_end());
        }
    }
}

/// A random, mostly well-formed event stream, then corrupted with some probability.
pub fn gen_events(rng: &mut Rng) -> Vec<Event> {
    let mut ev = vec![Event::stream_start(*rng.pick(&[
        Encoding::Any,
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
    ]))];
    for _ in 0..1 + rng.below(3) {
        let version = if rng.chance(4) {
            Some(VersionDirective {
                major: 1,
                minor: 1 + rng.below(2) as i32,
            })
        } else {
            None
        };
        let mut tds = Vec::new();
        if rng.chance(4) {
            tds.push(TagDirective {
                handle: ["!e!", "!!", "!", "!x!", "e", "!a b!", ""][rng.below(7)].to_string(),
                prefix: rng.pick(TAGS).as_bytes().to_vec(),
            });
        }
        ev.push(Event::document_start(version, &tds, rng.chance(2)));
        let mut anchors = Vec::new();
        gen_node(rng, &mut ev, 0, &mut anchors);
        ev.push(Event::document_end(rng.chance(2)));
    }
    ev.push(Event::stream_end());
    if rng.chance(3) {
        for _ in 0..1 + rng.below(3) {
            if ev.is_empty() {
                break;
            }
            let i = rng.below(ev.len());
            match rng.below(4) {
                0 => {
                    ev.remove(i);
                }
                1 => {
                    let e = ev[i].clone();
                    ev.insert(i, e);
                }
                2 => {
                    let j = rng.below(ev.len());
                    ev.swap(i, j);
                }
                _ => {
                    let e = ev[rng.below(ev.len())].clone();
                    ev[i] = e;
                }
            }
        }
    }
    ev
}

fn emit_all(e: &mut Emitter, events: Vec<Event>, rng: &mut Rng) {
    let mut failures = 0;
    for ev in events {
        if e.emit(ev).is_err() {
            failures += 1;
            if failures > 2 {
                break;
            }
        }
    }
    let _ = e.flush();
    if rng.chance(4) {
        let _ = e.emit(Event::stream_end());
    }
}

pub fn gen_document(rng: &mut Rng) -> Document {
    let tds = if rng.chance(4) {
        vec![TagDirective {
            handle: "!e!".into(),
            prefix: b"tag:example.com,2000:".to_vec(),
        }]
    } else {
        Vec::new()
    };
    let mut d = Document::new(None, &tds, rng.chance(2), rng.chance(2));
    let n = 1 + rng.below(8);
    let mut ids = Vec::new();
    for _ in 0..n {
        let tag = opt_pick(rng, TAGS);
        let id = match rng.below(3) {
            0 => {
                let v = word(rng);
                d.add_scalar(tag.as_deref(), &v, scalar_style(rng))
            }
            1 => d.add_sequence(
                tag.as_deref(),
                *rng.pick(&[
                    SequenceStyle::Any,
                    SequenceStyle::Block,
                    SequenceStyle::Flow,
                ]),
            ),
            _ => d.add_mapping(
                tag.as_deref(),
                *rng.pick(&[MappingStyle::Any, MappingStyle::Block, MappingStyle::Flow]),
            ),
        };
        ids.push(id);
    }
    for _ in 0..rng.below(3 * n) {
        let parent = *rng.pick(&ids);
        let child = *rng.pick(&ids);
        let k = *rng.pick(&ids);
        // May legitimately fail (wrong node kind): that is the API's "false".
        if !d.append_sequence_item(parent, child) {
            let _ = d.append_mapping_pair(parent, k, child);
        }
    }
    d
}

/// Emit event streams derived from `data` (parsed by the port itself), random event streams and random
/// documents, with random emitter options and output sinks.
pub fn emitter_target(data: &[u8], rng: &mut Rng) {
    // Events of the input.
    let mut p = Parser::new();
    p.set_input_string(data);
    let mut events = Vec::new();
    while let Ok(ev) = p.parse() {
        if ev.data == EventData::None || events.len() > 20000 {
            break;
        }
        events.push(ev);
    }
    if !events.is_empty() {
        let mut e = new_emitter(rng);
        emit_all(&mut e, events, rng);
    }

    // Random events.
    let events = gen_events(rng);
    let mut e = new_emitter(rng);
    emit_all(&mut e, events, rng);

    // Documents.
    let mut e = new_emitter(rng);
    let _ = e.open();
    for _ in 0..1 + rng.below(3) {
        let d = gen_document(rng);
        let _ = e.dump(d);
    }
    let _ = e.close();
    let _ = e.flush();

    // Documents loaded from the input, dumped again.
    let mut p = Parser::new();
    p.set_input_string(data);
    let mut docs = Vec::new();
    while let Ok(Some(d)) = p.load() {
        docs.push(d);
        if docs.len() > 50 {
            break;
        }
    }
    if !docs.is_empty() {
        let mut e = new_emitter(rng);
        let _ = e.open();
        for d in docs {
            let _ = e.dump(d);
        }
        let _ = e.close();
    }
}

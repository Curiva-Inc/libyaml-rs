//! Event streams and documents for the emitter/dumper comparisons: taken from the C parser over the corpus (valid
//! input only), then mutated; plus the emitter option grids.

use crate::compare::{EmitOptions, OutputKind, BIG_LIMIT};
use crate::mutate::Rng;
use yaml::*;
use yaml_oracle::OracleParser;

/// The C parser's event stream for `input`, if the whole stream parses without error.
pub fn events_from_input(input: &[u8]) -> Option<Vec<Event>> {
    let mut p = OracleParser::new();
    p.set_input_string(input);
    let mut out = Vec::new();
    loop {
        let e = p.parse().ok()?;
        if e.data == EventData::None {
            return None;
        }
        let end = e.data == EventData::StreamEnd;
        out.push(e);
        if end {
            return Some(out);
        }
        if out.len() > 200_000 {
            return None;
        }
    }
}

/// The C loader's documents for `input`, if the whole stream loads without error (at least one document).
pub fn documents_from_input(input: &[u8]) -> Option<Vec<Document>> {
    let mut p = OracleParser::new();
    p.set_input_string(input);
    let mut out = Vec::new();
    while let Some(d) = p.load().ok()? {
        out.push(d);
        if out.len() > 1000 {
            return None;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

const SPECIAL: &[&str] = &[
    " ",
    "  ",
    "\t",
    "\n",
    "\n\n",
    "\r",
    "\r\n",
    ": ",
    " #",
    "#",
    "- ",
    "-",
    "?",
    "? ",
    "!",
    "&",
    "*",
    "\u{1}",
    "\u{7}",
    "\u{1b}",
    "\u{7f}",
    "\u{80}",
    "\u{85}",
    "\u{9f}",
    "\u{a0}",
    "\u{2028}",
    "\u{2029}",
    "\u{feff}",
    "\u{fffe}",
    "\u{ffff}",
    "\u{1F600}",
    "\u{10ffff}",
    "\u{e9}",
    "\u{20ac}",
    "\0",
    "'",
    "\"",
    "\\",
    "%",
    "@",
    "`",
    "[",
    "]",
    "{",
    "}",
    ",",
    "|",
    ">",
    "---",
    "...",
    "--- ",
    "... ",
    "key: value",
    " - x",
    "a  b",
    "a\n b",
    "a\n\nb",
    "\n a",
    " \n",
    "x ",
    " x",
    "\tx",
    "x\t",
];

const ANCHORS: &[&str] = &[
    "a", "b", "a1", "A_b-c", "", "a b", "a\n", "\u{e9}", "a:b", "a,b", "[", "*", "&", "!",
];

const TAGS: &[&str] = &[
    "tag:yaml.org,2002:str",
    "tag:yaml.org,2002:int",
    "tag:yaml.org,2002:null",
    "tag:yaml.org,2002:seq",
    "tag:yaml.org,2002:map",
    "tag:yaml.org,2002:binary",
    "!foo",
    "!",
    "!!",
    "!!str",
    "!<x>",
    "!e!x",
    "tag:example.com,2000:x",
    "tag:example.com,2000:",
    "",
    "%41",
    "!a b",
    "!a\nb",
    "!a,b",
    "!a[b]",
    "!a{b}",
    "!a#b",
    "!a%b",
    "!\u{e9}",
    "tag:e.com,2000:a b",
    "tag:e.com,2000:a%20b",
    "tag:e.com,2000:\u{20ac}",
    "x:y",
    "a",
    "tag:yaml.org,2002:",
    "!!",
    "!x!y",
];

fn random_string(rng: &mut Rng, base: &str) -> String {
    match rng.below(8) {
        0 => rng.pick(SPECIAL).to_string(),
        1 => format!("{base}{}", rng.pick(SPECIAL)),
        2 => format!("{}{base}", rng.pick(SPECIAL)),
        3 => {
            let idx: Vec<usize> = base
                .char_indices()
                .map(|(i, _)| i)
                .chain([base.len()])
                .collect();
            let at = idx[rng.below(idx.len())];
            format!("{}{}{}", &base[..at], rng.pick(SPECIAL), &base[at..])
        }
        4 => {
            // Long values: past the 1024-byte single-line threshold and past the width.
            let n = *rng.pick(&[1023usize, 1024, 1025, 1026, 2000, 3000, 70_000]);
            let word = *rng.pick(&["a", "ab ", "word ", "x y", "\u{e9}", "\u{1F600} ", "a\n"]);
            word.repeat(n / word.len().max(1) + 1)
        }
        5 => format!("{}{}{}", rng.pick(SPECIAL), base, rng.pick(SPECIAL)),
        6 => base.replace(' ', rng.pick(&["  ", "\t", "\n", " # ", ": "])),
        _ => format!("{base}{}{}", rng.pick(SPECIAL), rng.pick(SPECIAL)),
    }
}

fn random_opt_string(rng: &mut Rng, pool: &[&str], keep: &Option<String>) -> Option<String> {
    match rng.below(4) {
        0 => None,
        1 => keep.clone(),
        _ => Some(rng.pick(pool).to_string()),
    }
}

fn random_tag(rng: &mut Rng, keep: &Option<Vec<u8>>) -> Option<Vec<u8>> {
    match rng.below(4) {
        0 => None,
        1 => keep.clone(),
        _ => Some(rng.pick(TAGS).as_bytes().to_vec()),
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

fn random_simple_event(rng: &mut Rng) -> Event {
    let data = match rng.below(9) {
        0 => EventData::Scalar {
            anchor: None,
            tag: None,
            value: random_string(rng, "x"),
            plain_implicit: rng.chance(2),
            quoted_implicit: rng.chance(2),
            style: scalar_style(rng),
        },
        1 => EventData::Alias {
            anchor: rng.pick(ANCHORS).to_string(),
        },
        2 => EventData::SequenceStart {
            anchor: None,
            tag: None,
            implicit: rng.chance(2),
            style: *rng.pick(&[
                SequenceStyle::Any,
                SequenceStyle::Block,
                SequenceStyle::Flow,
            ]),
        },
        3 => EventData::SequenceEnd,
        4 => EventData::MappingStart {
            anchor: None,
            tag: None,
            implicit: rng.chance(2),
            style: *rng.pick(&[MappingStyle::Any, MappingStyle::Block, MappingStyle::Flow]),
        },
        5 => EventData::MappingEnd,
        6 => EventData::DocumentStart {
            version_directive: None,
            tag_directives: Vec::new(),
            implicit: rng.chance(2),
        },
        7 => EventData::DocumentEnd {
            implicit: rng.chance(2),
        },
        _ => EventData::StreamEnd,
    };
    Event {
        data,
        start_mark: Mark::default(),
        end_mark: Mark::default(),
    }
}

const DIRECTIVES: &[(&str, &str)] = &[
    ("!e!", "tag:e.com,2000:"),
    ("!", "!"),
    ("!!", "tag:yaml.org,2002:"),
    ("!!", "tag:y,2002:"),
    ("!a!", "x y"),
    ("!a!", "tag:%41:"),
    ("e", "x"),
    ("!e", "x"),
    ("e!", "x"),
    ("!a-b_c!", "p:"),
    ("!a b!", "p:"),
    ("!!", ""),
    ("!x!", "!"),
    ("!x!", "!y"),
    ("!x!", "a,b"),
    ("!x!", "a\u{e9}"),
    ("!x!", "tag:x,1:"),
];

fn mutate_one_event(rng: &mut Rng, ev: &mut Event) {
    match &mut ev.data {
        EventData::StreamStart { encoding } => {
            *encoding = *rng.pick(&[
                Encoding::Any,
                Encoding::Utf8,
                Encoding::Utf16Le,
                Encoding::Utf16Be,
            ])
        }
        EventData::DocumentStart {
            version_directive,
            tag_directives,
            implicit,
        } => match rng.below(4) {
            0 => *implicit = !*implicit,
            1 => {
                *version_directive = Some(*rng.pick(&[
                    VersionDirective { major: 1, minor: 1 },
                    VersionDirective { major: 1, minor: 2 },
                    VersionDirective { major: 2, minor: 0 },
                    VersionDirective { major: 1, minor: 0 },
                    VersionDirective { major: 0, minor: 0 },
                    VersionDirective {
                        major: -1,
                        minor: 1,
                    },
                ]))
            }
            2 => {
                let (h, pfx) = *rng.pick(DIRECTIVES);
                tag_directives.push(TagDirective {
                    handle: h.to_string(),
                    prefix: pfx.as_bytes().to_vec(),
                });
            }
            _ => {
                *version_directive = None;
                tag_directives.clear();
            }
        },
        EventData::DocumentEnd { implicit } => *implicit = !*implicit,
        EventData::Alias { anchor } => *anchor = rng.pick(ANCHORS).to_string(),
        EventData::Scalar {
            anchor,
            tag,
            value,
            plain_implicit,
            quoted_implicit,
            style,
        } => match rng.below(7) {
            0 => *style = scalar_style(rng),
            1 => *plain_implicit = !*plain_implicit,
            2 => *quoted_implicit = !*quoted_implicit,
            3 => *anchor = random_opt_string(rng, ANCHORS, anchor),
            4 => *tag = random_tag(rng, tag),
            _ => *value = random_string(rng, value),
        },
        EventData::SequenceStart {
            anchor,
            tag,
            implicit,
            style,
        } => match rng.below(4) {
            0 => {
                *style = *rng.pick(&[
                    SequenceStyle::Any,
                    SequenceStyle::Block,
                    SequenceStyle::Flow,
                ])
            }
            1 => *implicit = !*implicit,
            2 => *anchor = random_opt_string(rng, ANCHORS, anchor),
            _ => *tag = random_tag(rng, tag),
        },
        EventData::MappingStart {
            anchor,
            tag,
            implicit,
            style,
        } => match rng.below(4) {
            0 => *style = *rng.pick(&[MappingStyle::Any, MappingStyle::Block, MappingStyle::Flow]),
            1 => *implicit = !*implicit,
            2 => *anchor = random_opt_string(rng, ANCHORS, anchor),
            _ => *tag = random_tag(rng, tag),
        },
        _ => {}
    }
}

/// Mutates an event stream: drop / duplicate / reorder events, change styles, flags, anchors, tags, directives and
/// scalar contents. 1..=4 mutations.
pub fn mutate_events(rng: &mut Rng, base: &[Event]) -> Vec<Event> {
    let mut v = base.to_vec();
    for _ in 0..1 + rng.below(4) {
        if v.is_empty() {
            break;
        }
        let i = rng.below(v.len());
        match rng.below(10) {
            0 => {
                v.remove(i);
            }
            1 => {
                let e = v[i].clone();
                v.insert(i, e);
            }
            2 => {
                if i + 1 < v.len() {
                    v.swap(i, i + 1);
                }
            }
            3 => {
                let e = random_simple_event(rng);
                v.insert(i, e);
            }
            4 => {
                let e = random_simple_event(rng);
                v[i] = e;
            }
            _ => mutate_one_event(rng, &mut v[i]),
        }
    }
    v
}

pub const WIDTHS: [i32; 9] = [-1, 0, 1, 2, 5, 20, 40, 80, 1000];
pub const INDENTS: [i32; 7] = [0, 1, 2, 3, 4, 9, 10];
pub const BREAKS: [Break; 4] = [Break::Any, Break::Cr, Break::Ln, Break::CrLn];
pub const ENCODINGS: [Encoding; 4] = [
    Encoding::Any,
    Encoding::Utf8,
    Encoding::Utf16Le,
    Encoding::Utf16Be,
];

/// One uniformly random point of the option cross product (mostly string output; sometimes a tiny output limit or a
/// failing writer to exercise the write-error paths).
pub fn sample_options(rng: &mut Rng) -> EmitOptions {
    let output = match rng.below(20) {
        0 => OutputKind::String(*rng.pick(&[0usize, 1, 2, 3, 10, 100, 1000, 20_000])),
        1 => OutputKind::Writer(None),
        2 => OutputKind::Writer(Some(*rng.pick(&[0usize, 1, 10, 100, 20_000]))),
        _ => OutputKind::String(BIG_LIMIT),
    };
    EmitOptions {
        canonical: rng.chance(2),
        unicode: rng.chance(2),
        width: *rng.pick(&WIDTHS),
        indent: *rng.pick(&INDENTS),
        line_break: *rng.pick(&BREAKS),
        encoding: *rng.pick(&ENCODINGS),
        output,
    }
}

/// The full cross product canonical x unicode x width x indent x break x encoding (string output).
pub fn all_options() -> Vec<EmitOptions> {
    let mut v = Vec::new();
    for canonical in [false, true] {
        for unicode in [false, true] {
            for width in WIDTHS {
                for indent in INDENTS {
                    for line_break in BREAKS {
                        for encoding in ENCODINGS {
                            v.push(EmitOptions {
                                canonical,
                                unicode,
                                width,
                                indent,
                                line_break,
                                encoding,
                                output: OutputKind::String(BIG_LIMIT),
                            });
                        }
                    }
                }
            }
        }
    }
    v
}

/// Mutates documents: styles, tags, scalar values, extra sharing (aliases) and cycles via re-pointed children,
/// directives and implicit flags.
pub fn mutate_documents(rng: &mut Rng, base: &[Document]) -> Vec<Document> {
    let mut v = base.to_vec();
    for _ in 0..1 + rng.below(4) {
        if v.is_empty() {
            break;
        }
        let di = rng.below(v.len());
        let d = &mut v[di];
        match rng.below(8) {
            0 => d.start_implicit = !d.start_implicit,
            1 => d.end_implicit = !d.end_implicit,
            2 => {
                d.version_directive = Some(*rng.pick(&[
                    VersionDirective { major: 1, minor: 1 },
                    VersionDirective { major: 1, minor: 2 },
                    VersionDirective { major: 2, minor: 0 },
                ]))
            }
            3 => {
                let (h, p) = *rng.pick(DIRECTIVES);
                d.tag_directives.push(TagDirective {
                    handle: h.to_string(),
                    prefix: p.as_bytes().to_vec(),
                });
            }
            4 => {
                if d.nodes.is_empty() {
                    continue;
                }
                let n = d.nodes.len() as i32;
                let ni = rng.below(d.nodes.len());
                match &mut d.nodes[ni].data {
                    NodeData::Sequence { items, .. } if !items.is_empty() => {
                        let k = rng.below(items.len());
                        items[k] = 1 + rng.below(n as usize) as i32;
                    }
                    NodeData::Mapping { pairs, .. } if !pairs.is_empty() => {
                        let k = rng.below(pairs.len());
                        if rng.chance(2) {
                            pairs[k].key = 1 + rng.below(n as usize) as i32;
                        } else {
                            pairs[k].value = 1 + rng.below(n as usize) as i32;
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                if d.nodes.is_empty() {
                    continue;
                }
                let ni = rng.below(d.nodes.len());
                let node = &mut d.nodes[ni];
                match rng.below(3) {
                    0 => node.tag = rng.pick(TAGS).as_bytes().to_vec(),
                    1 => match &mut node.data {
                        NodeData::Scalar { style, .. } => *style = scalar_style(rng),
                        NodeData::Sequence { style, .. } => {
                            *style = *rng.pick(&[
                                SequenceStyle::Any,
                                SequenceStyle::Block,
                                SequenceStyle::Flow,
                            ])
                        }
                        NodeData::Mapping { style, .. } => {
                            *style = *rng.pick(&[
                                MappingStyle::Any,
                                MappingStyle::Block,
                                MappingStyle::Flow,
                            ])
                        }
                    },
                    _ => {
                        if let NodeData::Scalar { value, .. } = &mut node.data {
                            *value = random_string(rng, value);
                        }
                    }
                }
            }
        }
    }
    v
}

/// Rough size in bytes of an event stream's text (values, anchors, tags, directives).
pub fn events_size(events: &[Event]) -> usize {
    events
        .iter()
        .map(|e| {
            64 + match &e.data {
                EventData::Scalar {
                    anchor, tag, value, ..
                } => {
                    value.len()
                        + anchor.as_ref().map_or(0, |a| a.len())
                        + tag.as_ref().map_or(0, |t| t.len())
                }
                EventData::Alias { anchor } => anchor.len(),
                EventData::SequenceStart { anchor, tag, .. }
                | EventData::MappingStart { anchor, tag, .. } => {
                    anchor.as_ref().map_or(0, |a| a.len()) + tag.as_ref().map_or(0, |t| t.len())
                }
                EventData::DocumentStart { tag_directives, .. } => tag_directives
                    .iter()
                    .map(|d| d.handle.len() + d.prefix.len())
                    .sum(),
                _ => 0,
            }
        })
        .sum()
}

/// Rough size in bytes of the text of a set of documents.
pub fn documents_size(docs: &[Document]) -> usize {
    docs.iter()
        .map(|d| {
            64 + d
                .tag_directives
                .iter()
                .map(|t| t.handle.len() + t.prefix.len())
                .sum::<usize>()
                + d.nodes
                    .iter()
                    .map(|n| {
                        64 + n.tag.len()
                            + match &n.data {
                                NodeData::Scalar { value, .. } => value.len(),
                                NodeData::Sequence { items, .. } => items.len() * 4,
                                NodeData::Mapping { pairs, .. } => pairs.len() * 8,
                            }
                    })
                    .sum::<usize>()
        })
        .sum()
}

/// The original C is memory-unsafe after a failed write with a UTF-16 output: `yaml_emitter_flush` recodes the whole
/// still-pending buffer into `raw_buffer` again on every retry without resetting `raw_buffer.last`, so enough data
/// overflows the fixed 32 KiB raw buffer on the heap (found by this harness: double free / SIGSEGV in the oracle).
/// Cases of that kind are not comparable by definition, so large inputs get an output that does not fail.
pub fn c_safe_options(mut opts: EmitOptions, size: usize) -> EmitOptions {
    let failing = !matches!(opts.output, OutputKind::String(l) if l >= BIG_LIMIT);
    if failing && opts.encoding != Encoding::Utf8 && size > 1000 {
        opts.output = OutputKind::String(BIG_LIMIT);
    }
    opts
}

/// Maximum collection nesting depth of an event stream.
pub fn max_depth(events: &[Event]) -> usize {
    let (mut depth, mut max) = (0usize, 0usize);
    for e in events {
        match e.data {
            EventData::SequenceStart { .. } | EventData::MappingStart { .. } => {
                depth += 1;
                max = max.max(depth);
            }
            EventData::SequenceEnd | EventData::MappingEnd => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

fn fresh_oracle_emitter() -> yaml_oracle::OracleEmitter {
    let mut e = yaml_oracle::OracleEmitter::new();
    e.set_output_string(1 << 16);
    e
}

/// True if the C event constructors accept `event` (they refuse for instance invalid directives).
pub fn constructible_event(event: &Event) -> bool {
    let mut e = fresh_oracle_emitter();
    let _ = e.emit(event.clone());
    !e.last_construct_failed()
}

/// True if the C document constructors accept `doc`.
pub fn constructible_document(doc: &Document) -> bool {
    let mut e = fresh_oracle_emitter();
    let _ = e.dump(doc.clone());
    !e.last_construct_failed()
}

pub fn events_constructible(events: &[Event]) -> bool {
    events.iter().all(constructible_event)
}

pub fn documents_constructible(docs: &[Document]) -> bool {
    docs.iter().all(constructible_document)
}

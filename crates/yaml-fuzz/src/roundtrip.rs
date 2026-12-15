//! Round-trip targets: events -> emit -> reparse and document -> dump -> reload must give the same thing.
//!
//! "The same" is meant semantically: styles, implicit flags, encodings and marks may change, and a tag that the
//! event itself marks as implicit may legitimately be dropped by the emitter (it is then a wildcard). Everything
//! else (structure, anchors, aliases, scalar values, explicit tags, directives, node sharing) must survive.
//! A mismatch is not automatically a port bug: libyaml itself does not round-trip every stream. It is saved as a
//! finding and then checked against the C library.

use crate::targets::{gen_document, gen_events};
use crate::Rng;
use yaml::*;

/// A normalised event: the part that must survive a round trip.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Norm {
    StreamStart,
    StreamEnd,
    DocStart(Option<(i32, i32)>, Vec<(String, Vec<u8>)>),
    DocEnd,
    Alias(String),
    Scalar(Option<String>, Tag, String),
    SeqStart(Option<String>, Tag),
    SeqEnd,
    MapStart(Option<String>, Tag),
    MapEnd,
}

/// What a tag may become. `Exact` is what the reparse must give; `Any` is an explicit tag the event marks as
/// implicit (the emitter may drop it); `NoneOrBang` is a scalar without tag that is not implicit for the style the
/// emitter had to pick: libyaml then writes the non-specific tag `!`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tag {
    Exact(Option<Vec<u8>>),
    Any,
    NoneOrBang,
}

fn tag_expect(tag: &Option<Vec<u8>>, implicit_false: bool, scalar_both_implicit: bool) -> Tag {
    match tag {
        None if scalar_both_implicit || !implicit_false => Tag::Exact(None),
        None => Tag::NoneOrBang,
        Some(t) if implicit_false => Tag::Exact(Some(t.clone())),
        Some(_) => Tag::Any,
    }
}

fn norm(e: &Event, expected: bool) -> Option<Norm> {
    Some(match &e.data {
        EventData::None => return None,
        EventData::StreamStart { .. } => Norm::StreamStart,
        EventData::StreamEnd => Norm::StreamEnd,
        EventData::DocumentStart {
            version_directive,
            tag_directives,
            ..
        } => Norm::DocStart(
            version_directive.map(|v| (v.major, v.minor)),
            tag_directives
                .iter()
                .map(|t| (t.handle.clone(), t.prefix.clone()))
                .collect(),
        ),
        EventData::DocumentEnd { .. } => Norm::DocEnd,
        EventData::Alias { anchor } => Norm::Alias(anchor.clone()),
        EventData::Scalar {
            anchor,
            tag,
            value,
            plain_implicit,
            quoted_implicit,
            ..
        } => Norm::Scalar(
            anchor.clone(),
            if expected {
                // Scalars: both flags false = explicit tag required; one flag false and no tag = maybe `!`.
                if tag.is_none() && (!*plain_implicit || !*quoted_implicit) {
                    Tag::NoneOrBang
                } else {
                    tag_expect(tag, !*plain_implicit && !*quoted_implicit, true)
                }
            } else {
                Tag::Exact(tag.clone())
            },
            value.clone(),
        ),
        EventData::SequenceStart {
            anchor,
            tag,
            implicit,
            ..
        } => Norm::SeqStart(
            anchor.clone(),
            if expected {
                tag_expect(tag, !*implicit, true)
            } else {
                Tag::Exact(tag.clone())
            },
        ),
        EventData::SequenceEnd => Norm::SeqEnd,
        EventData::MappingStart {
            anchor,
            tag,
            implicit,
            ..
        } => Norm::MapStart(
            anchor.clone(),
            if expected {
                tag_expect(tag, !*implicit, true)
            } else {
                Tag::Exact(tag.clone())
            },
        ),
        EventData::MappingEnd => Norm::MapEnd,
    })
}

/// `expected` carries wildcards (`None` tag) that match any actual tag.
fn matches(expected: &Norm, actual: &Norm) -> bool {
    fn tag_ok(e: &Tag, a: &Tag) -> bool {
        match (e, a) {
            (Tag::Any, _) => true,
            (Tag::NoneOrBang, Tag::Exact(t)) => {
                t.is_none() || t.as_deref() == Some(b"!".as_slice())
            }
            (Tag::Exact(x), Tag::Exact(y)) => x == y,
            _ => false,
        }
    }
    match (expected, actual) {
        (Norm::Scalar(a1, t1, v1), Norm::Scalar(a2, t2, v2)) => {
            a1 == a2 && v1 == v2 && tag_ok(t1, t2)
        }
        (Norm::SeqStart(a1, t1), Norm::SeqStart(a2, t2))
        | (Norm::MapStart(a1, t1), Norm::MapStart(a2, t2)) => a1 == a2 && tag_ok(t1, t2),
        (a, b) => a == b,
    }
}

/// Anchors that are defined before use and not required to be unique (the emitter does not check either).
fn aliases_defined(events: &[Event]) -> bool {
    let mut seen: Vec<&str> = Vec::new();
    for e in events {
        match &e.data {
            EventData::DocumentStart { .. } => seen.clear(),
            EventData::Alias { anchor } => {
                if !seen.contains(&anchor.as_str()) {
                    return false;
                }
            }
            EventData::Scalar {
                anchor: Some(a), ..
            }
            | EventData::SequenceStart {
                anchor: Some(a), ..
            }
            | EventData::MappingStart {
                anchor: Some(a), ..
            } => seen.push(a),
            _ => {}
        }
    }
    true
}

pub struct Outcome {
    /// Emission succeeded and the output was compared.
    pub checked: bool,
    /// `Some(description)` when the round trip does not hold.
    pub mismatch: Option<String>,
    /// The mismatch is reproduced byte for byte by the original C library (needs `--features oracle`): libyaml
    /// itself does not round-trip this stream, so it is not a port bug.
    pub explained_by_c: bool,
}

/// Emitter options, kept so that the same configuration can be given to the port and to the C oracle.
#[derive(Clone, Copy, Debug)]
struct Cfg {
    encoding: Option<Encoding>,
    canonical: bool,
    unicode: bool,
    indent: i32,
    width: i32,
    line_break: Break,
}

fn pick_cfg(rng: &mut Rng) -> Cfg {
    Cfg {
        encoding: rng
            .chance(3)
            .then(|| *rng.pick(&[Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be])),
        canonical: rng.chance(4),
        unicode: rng.chance(2),
        indent: *rng.pick(&[-1, 2, 3, 4, 8]),
        width: *rng.pick(&[-1, 0, 1, 5, 10, 20, 40, 80]),
        line_break: *rng.pick(&[Break::Any, Break::Cr, Break::Ln, Break::CrLn]),
    }
}

fn port_emitter(c: &Cfg) -> Emitter {
    let mut e = Emitter::new();
    e.set_output_string(1 << 26);
    if let Some(enc) = c.encoding {
        e.set_encoding(enc);
    }
    e.set_canonical(c.canonical);
    e.set_unicode(c.unicode);
    e.set_indent(c.indent);
    e.set_width(c.width);
    e.set_break(c.line_break);
    e
}

/// The bytes the original C library writes for the same events (`None` if its emitter fails).
#[cfg(feature = "oracle")]
fn c_output(c: &Cfg, run: impl FnOnce(&mut yaml_oracle::OracleEmitter) -> bool) -> Option<Vec<u8>> {
    let mut e = yaml_oracle::OracleEmitter::new();
    e.set_output_string(1 << 26);
    if let Some(enc) = c.encoding {
        e.set_encoding(enc);
    }
    e.set_canonical(c.canonical);
    e.set_unicode(c.unicode);
    e.set_indent(c.indent);
    e.set_width(c.width);
    e.set_break(c.line_break);
    run(&mut e).then(|| e.output_string().to_vec())
}

/// Emits `events` (all must be accepted) and compares the reparse with the input stream.
pub fn check_events(events: &[Event], rng: &mut Rng) -> Outcome {
    let none = |m: Option<String>| Outcome {
        checked: false,
        mismatch: m,
        explained_by_c: false,
    };
    if !aliases_defined(events) {
        return none(None);
    }
    let cfg = pick_cfg(rng);
    let mut e = port_emitter(&cfg);
    for ev in events {
        if e.emit(ev.clone()).is_err() {
            return none(None);
        }
    }
    if e.flush().is_err() {
        return none(None);
    }
    let bytes = e.output_string().to_vec();
    let expected: Vec<Norm> = events.iter().filter_map(|x| norm(x, true)).collect();
    let mut p = Parser::new();
    p.set_input_string(&bytes);
    let mut actual = Vec::new();
    loop {
        match p.parse() {
            Ok(ev) => {
                if ev.data == EventData::None {
                    break;
                }
                let end = ev.data == EventData::StreamEnd;
                actual.extend(norm(&ev, false));
                if end {
                    break;
                }
            }
            Err(err) => {
                let msg = format!(
                    "emitted stream does not reparse: {err:?}\n--- output ({} bytes):\n{}",
                    bytes.len(),
                    String::from_utf8_lossy(&bytes)
                );
                return finish(msg, explained_events(&cfg, events, &bytes));
            }
        }
    }
    let ok =
        expected.len() == actual.len() && expected.iter().zip(&actual).all(|(x, y)| matches(x, y));
    if ok {
        return Outcome {
            checked: true,
            mismatch: None,
            explained_by_c: false,
        };
    }
    let first = expected
        .iter()
        .zip(&actual)
        .position(|(x, y)| !matches(x, y))
        .unwrap_or(expected.len().min(actual.len()));
    let msg = format!(
        "reparsed events differ at index {first}: expected {:?}, got {:?} (lengths {} / {})\n--- output:\n{}",
        expected.get(first),
        actual.get(first),
        expected.len(),
        actual.len(),
        String::from_utf8_lossy(&bytes)
    );
    finish(msg, explained_events(&cfg, events, &bytes))
}

fn finish(msg: String, explained: bool) -> Outcome {
    Outcome {
        checked: true,
        mismatch: Some(msg),
        explained_by_c: explained,
    }
}

#[cfg(feature = "oracle")]
fn explained_events(cfg: &Cfg, events: &[Event], port_bytes: &[u8]) -> bool {
    let c = c_output(cfg, |e| {
        events.iter().all(|ev| e.emit(ev.clone()).is_ok()) && e.flush().is_ok()
    });
    c.as_deref() == Some(port_bytes)
}

#[cfg(not(feature = "oracle"))]
fn explained_events(_: &Cfg, _: &[Event], _: &[u8]) -> bool {
    false
}

#[cfg(feature = "oracle")]
fn explained_docs(cfg: &Cfg, docs: &[Document], port_bytes: &[u8]) -> bool {
    let c = c_output(cfg, |e| {
        e.open().is_ok()
            && docs.iter().all(|d| e.dump(d.clone()).is_ok())
            && e.close().is_ok()
            && e.flush().is_ok()
    });
    c.as_deref() == Some(port_bytes)
}

#[cfg(not(feature = "oracle"))]
fn explained_docs(_: &Cfg, _: &[Document], _: &[u8]) -> bool {
    false
}

/// Canonical text of the node graph reachable from the root: depth-first, with first-visit numbers so that sharing
/// (aliases) and cycles are compared, scalar styles ignored, the tag `!` read as the default tag (the loader does).
fn canon(d: &Document) -> String {
    fn tag_of(n: &Node) -> String {
        let default = match &n.data {
            NodeData::Scalar { .. } => DEFAULT_SCALAR_TAG,
            NodeData::Sequence { .. } => DEFAULT_SEQUENCE_TAG,
            NodeData::Mapping { .. } => DEFAULT_MAPPING_TAG,
        };
        if n.tag == b"!" {
            default.to_string()
        } else {
            String::from_utf8_lossy(&n.tag).into_owned()
        }
    }
    fn walk(d: &Document, id: NodeItem, seen: &mut Vec<NodeItem>, out: &mut String) {
        if let Some(pos) = seen.iter().position(|&s| s == id) {
            out.push_str(&format!("*{pos} "));
            return;
        }
        seen.push(id);
        let Some(n) = d.get_node(id) else {
            out.push_str("<missing> ");
            return;
        };
        out.push_str(&format!("&{} {:?} ", seen.len() - 1, tag_of(n)));
        match &n.data {
            NodeData::Scalar { value, .. } => out.push_str(&format!("s{value:?} ")),
            NodeData::Sequence { items, .. } => {
                out.push_str("[ ");
                for &i in items {
                    walk(d, i, seen, out);
                }
                out.push_str("] ");
            }
            NodeData::Mapping { pairs, .. } => {
                out.push_str("{ ");
                for p in pairs {
                    walk(d, p.key, seen, out);
                    walk(d, p.value, seen, out);
                }
                out.push_str("} ");
            }
        }
    }
    let mut s = String::new();
    if let Some(v) = d.version_directive {
        s.push_str(&format!("%YAML {}.{} ", v.major, v.minor));
    }
    for t in &d.tag_directives {
        s.push_str(&format!("%TAG {} {:?} ", t.handle, t.prefix));
    }
    if !d.nodes.is_empty() {
        walk(d, 1, &mut Vec::new(), &mut s);
    }
    s
}

/// Dumps `docs` and compares the reloaded documents.
pub fn check_documents(docs: Vec<Document>, rng: &mut Rng) -> Outcome {
    let skip = Outcome {
        checked: false,
        mismatch: None,
        explained_by_c: false,
    };
    let want: Vec<String> = docs.iter().map(canon).collect();
    let cfg = pick_cfg(rng);
    let mut e = port_emitter(&cfg);
    if e.open().is_err() {
        return skip;
    }
    for d in docs.iter().cloned() {
        if e.dump(d).is_err() {
            return skip;
        }
    }
    if e.close().is_err() || e.flush().is_err() {
        return skip;
    }
    let bytes = e.output_string().to_vec();
    let mut p = Parser::new();
    p.set_input_string(&bytes);
    let mut got = Vec::new();
    loop {
        match p.load() {
            Ok(Some(d)) => got.push(canon(&d)),
            Ok(None) => break,
            Err(err) => {
                let msg = format!(
                    "dumped stream does not reload: {err:?}\n--- output:\n{}",
                    String::from_utf8_lossy(&bytes)
                );
                return finish(msg, explained_docs(&cfg, &docs, &bytes));
            }
        }
    }
    if want == got {
        return Outcome {
            checked: true,
            mismatch: None,
            explained_by_c: false,
        };
    }
    let msg = format!(
        "reloaded documents differ:\n  want {want:?}\n  got  {got:?}\n--- output:\n{}",
        String::from_utf8_lossy(&bytes)
    );
    finish(msg, explained_docs(&cfg, &docs, &bytes))
}

/// Counters the driver reports (an iteration whose emission failed everywhere would otherwise look like a pass).
#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub checked: u64,
    /// Round trips that do not hold and that the C library does not reproduce (or that were not checked against it).
    pub mismatches: u64,
    /// Round trips that do not hold but are byte-identical to the original C library's output: libyaml behaviour.
    pub explained_by_c: u64,
    /// The first explained case, kept as a sample.
    pub sample_explained: Option<String>,
}

/// One iteration: parser events of `data`, random events, random documents, documents loaded from `data`.
/// Returns the first mismatch description, if any, and counts the comparisons that were made.
pub fn roundtrip_target(data: &[u8], rng: &mut Rng, stats: &mut Stats) -> Option<String> {
    let mut first = None;
    let mut note = |o: Outcome, stats: &mut Stats| {
        if o.checked {
            stats.checked += 1;
        }
        if let Some(m) = o.mismatch {
            if o.explained_by_c {
                stats.explained_by_c += 1;
                stats.sample_explained.get_or_insert(m);
            } else {
                stats.mismatches += 1;
                first.get_or_insert(m);
            }
        }
    };

    // Events the port's own parser produced for the input.
    let mut p = Parser::new();
    p.set_input_string(data);
    let mut events = Vec::new();
    while let Ok(ev) = p.parse() {
        if ev.data == EventData::None || events.len() > 20000 {
            break;
        }
        let end = ev.data == EventData::StreamEnd;
        events.push(ev);
        if end {
            break;
        }
    }
    if events
        .last()
        .is_some_and(|e| e.data == EventData::StreamEnd)
    {
        let o = check_events(&events, rng);
        note(o, stats);
    }

    // Random (mostly well-formed) event streams.
    let events = gen_events(rng);
    let o = check_events(&events, rng);
    note(o, stats);

    // Random documents (the node graph may share nodes and contain cycles).
    let docs: Vec<Document> = (0..1 + rng.below(3)).map(|_| gen_document(rng)).collect();
    let o = check_documents(docs, rng);
    note(o, stats);

    // Documents loaded from the input.
    let mut p = Parser::new();
    p.set_input_string(data);
    let mut docs = Vec::new();
    while let Ok(Some(d)) = p.load() {
        docs.push(d);
        if docs.len() > 20 {
            break;
        }
    }
    if !docs.is_empty() {
        let o = check_documents(docs, rng);
        note(o, stats);
    }
    first
}

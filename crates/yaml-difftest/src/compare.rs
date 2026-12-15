//! Comparison functions: run the same thing through the C oracle and the Rust port and describe the first
//! difference. A panic in the port is a mismatch ("PANIC").

use crate::harness::{guard, save_finding, short, Outcome};
use crate::traits::{YamlEmitter, YamlParser};
use std::cell::RefCell;
use std::fmt::Debug;
use std::io::{Read, Write};
use std::rc::Rc;
use yaml::*;
use yaml_oracle::{OracleEmitter, OracleParser};

/// Output limit of a "never fails" string output (calloc'd lazily by the oracle wrapper). Outputs can be several MB
/// (deeply nested documents with a big indent); hitting the limit with UTF-16 would send the C into its
/// memory-unsafe write-error path, see `eventgen::c_safe_options`.
pub const BIG_LIMIT: usize = 256 << 20;

pub type CmpResult = Result<Outcome, String>;

// ------------------------------------------------------------------------------------------------ input setup

/// How the input is handed to the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chunking {
    /// `set_input_string`.
    Whole,
    /// A reader returning at most this many bytes per call.
    Chunk(usize),
    /// A reader (4096-byte chunks) failing with an `io::Error` once this many bytes were delivered.
    FailAfter(usize),
}

pub const CHUNK_SIZES: [usize; 7] = [1, 2, 3, 7, 4096, 16384, 16385];
pub const FAIL_POINTS: [usize; 7] = [0, 1, 7, 100, 4097, 16385, 40000];

pub fn all_chunkings() -> Vec<Chunking> {
    let mut v = vec![Chunking::Whole];
    v.extend(CHUNK_SIZES.iter().map(|n| Chunking::Chunk(*n)));
    v.extend(FAIL_POINTS.iter().map(|n| Chunking::FailAfter(*n)));
    v
}

struct ChunkReader {
    data: Vec<u8>,
    pos: usize,
    chunk: usize,
    fail_at: Option<usize>,
}

impl Read for ChunkReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = self.data.len();
        let end = match self.fail_at {
            Some(f) if f < len => f,
            _ => len,
        };
        if self.pos >= end {
            return if end < len {
                Err(std::io::Error::other("injected read failure"))
            } else {
                Ok(0)
            };
        }
        let n = buf.len().min(self.chunk).min(end - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

pub fn setup_parser<P: YamlParser>(p: &mut P, input: &[u8], enc: Option<Encoding>, ch: Chunking) {
    if let Some(e) = enc {
        p.set_encoding(e);
    }
    match ch {
        Chunking::Whole => p.set_input_string(input),
        Chunking::Chunk(n) => p.set_input(ChunkReader {
            data: input.to_vec(),
            pos: 0,
            chunk: n,
            fail_at: None,
        }),
        Chunking::FailAfter(n) => p.set_input(ChunkReader {
            data: input.to_vec(),
            pos: 0,
            chunk: 4096,
            fail_at: Some(n),
        }),
    }
}

fn new_pair(
    input: &[u8],
    enc: Option<Encoding>,
    ch: Chunking,
) -> Result<(OracleParser, yaml::Parser), String> {
    let mut o = OracleParser::new();
    setup_parser(&mut o, input, enc, ch);
    let p = guard(|| {
        let mut p = yaml::Parser::new();
        setup_parser(&mut p, input, enc, ch);
        p
    })?;
    Ok((o, p))
}

/// Wraps a comparison so a mismatch saves the input under `fuzz-findings/`.
fn with_finding(
    kind: &str,
    input: &[u8],
    context: String,
    f: impl FnOnce() -> CmpResult,
) -> CmpResult {
    match f() {
        Ok(o) => Ok(o),
        Err(msg) => {
            let full = format!("{msg}\n  context: {context}");
            save_finding(kind, input, &full);
            Err(format!(
                "{full} (input saved in fuzz-findings/, {} bytes)",
                input.len()
            ))
        }
    }
}

fn diff<T: PartialEq + Debug>(label: &str, oracle: &T, port: &T) -> Result<(), String> {
    if oracle == port {
        Ok(())
    } else {
        Err(format!(
            "{label}: oracle={} port={}",
            short(oracle),
            short(port)
        ))
    }
}

/// Compares an oracle result with a (panic-guarded) port result.
fn diff_res<T: PartialEq + Debug>(
    label: &str,
    o: &Result<T, Error>,
    p: Result<Result<T, Error>, String>,
) -> Result<(), String> {
    let p = p.map_err(|e| format!("{label}: {e}"))?;
    diff(label, o, &p)
}

// ------------------------------------------------------------------------------------------------ tokens/events/load

pub fn compare_tokens(input: &[u8], enc: Option<Encoding>, ch: Chunking) -> CmpResult {
    with_finding(
        "tokens",
        input,
        format!("enc={enc:?} chunking={ch:?}"),
        || {
            let (mut o, mut p) = new_pair(input, enc, ch)?;
            let max = input.len() * 4 + 1000;
            let mut i = 0;
            loop {
                let ro = o.scan();
                let rp = guard(|| p.scan());
                diff_res(&format!("token #{i}"), &ro, rp)?;
                diff(
                    &format!("mark after token #{i}"),
                    &o.mark(),
                    &guard(|| p.mark())?,
                )?;
                let done = match &ro {
                    Err(_) => true,
                    Ok(t) => t.data == TokenData::None,
                };
                if done {
                    break;
                }
                i += 1;
                if i > max {
                    return Err(format!("runaway token stream (> {max} tokens)"));
                }
            }
            for k in 0..3 {
                let ro = o.scan();
                let rp = guard(|| p.scan());
                diff_res(&format!("scan #{k} after the end/error"), &ro, rp)?;
            }
            diff("error()", &o.error(), &guard(|| YamlParser::error(&p))?)?;
            diff("mark()", &o.mark(), &guard(|| p.mark())?)?;
            Ok(Outcome::Compared)
        },
    )
}

pub fn compare_events(input: &[u8], enc: Option<Encoding>, ch: Chunking) -> CmpResult {
    with_finding(
        "events",
        input,
        format!("enc={enc:?} chunking={ch:?}"),
        || {
            let (mut o, mut p) = new_pair(input, enc, ch)?;
            let max = input.len() * 4 + 1000;
            let mut i = 0;
            loop {
                let ro = o.parse();
                let rp = guard(|| p.parse());
                diff_res(&format!("event #{i}"), &ro, rp)?;
                let done = match &ro {
                    Err(_) => true,
                    Ok(e) => e.data == EventData::None,
                };
                if done {
                    break;
                }
                i += 1;
                if i > max {
                    return Err(format!("runaway event stream (> {max} events)"));
                }
            }
            for k in 0..3 {
                let ro = o.parse();
                let rp = guard(|| p.parse());
                diff_res(&format!("parse #{k} after the end/error"), &ro, rp)?;
            }
            diff("error()", &o.error(), &guard(|| YamlParser::error(&p))?)?;
            diff("mark()", &o.mark(), &guard(|| p.mark())?)?;
            Ok(Outcome::Compared)
        },
    )
}

/// Describes the first difference between two documents.
pub fn describe_document_diff(o: &Document, p: &Document) -> String {
    macro_rules! chk {
        ($f:ident) => {
            if o.$f != p.$f {
                return format!(
                    "document.{}: oracle={} port={}",
                    stringify!($f),
                    short(&o.$f),
                    short(&p.$f)
                );
            }
        };
    }
    chk!(version_directive);
    chk!(tag_directives);
    chk!(start_implicit);
    chk!(end_implicit);
    chk!(start_mark);
    chk!(end_mark);
    if o.nodes.len() != p.nodes.len() {
        return format!(
            "document.nodes.len: oracle={} port={}",
            o.nodes.len(),
            p.nodes.len()
        );
    }
    for (i, (a, b)) in o.nodes.iter().zip(&p.nodes).enumerate() {
        if a != b {
            return format!("node #{}: oracle={} port={}", i + 1, short(a), short(b));
        }
    }
    "documents equal".to_string()
}

pub fn compare_load(input: &[u8], enc: Option<Encoding>, ch: Chunking) -> CmpResult {
    with_finding(
        "load",
        input,
        format!("enc={enc:?} chunking={ch:?}"),
        || {
            let (mut o, mut p) = new_pair(input, enc, ch)?;
            let max = input.len() + 10;
            let mut i = 0;
            loop {
                let ro = o.load();
                let rp = guard(|| p.load())?;
                match (&ro, &rp) {
                    (Ok(Some(a)), Ok(Some(b))) if a != b => {
                        return Err(format!("document #{i}: {}", describe_document_diff(a, b)))
                    }
                    _ => diff(&format!("document #{i}"), &ro, &rp)?,
                }
                if !matches!(ro, Ok(Some(_))) {
                    break;
                }
                i += 1;
                if i > max {
                    return Err("runaway document stream".to_string());
                }
            }
            let ro = o.load();
            let rp = guard(|| p.load());
            diff_res("load after the end/error", &ro, rp)?;
            diff("error()", &o.error(), &guard(|| YamlParser::error(&p))?)?;
            Ok(Outcome::Compared)
        },
    )
}

// ------------------------------------------------------------------------------------------------ emitter

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    /// `set_output_string(limit)`.
    String(usize),
    /// A writer (optionally failing once more than N bytes would have been written).
    Writer(Option<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmitOptions {
    pub canonical: bool,
    pub unicode: bool,
    pub width: i32,
    pub indent: i32,
    pub line_break: Break,
    pub encoding: Encoding,
    pub output: OutputKind,
}

impl Default for EmitOptions {
    fn default() -> Self {
        EmitOptions {
            canonical: false,
            unicode: false,
            width: 0,
            indent: 0,
            line_break: Break::Any,
            encoding: Encoding::Any,
            output: OutputKind::String(BIG_LIMIT),
        }
    }
}

struct SharedWriter {
    buf: Rc<RefCell<Vec<u8>>>,
    fail_after: Option<usize>,
}

impl Write for SharedWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let mut b = self.buf.borrow_mut();
        if self.fail_after.is_some_and(|n| b.len() + data.len() > n) {
            return Err(std::io::Error::other("injected write failure"));
        }
        b.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

type Sink = Option<Rc<RefCell<Vec<u8>>>>;

fn configure<E: YamlEmitter>(opts: &EmitOptions) -> (E, Sink) {
    let mut e = E::create();
    let sink = match opts.output {
        OutputKind::String(limit) => {
            e.set_output_string(limit);
            None
        }
        OutputKind::Writer(fail_after) => {
            let buf = Rc::new(RefCell::new(Vec::new()));
            e.set_output(SharedWriter {
                buf: buf.clone(),
                fail_after,
            });
            Some(buf)
        }
    };
    e.set_encoding(opts.encoding);
    e.set_canonical(opts.canonical);
    e.set_indent(opts.indent);
    e.set_width(opts.width);
    e.set_unicode(opts.unicode);
    e.set_break(opts.line_break);
    (e, sink)
}

fn output_of<E: YamlEmitter>(e: &E, sink: &Sink) -> Vec<u8> {
    match sink {
        None => e.output_string(),
        Some(b) => b.borrow().clone(),
    }
}

fn describe_bytes_diff(a: &[u8], b: &[u8]) -> String {
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let ctx = |s: &[u8]| {
        String::from_utf8_lossy(&s[n.saturating_sub(40)..(n + 40).min(s.len())]).into_owned()
    };
    format!(
        "output differs at byte {n} (oracle len {}, port len {}): oracle ...{:?}... port ...{:?}...",
        a.len(),
        b.len(),
        ctx(a),
        ctx(b)
    )
}

fn emitter_finish(
    o: &mut OracleEmitter,
    p: &mut yaml::Emitter,
    osink: &Sink,
    psink: &Sink,
) -> Result<(), String> {
    let before_o = output_of(o, osink);
    let before_p = output_of(p, psink);
    if before_o != before_p {
        return Err(format!(
            "before flush: {}",
            describe_bytes_diff(&before_o, &before_p)
        ));
    }
    let ro = o.flush();
    let rp = guard(|| p.flush());
    diff_res("flush()", &ro, rp)?;
    let out_o = output_of(o, osink);
    let out_p = output_of(p, psink);
    if out_o != out_p {
        return Err(format!(
            "after flush: {}",
            describe_bytes_diff(&out_o, &out_p)
        ));
    }
    diff(
        "error()",
        &YamlEmitter::error(o),
        &guard(|| YamlEmitter::error(p))?,
    )
}

/// Feeds the same events to both emitters and compares every call's result, the error state, the output bytes and
/// the flush result. After the first error at most 3 more events are fed (the C keeps going, deterministically).
pub fn compare_emit(events: &[Event], opts: &EmitOptions) -> CmpResult {
    let desc = format!("opts={opts:?}");
    with_finding(
        "emit",
        format!("{events:?}").as_bytes(),
        format!("{desc}\nevents={}", short(events)),
        || {
            let (mut o, osink) = configure::<OracleEmitter>(opts);
            let (mut p, psink) = guard(|| configure::<yaml::Emitter>(opts))?;
            let mut errors = 0;
            for (i, ev) in events.iter().enumerate() {
                let ro = o.emit(ev.clone());
                if o.last_construct_failed() {
                    return Ok(Outcome::NotComparable);
                }
                let rp = guard(|| p.emit(ev.clone()));
                diff_res(&format!("emit #{i} ({})", short(&ev.data)), &ro, rp)?;
                diff(
                    &format!("error() after emit #{i}"),
                    &YamlEmitter::error(&o),
                    &guard(|| YamlEmitter::error(&p))?,
                )?;
                if ro.is_err() {
                    errors += 1;
                    if errors > 3 {
                        break;
                    }
                }
            }
            emitter_finish(&mut o, &mut p, &osink, &psink)?;
            Ok(Outcome::Compared)
        },
    )
}

/// open / dump* / close through both emitters.
pub fn compare_dump(documents: &[Document], opts: &EmitOptions, explicit_open: bool) -> CmpResult {
    let desc = format!("opts={opts:?} explicit_open={explicit_open}");
    with_finding(
        "dump",
        format!("{documents:?}").as_bytes(),
        format!("{desc}\ndocuments={}", short(documents)),
        || {
            let (mut o, osink) = configure::<OracleEmitter>(opts);
            let (mut p, psink) = guard(|| configure::<yaml::Emitter>(opts))?;
            if explicit_open {
                let ro = o.open();
                let rp = guard(|| p.open());
                diff_res("open()", &ro, rp)?;
            }
            let mut errors = 0;
            for (i, d) in documents.iter().enumerate() {
                let ro = o.dump(d.clone());
                if o.last_construct_failed() {
                    return Ok(Outcome::NotComparable);
                }
                let rp = guard(|| p.dump(d.clone()));
                diff_res(&format!("dump #{i}"), &ro, rp)?;
                diff(
                    &format!("error() after dump #{i}"),
                    &YamlEmitter::error(&o),
                    &guard(|| YamlEmitter::error(&p))?,
                )?;
                if ro.is_err() {
                    errors += 1;
                    if errors > 2 {
                        break;
                    }
                }
            }
            for k in 0..2 {
                let ro = o.close();
                let rp = guard(|| p.close());
                diff_res(&format!("close() #{k}"), &ro, rp)?;
            }
            emitter_finish(&mut o, &mut p, &osink, &psink)?;
            Ok(Outcome::Compared)
        },
    )
}

// ------------------------------------------------------------------------------------------------ reader

/// One reader step: `reader_update_buffer(update)`, then consume `consume_chars` characters (like
/// tests/test-reader.c advancing the buffer pointer by hand).
#[derive(Clone, Copy, Debug)]
pub struct ReaderOp {
    pub update: usize,
    pub consume_chars: usize,
}

fn utf8_width(first: u8) -> usize {
    match first {
        0..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

pub fn compare_reader(
    input: &[u8],
    enc: Option<Encoding>,
    ch: Chunking,
    ops: &[ReaderOp],
) -> CmpResult {
    with_finding(
        "reader",
        input,
        format!("enc={enc:?} chunking={ch:?} ops={ops:?}"),
        || {
            let (mut o, mut p) = new_pair(input, enc, ch)?;
            for (i, op) in ops.iter().enumerate() {
                let ro = o.reader_update_buffer(op.update);
                let rp = guard(|| p.reader_update_buffer(op.update));
                diff_res(&format!("op #{i} update_buffer({})", op.update), &ro, rp)?;
                diff(
                    &format!("op #{i} unread"),
                    &o.reader_unread(),
                    &guard(|| YamlParser::reader_unread(&p))?,
                )?;
                diff(
                    &format!("op #{i} eof"),
                    &o.reader_eof(),
                    &guard(|| YamlParser::reader_eof(&p))?,
                )?;
                diff(
                    &format!("op #{i} buffer_pos"),
                    &o.reader_buffer_pos(),
                    &guard(|| YamlParser::reader_buffer_pos(&p))?,
                )?;
                let bo = o.reader_buffer_bytes();
                let bp = guard(|| YamlParser::reader_buffer_bytes(&p))?;
                if bo != bp {
                    return Err(format!(
                        "op #{i} buffer bytes: {}",
                        describe_bytes_diff(&bo, &bp)
                    ));
                }
                diff(
                    &format!("op #{i} error()"),
                    &o.error(),
                    &guard(|| YamlParser::error(&p))?,
                )?;
                if ro.is_err() {
                    break;
                }
                // Consume characters (the buffer is valid UTF-8 after a successful update).
                let k = op.consume_chars.min(o.reader_unread());
                let mut bytes = 0;
                for _ in 0..k {
                    bytes += utf8_width(bo[bytes]);
                }
                if k > 0 && bytes <= bo.len() {
                    o.reader_consume(bytes, k);
                    guard(|| YamlParser::reader_consume(&mut p, bytes, k))?;
                }
            }
            diff("error()", &o.error(), &guard(|| YamlParser::error(&p))?)?;
            Ok(Outcome::Compared)
        },
    )
}

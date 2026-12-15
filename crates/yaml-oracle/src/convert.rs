//! Conversions between the C structs and the `yaml` crate's types. Rust -> C goes through the C library's own
//! constructors, so construction validation (UTF-8 checks, tag directive checks) is the C's.

use crate::ffi::*;
use std::collections::HashSet;
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use yaml::*;

/// How many times a C string that should be valid UTF-8 was not (converted lossily). Should stay 0.
pub static INVALID_UTF8_FROM_C: AtomicUsize = AtomicUsize::new(0);

/// A Rust value could not be turned into a C event/document: the C constructor refused it (or it holds an interior
/// NUL that a C string cannot carry, or a document references nodes that do not exist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructError(pub &'static str);

/// Interns a C string as `&'static str` (compare by content).
///
/// # Safety
/// `p` must be null or a NUL-terminated string.
pub unsafe fn intern(p: *const c_char) -> Option<&'static str> {
    if p.is_null() {
        return None;
    }
    static TABLE: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let s = CStr::from_ptr(p).to_string_lossy().into_owned();
    let mut t = TABLE.get_or_init(Default::default).lock().unwrap();
    if let Some(e) = t.get(s.as_str()) {
        return Some(e);
    }
    let leaked: &'static str = Box::leak(s.into_boxed_str());
    t.insert(leaked);
    Some(leaked)
}

pub fn error_type(v: u32) -> ErrorType {
    match v {
        0 => ErrorType::NoError,
        1 => ErrorType::Memory,
        2 => ErrorType::Reader,
        3 => ErrorType::Scanner,
        4 => ErrorType::Parser,
        5 => ErrorType::Composer,
        6 => ErrorType::Writer,
        7 => ErrorType::Emitter,
        _ => panic!("unknown C error type {v}"),
    }
}

pub fn encoding_from(v: u32) -> Encoding {
    match v {
        0 => Encoding::Any,
        1 => Encoding::Utf8,
        2 => Encoding::Utf16Le,
        3 => Encoding::Utf16Be,
        _ => panic!("unknown C encoding {v}"),
    }
}

pub fn scalar_style_from(v: u32) -> ScalarStyle {
    match v {
        0 => ScalarStyle::Any,
        1 => ScalarStyle::Plain,
        2 => ScalarStyle::SingleQuoted,
        3 => ScalarStyle::DoubleQuoted,
        4 => ScalarStyle::Literal,
        5 => ScalarStyle::Folded,
        _ => panic!("unknown C scalar style {v}"),
    }
}

pub fn seq_style_from(v: u32) -> SequenceStyle {
    match v {
        0 => SequenceStyle::Any,
        1 => SequenceStyle::Block,
        2 => SequenceStyle::Flow,
        _ => panic!("unknown C sequence style {v}"),
    }
}

pub fn map_style_from(v: u32) -> MappingStyle {
    match v {
        0 => MappingStyle::Any,
        1 => MappingStyle::Block,
        2 => MappingStyle::Flow,
        _ => panic!("unknown C mapping style {v}"),
    }
}

fn mark_from(m: yaml_mark_t) -> Mark {
    Mark {
        index: m.index,
        line: m.line,
        column: m.column,
    }
}

fn mark_to(m: Mark) -> yaml_mark_t {
    yaml_mark_t {
        index: m.index,
        line: m.line,
        column: m.column,
    }
}

/// # Safety
/// `p` must be null or a NUL-terminated string.
unsafe fn bytes_of(p: *const u8) -> Vec<u8> {
    if p.is_null() {
        Vec::new()
    } else {
        CStr::from_ptr(p as *const c_char).to_bytes().to_vec()
    }
}

fn string_lossy(b: Vec<u8>) -> String {
    match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => {
            INVALID_UTF8_FROM_C.fetch_add(1, Ordering::Relaxed);
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    }
}

/// # Safety
/// `p` must be null or a NUL-terminated string.
unsafe fn string_of(p: *const u8) -> String {
    string_lossy(bytes_of(p))
}

/// # Safety
/// `p` must be null or a NUL-terminated string.
unsafe fn opt_string_of(p: *const u8) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(string_of(p))
    }
}

/// # Safety
/// `p` must be null or a NUL-terminated string.
unsafe fn opt_bytes_of(p: *const u8) -> Option<Vec<u8>> {
    if p.is_null() {
        None
    } else {
        Some(bytes_of(p))
    }
}

/// # Safety
/// `p` must point to `len` readable bytes (or `len` is 0).
unsafe fn value_of(p: *const u8, len: usize) -> String {
    if p.is_null() || len == 0 {
        return String::new();
    }
    string_lossy(std::slice::from_raw_parts(p, len).to_vec())
}

// ---------------------------------------------------------------- C -> Rust

/// # Safety
/// `t` must be a valid token filled in by the C library.
pub unsafe fn token_from_c(t: &yaml_token_t) -> Token {
    let data = match t.type_ {
        0 => TokenData::None,
        1 => TokenData::StreamStart {
            encoding: encoding_from(t.data.stream_start.encoding),
        },
        2 => TokenData::StreamEnd,
        3 => TokenData::VersionDirective {
            major: t.data.version_directive.major,
            minor: t.data.version_directive.minor,
        },
        4 => TokenData::TagDirective {
            handle: string_of(t.data.tag_directive.handle),
            prefix: bytes_of(t.data.tag_directive.prefix),
        },
        5 => TokenData::DocumentStart,
        6 => TokenData::DocumentEnd,
        7 => TokenData::BlockSequenceStart,
        8 => TokenData::BlockMappingStart,
        9 => TokenData::BlockEnd,
        10 => TokenData::FlowSequenceStart,
        11 => TokenData::FlowSequenceEnd,
        12 => TokenData::FlowMappingStart,
        13 => TokenData::FlowMappingEnd,
        14 => TokenData::BlockEntry,
        15 => TokenData::FlowEntry,
        16 => TokenData::Key,
        17 => TokenData::Value,
        18 => TokenData::Alias {
            value: string_of(t.data.alias.value),
        },
        19 => TokenData::Anchor {
            value: string_of(t.data.anchor.value),
        },
        20 => TokenData::Tag {
            handle: string_of(t.data.tag.handle),
            suffix: bytes_of(t.data.tag.suffix),
        },
        21 => TokenData::Scalar {
            value: value_of(t.data.scalar.value, t.data.scalar.length),
            style: scalar_style_from(t.data.scalar.style),
        },
        other => panic!("unknown C token type {other}"),
    };
    Token {
        data,
        start_mark: mark_from(t.start_mark),
        end_mark: mark_from(t.end_mark),
    }
}

/// # Safety
/// `e` must be a valid event filled in by the C library.
pub unsafe fn event_from_c(e: &yaml_event_t) -> Event {
    let data = match e.type_ {
        0 => EventData::None,
        1 => EventData::StreamStart {
            encoding: encoding_from(e.data.stream_start.encoding),
        },
        2 => EventData::StreamEnd,
        3 => {
            let ds = &e.data.document_start;
            let version_directive = if ds.version_directive.is_null() {
                None
            } else {
                let v = *ds.version_directive;
                Some(VersionDirective {
                    major: v.major,
                    minor: v.minor,
                })
            };
            EventData::DocumentStart {
                version_directive,
                tag_directives: tag_directives_from(ds.tag_directives.start, ds.tag_directives.end),
                implicit: ds.implicit != 0,
            }
        }
        4 => EventData::DocumentEnd {
            implicit: e.data.document_end.implicit != 0,
        },
        5 => EventData::Alias {
            anchor: string_of(e.data.alias.anchor),
        },
        6 => {
            let s = &e.data.scalar;
            EventData::Scalar {
                anchor: opt_string_of(s.anchor),
                tag: opt_bytes_of(s.tag),
                value: value_of(s.value, s.length),
                plain_implicit: s.plain_implicit != 0,
                quoted_implicit: s.quoted_implicit != 0,
                style: scalar_style_from(s.style),
            }
        }
        7 => {
            let s = &e.data.sequence_start;
            EventData::SequenceStart {
                anchor: opt_string_of(s.anchor),
                tag: opt_bytes_of(s.tag),
                implicit: s.implicit != 0,
                style: seq_style_from(s.style),
            }
        }
        8 => EventData::SequenceEnd,
        9 => {
            let s = &e.data.mapping_start;
            EventData::MappingStart {
                anchor: opt_string_of(s.anchor),
                tag: opt_bytes_of(s.tag),
                implicit: s.implicit != 0,
                style: map_style_from(s.style),
            }
        }
        10 => EventData::MappingEnd,
        other => panic!("unknown C event type {other}"),
    };
    Event {
        data,
        start_mark: mark_from(e.start_mark),
        end_mark: mark_from(e.end_mark),
    }
}

unsafe fn tag_directives_from(
    start: *mut yaml_tag_directive_t,
    end: *mut yaml_tag_directive_t,
) -> Vec<TagDirective> {
    let mut out = Vec::new();
    if start.is_null() {
        return out;
    }
    let n = end.offset_from(start) as usize;
    for i in 0..n {
        let d = *start.add(i);
        out.push(TagDirective {
            handle: string_of(d.handle),
            prefix: bytes_of(d.prefix),
        });
    }
    out
}

/// # Safety
/// `d` must be a valid document filled in by the C library.
pub unsafe fn document_from_c(d: &yaml_document_t) -> Document {
    let mut nodes = Vec::new();
    if !d.nodes.start.is_null() {
        let n = d.nodes.top.offset_from(d.nodes.start) as usize;
        for i in 0..n {
            let node = &*d.nodes.start.add(i);
            let data = match node.type_ {
                1 => NodeData::Scalar {
                    value: value_of(node.data.scalar.value, node.data.scalar.length),
                    style: scalar_style_from(node.data.scalar.style),
                },
                2 => {
                    let it = &node.data.sequence.items;
                    let cnt = if it.start.is_null() {
                        0
                    } else {
                        it.top.offset_from(it.start) as usize
                    };
                    NodeData::Sequence {
                        items: (0..cnt).map(|k| *it.start.add(k)).collect(),
                        style: seq_style_from(node.data.sequence.style),
                    }
                }
                3 => {
                    let pr = &node.data.mapping.pairs;
                    let cnt = if pr.start.is_null() {
                        0
                    } else {
                        pr.top.offset_from(pr.start) as usize
                    };
                    NodeData::Mapping {
                        pairs: (0..cnt)
                            .map(|k| {
                                let p = *pr.start.add(k);
                                NodePair {
                                    key: p.key,
                                    value: p.value,
                                }
                            })
                            .collect(),
                        style: map_style_from(node.data.mapping.style),
                    }
                }
                other => panic!("unknown C node type {other}"),
            };
            nodes.push(Node {
                tag: bytes_of(node.tag),
                data,
                start_mark: mark_from(node.start_mark),
                end_mark: mark_from(node.end_mark),
            });
        }
    }
    let version_directive = if d.version_directive.is_null() {
        None
    } else {
        let v = *d.version_directive;
        Some(VersionDirective {
            major: v.major,
            minor: v.minor,
        })
    };
    Document {
        nodes,
        version_directive,
        tag_directives: tag_directives_from(d.tag_directives.start, d.tag_directives.end),
        start_implicit: d.start_implicit != 0,
        end_implicit: d.end_implicit != 0,
        start_mark: mark_from(d.start_mark),
        end_mark: mark_from(d.end_mark),
    }
}

// ---------------------------------------------------------------- Rust -> C

fn cstring(b: &[u8]) -> Result<CString, ConstructError> {
    CString::new(b.to_vec()).map_err(|_| ConstructError("interior NUL in a C string"))
}

fn opt_cstring(b: &Option<Vec<u8>>) -> Result<Option<CString>, ConstructError> {
    b.as_deref().map(cstring).transpose()
}

fn opt_ptr(c: &Option<CString>) -> *const u8 {
    c.as_ref()
        .map_or(std::ptr::null(), |c| c.as_ptr().cast::<u8>())
}

/// Owns the C strings and arrays behind a `yaml_tag_directive_t` array while a C constructor copies them.
struct DirectiveArray {
    _strings: Vec<(CString, CString)>,
    array: Vec<yaml_tag_directive_t>,
}

fn directive_array(dirs: &[TagDirective]) -> Result<DirectiveArray, ConstructError> {
    let mut strings = Vec::new();
    for d in dirs {
        strings.push((cstring(d.handle.as_bytes())?, cstring(&d.prefix)?));
    }
    let array = strings
        .iter()
        .map(|(h, p)| yaml_tag_directive_t {
            handle: h.as_ptr() as *mut u8,
            prefix: p.as_ptr() as *mut u8,
        })
        .collect();
    Ok(DirectiveArray {
        _strings: strings,
        array,
    })
}

fn ok(r: i32, what: &'static str) -> Result<(), ConstructError> {
    if r == 0 {
        Err(ConstructError(what))
    } else {
        Ok(())
    }
}

fn zeroed_event() -> yaml_event_t {
    // SAFETY: an all-zero event (type NO_EVENT, null pointers) is the C's own "empty" event.
    unsafe { std::mem::zeroed() }
}

/// Builds a C event with the C library's constructors. The caller owns the result: pass it to
/// `c_yaml_emitter_emit` (which takes ownership) or delete it with `c_yaml_event_delete`.
/// Start/end marks are copied in afterwards (the C constructors zero them; the emitter ignores them).
pub fn event_to_c(ev: &Event) -> Result<yaml_event_t, ConstructError> {
    let mut e = zeroed_event();
    // SAFETY: all pointers passed are valid for the duration of each call; the C constructors copy the strings.
    unsafe {
        match &ev.data {
            EventData::None => {
                // YAML_NO_EVENT: nothing to initialise.
            }
            EventData::StreamStart { encoding } => ok(
                c_yaml_stream_start_event_initialize(&mut e, *encoding as u32),
                "stream start",
            )?,
            EventData::StreamEnd => ok(c_yaml_stream_end_event_initialize(&mut e), "stream end")?,
            EventData::DocumentStart {
                version_directive,
                tag_directives,
                implicit,
            } => {
                let mut vd = version_directive.map(|v| yaml_version_directive_t {
                    major: v.major,
                    minor: v.minor,
                });
                let vd_ptr = vd.as_mut().map_or(std::ptr::null_mut(), |v| v as *mut _);
                let mut arr = directive_array(tag_directives)?;
                let (s, en) = if arr.array.is_empty() {
                    (std::ptr::null_mut(), std::ptr::null_mut())
                } else {
                    let s = arr.array.as_mut_ptr();
                    (s, s.add(arr.array.len()))
                };
                ok(
                    c_yaml_document_start_event_initialize(&mut e, vd_ptr, s, en, *implicit as i32),
                    "document start",
                )?
            }
            EventData::DocumentEnd { implicit } => ok(
                c_yaml_document_end_event_initialize(&mut e, *implicit as i32),
                "document end",
            )?,
            EventData::Alias { anchor } => {
                let a = cstring(anchor.as_bytes())?;
                ok(
                    c_yaml_alias_event_initialize(&mut e, a.as_ptr().cast::<u8>()),
                    "alias",
                )?
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                quoted_implicit,
                style,
            } => {
                let a = opt_cstring(&anchor.as_ref().map(|s| s.as_bytes().to_vec()))?;
                let t = opt_cstring(tag)?;
                ok(
                    c_yaml_scalar_event_initialize(
                        &mut e,
                        opt_ptr(&a),
                        opt_ptr(&t),
                        value.as_ptr(),
                        value.len() as i32,
                        *plain_implicit as i32,
                        *quoted_implicit as i32,
                        *style as u32,
                    ),
                    "scalar",
                )?
            }
            EventData::SequenceStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                let a = opt_cstring(&anchor.as_ref().map(|s| s.as_bytes().to_vec()))?;
                let t = opt_cstring(tag)?;
                ok(
                    c_yaml_sequence_start_event_initialize(
                        &mut e,
                        opt_ptr(&a),
                        opt_ptr(&t),
                        *implicit as i32,
                        *style as u32,
                    ),
                    "sequence start",
                )?
            }
            EventData::SequenceEnd => {
                ok(c_yaml_sequence_end_event_initialize(&mut e), "sequence end")?
            }
            EventData::MappingStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                let a = opt_cstring(&anchor.as_ref().map(|s| s.as_bytes().to_vec()))?;
                let t = opt_cstring(tag)?;
                ok(
                    c_yaml_mapping_start_event_initialize(
                        &mut e,
                        opt_ptr(&a),
                        opt_ptr(&t),
                        *implicit as i32,
                        *style as u32,
                    ),
                    "mapping start",
                )?
            }
            EventData::MappingEnd => {
                ok(c_yaml_mapping_end_event_initialize(&mut e), "mapping end")?
            }
        }
    }
    e.start_mark = mark_to(ev.start_mark);
    e.end_mark = mark_to(ev.end_mark);
    Ok(e)
}

/// Builds a C document with the C's own `yaml_document_initialize` / `add_*` / `append_*`. Indices that do not name
/// an existing node (the C asserts on them) are a [`ConstructError`]. The caller owns the result (pass it to
/// `c_yaml_emitter_dump`, which takes ownership, or `c_yaml_document_delete` it).
pub fn document_to_c(doc: &Document) -> Result<yaml_document_t, ConstructError> {
    // SAFETY: zeroed document is initialised by the C function below.
    let mut d: yaml_document_t = unsafe { std::mem::zeroed() };
    let mut vd = doc.version_directive.map(|v| yaml_version_directive_t {
        major: v.major,
        minor: v.minor,
    });
    let vd_ptr = vd.as_mut().map_or(std::ptr::null_mut(), |v| v as *mut _);
    let mut arr = directive_array(&doc.tag_directives)?;
    let (s, en) = if arr.array.is_empty() {
        (std::ptr::null_mut(), std::ptr::null_mut())
    } else {
        let s = arr.array.as_mut_ptr();
        // SAFETY: one past the end of the array.
        (s, unsafe { s.add(arr.array.len()) })
    };
    // SAFETY: valid pointers; the C copies the directives.
    ok(
        unsafe {
            c_yaml_document_initialize(
                &mut d,
                vd_ptr,
                s,
                en,
                doc.start_implicit as i32,
                doc.end_implicit as i32,
            )
        },
        "document initialize",
    )?;
    let fail = |d: &mut yaml_document_t, what| {
        // SAFETY: d was initialised above.
        unsafe { c_yaml_document_delete(d) };
        Err(ConstructError(what))
    };
    let n = doc.nodes.len() as i32;
    for (i, node) in doc.nodes.iter().enumerate() {
        let tag = match cstring(&node.tag) {
            Ok(t) => t,
            Err(e) => return fail(&mut d, e.0),
        };
        // SAFETY: valid pointers, the C copies.
        let idx = unsafe {
            match &node.data {
                NodeData::Scalar { value, style } => c_yaml_document_add_scalar(
                    &mut d,
                    tag.as_ptr().cast::<u8>(),
                    value.as_ptr(),
                    value.len() as i32,
                    *style as u32,
                ),
                NodeData::Sequence { style, .. } => {
                    c_yaml_document_add_sequence(&mut d, tag.as_ptr().cast::<u8>(), *style as u32)
                }
                NodeData::Mapping { style, .. } => {
                    c_yaml_document_add_mapping(&mut d, tag.as_ptr().cast::<u8>(), *style as u32)
                }
            }
        };
        if idx != i as i32 + 1 {
            return fail(&mut d, "document add node");
        }
    }
    for (i, node) in doc.nodes.iter().enumerate() {
        let me = i as i32 + 1;
        match &node.data {
            NodeData::Scalar { .. } => {}
            NodeData::Sequence { items, .. } => {
                for &it in items {
                    if it < 1 || it > n {
                        return fail(&mut d, "sequence item index out of range");
                    }
                    // SAFETY: indices validated.
                    if unsafe { c_yaml_document_append_sequence_item(&mut d, me, it) } == 0 {
                        return fail(&mut d, "append sequence item");
                    }
                }
            }
            NodeData::Mapping { pairs, .. } => {
                for p in pairs {
                    if p.key < 1 || p.key > n || p.value < 1 || p.value > n {
                        return fail(&mut d, "mapping pair index out of range");
                    }
                    // SAFETY: indices validated.
                    if unsafe { c_yaml_document_append_mapping_pair(&mut d, me, p.key, p.value) }
                        == 0
                    {
                        return fail(&mut d, "append mapping pair");
                    }
                }
            }
        }
    }
    d.start_mark = mark_to(doc.start_mark);
    d.end_mark = mark_to(doc.end_mark);
    for (i, node) in doc.nodes.iter().enumerate() {
        // SAFETY: i < number of nodes added.
        unsafe {
            let cn = &mut *d.nodes.start.add(i);
            cn.start_mark = mark_to(node.start_mark);
            cn.end_mark = mark_to(node.end_mark);
        }
    }
    Ok(d)
}

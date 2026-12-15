//! The document API, implemented directly on the C layout (C programs read `nodes.start/top` and the
//! `items`/`pairs` arrays themselves), and the conversions to and from `yaml::Document`. C: src/api.c, src/loader.c,
//! src/dumper.c.

use crate::event::*;
use crate::memory::*;
use crate::structs::*;
use crate::util::*;
use libc::{c_int, c_void};
use std::ptr;

/// C: `yaml_document_initialize`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_initialize(
    document: *mut yaml_document_t,
    version_directive: *mut yaml_version_directive_t,
    tag_directives_start: *mut yaml_tag_directive_t,
    tag_directives_end: *mut yaml_tag_directive_t,
    start_implicit: c_int,
    end_implicit: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() || (tag_directives_start.is_null() != tag_directives_end.is_null()) {
            return 0;
        }
        // SAFETY: the directive range is valid by the C contract; the copies are fresh allocations.
        unsafe {
            let Some(dirs) = copy_tag_directives(tag_directives_start, tag_directives_end) else {
                return 0;
            };
            let mut d: yaml_document_t = std::mem::zeroed();
            d.nodes.init();
            d.version_directive = copy_version_directive(version_directive);
            d.tag_directives = dirs;
            d.start_implicit = start_implicit;
            d.end_implicit = end_implicit;
            document.write(d);
        }
        1
    })
}

/// C: `yaml_document_delete`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_delete(document: *mut yaml_document_t) {
    guard((), || {
        if document.is_null() {
            return;
        }
        // SAFETY: `document` is a valid document built by this library (or zeroed).
        unsafe {
            let doc = &mut *document;
            if !doc.nodes.start.is_null() {
                let mut p = doc.nodes.start;
                while p < doc.nodes.top {
                    free_node(&mut *p);
                    p = p.add(1);
                }
            }
            doc.nodes.delete();
            yaml_free(doc.version_directive as *mut c_void);
            free_tag_directives(doc.tag_directives.start, doc.tag_directives.end);
            ptr::write_bytes(document, 0, 1);
        }
    })
}

unsafe fn free_node(node: &mut yaml_node_t) {
    // SAFETY: the node's pointers came from this library (or are NULL).
    unsafe {
        yaml_free(node.tag as *mut c_void);
        match node.r#type {
            YAML_SCALAR_NODE => yaml_free(node.data.scalar.value as *mut c_void),
            YAML_SEQUENCE_NODE => node.data.sequence.items.delete(),
            YAML_MAPPING_NODE => node.data.mapping.pairs.delete(),
            _ => {}
        }
    }
}

/// C: `yaml_document_get_node`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_get_node(
    document: *mut yaml_document_t,
    index: c_int,
) -> *mut yaml_node_t {
    guard(ptr::null_mut(), || {
        if document.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: `document` is a valid document.
        unsafe {
            let d = &*document;
            if index > 0 && !d.nodes.start.is_null() && (index as usize) <= d.nodes.len() {
                d.nodes.start.add(index as usize - 1)
            } else {
                ptr::null_mut()
            }
        }
    })
}

/// C: `yaml_document_get_root_node`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_get_root_node(
    document: *mut yaml_document_t,
) -> *mut yaml_node_t {
    guard(ptr::null_mut(), || {
        if document.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: `document` is a valid document.
        unsafe {
            let d = &*document;
            if d.nodes.top != d.nodes.start {
                d.nodes.start
            } else {
                ptr::null_mut()
            }
        }
    })
}

/// The tag copy shared by the three `add_*` functions: the default when NULL, then the C UTF-8 check.
unsafe fn tag_copy(tag: *const yaml_char_t, default: &str) -> Option<*mut yaml_char_t> {
    // SAFETY: `tag` is NUL-terminated by the C contract.
    unsafe {
        let b: &[u8] = if tag.is_null() {
            default.as_bytes()
        } else {
            cstr_bytes(tag)
        };
        if check_utf8(b) {
            Some(dup_bytes(b))
        } else {
            None
        }
    }
}

unsafe fn push_node(document: *mut yaml_document_t, node: yaml_node_t) -> c_int {
    // SAFETY: `document` is a valid initialised document.
    unsafe {
        let d = &mut *document;
        if d.nodes.start.is_null() || !d.nodes.push(node) {
            return 0;
        }
        d.nodes.len() as c_int
    }
}

fn zero_node() -> yaml_node_t {
    // SAFETY: an all-zero node (type NO_NODE) is valid: integers and NULL pointers only.
    unsafe { std::mem::zeroed() }
}

/// C: `yaml_document_add_scalar`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_add_scalar(
    document: *mut yaml_document_t,
    tag: *const yaml_char_t,
    value: *const yaml_char_t,
    length: c_int,
    style: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() || value.is_null() {
            return 0;
        }
        // SAFETY: `value` has `length` bytes (or is NUL-terminated for a negative length).
        unsafe {
            let len = if length < 0 {
                libc::strlen(value as *const libc::c_char)
            } else {
                length as usize
            };
            let bytes = raw_bytes(value, len);
            if std::str::from_utf8(bytes).is_err() {
                return 0;
            }
            let Some(tag_copy) = tag_copy(tag, crate::DEFAULT_SCALAR_TAG) else {
                return 0;
            };
            let mut node = zero_node();
            node.r#type = YAML_SCALAR_NODE;
            node.tag = tag_copy;
            node.data.scalar = NodeScalar {
                value: dup_bytes(bytes),
                length: len,
                style,
            };
            let r = push_node(document, node);
            if r == 0 {
                yaml_free(tag_copy as *mut c_void);
                yaml_free(node.data.scalar.value as *mut c_void);
            }
            r
        }
    })
}

/// C: `yaml_document_add_sequence`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_add_sequence(
    document: *mut yaml_document_t,
    tag: *const yaml_char_t,
    style: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() {
            return 0;
        }
        // SAFETY: fresh allocations; `document` is valid.
        unsafe {
            let Some(tag_copy) = tag_copy(tag, crate::DEFAULT_SEQUENCE_TAG) else {
                return 0;
            };
            let mut node = zero_node();
            node.r#type = YAML_SEQUENCE_NODE;
            node.tag = tag_copy;
            let mut items = Stack3::<c_int> {
                start: ptr::null_mut(),
                end: ptr::null_mut(),
                top: ptr::null_mut(),
            };
            items.init();
            node.data.sequence = NodeSequence { items, style };
            let r = push_node(document, node);
            if r == 0 {
                items.delete();
                yaml_free(tag_copy as *mut c_void);
            }
            r
        }
    })
}

/// C: `yaml_document_add_mapping`.
#[no_mangle]
pub unsafe extern "C" fn yaml_document_add_mapping(
    document: *mut yaml_document_t,
    tag: *const yaml_char_t,
    style: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() {
            return 0;
        }
        // SAFETY: fresh allocations; `document` is valid.
        unsafe {
            let Some(tag_copy) = tag_copy(tag, crate::DEFAULT_MAPPING_TAG) else {
                return 0;
            };
            let mut node = zero_node();
            node.r#type = YAML_MAPPING_NODE;
            node.tag = tag_copy;
            let mut pairs = Stack3::<yaml_node_pair_t> {
                start: ptr::null_mut(),
                end: ptr::null_mut(),
                top: ptr::null_mut(),
            };
            pairs.init();
            node.data.mapping = NodeMapping { pairs, style };
            let r = push_node(document, node);
            if r == 0 {
                pairs.delete();
                yaml_free(tag_copy as *mut c_void);
            }
            r
        }
    })
}

unsafe fn valid_id(d: &yaml_document_t, id: c_int) -> bool {
    // SAFETY: nodes.start/top describe one array (or are both NULL).
    id > 0 && !d.nodes.start.is_null() && (id as usize) <= unsafe { d.nodes.len() }
}

/// C: `yaml_document_append_sequence_item`. (The C asserts on invalid ids; this returns 0.)
#[no_mangle]
pub unsafe extern "C" fn yaml_document_append_sequence_item(
    document: *mut yaml_document_t,
    sequence: c_int,
    item: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() {
            return 0;
        }
        // SAFETY: ids are validated against the node array before indexing.
        unsafe {
            let d = &mut *document;
            if !valid_id(d, sequence) || !valid_id(d, item) {
                return 0;
            }
            let node = &mut *d.nodes.start.add(sequence as usize - 1);
            if node.r#type != YAML_SEQUENCE_NODE {
                return 0;
            }
            node.data.sequence.items.push(item) as c_int
        }
    })
}

/// C: `yaml_document_append_mapping_pair`. (The C asserts on invalid ids; this returns 0.)
#[no_mangle]
pub unsafe extern "C" fn yaml_document_append_mapping_pair(
    document: *mut yaml_document_t,
    mapping: c_int,
    key: c_int,
    value: c_int,
) -> c_int {
    guard(0, || {
        if document.is_null() {
            return 0;
        }
        // SAFETY: ids are validated against the node array before indexing.
        unsafe {
            let d = &mut *document;
            if !valid_id(d, mapping) || !valid_id(d, key) || !valid_id(d, value) {
                return 0;
            }
            let node = &mut *d.nodes.start.add(mapping as usize - 1);
            if node.r#type != YAML_MAPPING_NODE {
                return 0;
            }
            node.data
                .mapping
                .pairs
                .push(yaml_node_pair_t { key, value }) as c_int
        }
    })
}

// ---- conversions ----------------------------------------------------------------------------------------------

/// Rust document -> C layout (what `yaml_parser_load` hands out). `out` is overwritten.
pub(crate) unsafe fn document_to_c(doc: &yaml::Document, out: *mut yaml_document_t) {
    // SAFETY: fresh allocations; plain stores.
    unsafe {
        let mut d: yaml_document_t = std::mem::zeroed();
        d.nodes.init_with_capacity(doc.nodes.len().max(16));
        for n in &doc.nodes {
            let mut node = zero_node();
            node.tag = dup_bytes(&n.tag);
            node.start_mark = mark_to_c(n.start_mark);
            node.end_mark = mark_to_c(n.end_mark);
            match &n.data {
                yaml::NodeData::Scalar { value, style } => {
                    node.r#type = YAML_SCALAR_NODE;
                    node.data.scalar = NodeScalar {
                        value: dup_bytes(value.as_bytes()),
                        length: value.len(),
                        style: *style as c_int,
                    };
                }
                yaml::NodeData::Sequence { items, style } => {
                    node.r#type = YAML_SEQUENCE_NODE;
                    let mut s = Stack3::<c_int> {
                        start: ptr::null_mut(),
                        end: ptr::null_mut(),
                        top: ptr::null_mut(),
                    };
                    s.init_with_capacity(items.len().max(16));
                    for &i in items {
                        s.push(i);
                    }
                    node.data.sequence = NodeSequence {
                        items: s,
                        style: *style as c_int,
                    };
                }
                yaml::NodeData::Mapping { pairs, style } => {
                    node.r#type = YAML_MAPPING_NODE;
                    let mut s = Stack3::<yaml_node_pair_t> {
                        start: ptr::null_mut(),
                        end: ptr::null_mut(),
                        top: ptr::null_mut(),
                    };
                    s.init_with_capacity(pairs.len().max(16));
                    for p in pairs {
                        s.push(yaml_node_pair_t {
                            key: p.key,
                            value: p.value,
                        });
                    }
                    node.data.mapping = NodeMapping {
                        pairs: s,
                        style: *style as c_int,
                    };
                }
            }
            d.nodes.push(node);
        }
        d.version_directive = match &doc.version_directive {
            Some(v) => {
                let p = alloc_array::<yaml_version_directive_t>(1);
                p.write(yaml_version_directive_t {
                    major: v.major,
                    minor: v.minor,
                });
                p
            }
            None => ptr::null_mut(),
        };
        d.tag_directives = tag_directives_to_c(&doc.tag_directives);
        d.start_implicit = doc.start_implicit as c_int;
        d.end_implicit = doc.end_implicit as c_int;
        d.start_mark = mark_to_c(doc.start_mark);
        d.end_mark = mark_to_c(doc.end_mark);
        out.write(d);
    }
}

/// C layout -> Rust document (copies; the C document is left untouched). `None` when a scalar value or tag
/// directive handle is not valid UTF-8, a node has an unknown type, or an item index is out of range.
pub(crate) unsafe fn document_from_c(d: *const yaml_document_t) -> Option<yaml::Document> {
    // SAFETY: `d` is a valid document; node arrays are read only within start..top.
    unsafe {
        let d = &*d;
        let mut nodes = Vec::new();
        if !d.nodes.start.is_null() {
            let mut p = d.nodes.start as *const yaml_node_t;
            while p < d.nodes.top as *const yaml_node_t {
                let n = &*p;
                let tag = if n.tag.is_null() {
                    Vec::new()
                } else {
                    cstr_bytes(n.tag).to_vec()
                };
                let data = match n.r#type {
                    YAML_SCALAR_NODE => {
                        let s = n.data.scalar;
                        yaml::NodeData::Scalar {
                            value: to_string(raw_bytes(s.value, s.length))?,
                            style: scalar_style_from_c(s.style),
                        }
                    }
                    YAML_SEQUENCE_NODE => {
                        let s = n.data.sequence;
                        let items = if s.items.start.is_null() {
                            Vec::new()
                        } else {
                            std::slice::from_raw_parts(s.items.start, s.items.len()).to_vec()
                        };
                        yaml::NodeData::Sequence {
                            items,
                            style: sequence_style_from_c(s.style),
                        }
                    }
                    YAML_MAPPING_NODE => {
                        let s = n.data.mapping;
                        let pairs = if s.pairs.start.is_null() {
                            Vec::new()
                        } else {
                            std::slice::from_raw_parts(s.pairs.start, s.pairs.len())
                                .iter()
                                .map(|p| yaml::NodePair {
                                    key: p.key,
                                    value: p.value,
                                })
                                .collect()
                        };
                        yaml::NodeData::Mapping {
                            pairs,
                            style: mapping_style_from_c(s.style),
                        }
                    }
                    _ => return None,
                };
                nodes.push(yaml::Node {
                    tag,
                    data,
                    start_mark: mark_from_c(n.start_mark),
                    end_mark: mark_from_c(n.end_mark),
                });
                p = p.add(1);
            }
        }
        // Every item/key/value must name an existing node (the C dumper would read out of bounds otherwise).
        let n = nodes.len() as i32;
        let in_range = |i: i32| i > 0 && i <= n;
        for node in &nodes {
            let ok = match &node.data {
                yaml::NodeData::Scalar { .. } => true,
                yaml::NodeData::Sequence { items, .. } => items.iter().all(|&i| in_range(i)),
                yaml::NodeData::Mapping { pairs, .. } => {
                    pairs.iter().all(|p| in_range(p.key) && in_range(p.value))
                }
            };
            if !ok {
                return None;
            }
        }
        let version_directive = if d.version_directive.is_null() {
            None
        } else {
            Some(yaml::VersionDirective {
                major: (*d.version_directive).major,
                minor: (*d.version_directive).minor,
            })
        };
        Some(yaml::Document {
            nodes,
            version_directive,
            tag_directives: tag_directives_from_c(d.tag_directives.start, d.tag_directives.end)?,
            start_implicit: d.start_implicit != 0,
            end_implicit: d.end_implicit != 0,
            start_mark: mark_from_c(d.start_mark),
            end_mark: mark_from_c(d.end_mark),
        })
    }
}

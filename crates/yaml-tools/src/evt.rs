//! Event and document constructors with the checks of the C `yaml_*_initialize` functions (src/api.c): a
//! `Some(..)` is the C "return 1", `None` the C "return 0" (invalid UTF-8; memory errors cannot happen here).
//!
//! Strings given by C pointer are NUL-terminated: anchors, tags and directive strings are cut at the first NUL
//! (`strlen`/`yaml_strdup`), scalar values keep the explicit length the caller computed.

use crate::cutil::{check_utf8, cstr, to_string};
use yaml::*;

fn opt_anchor(a: Option<&[u8]>) -> Result<Option<String>, ()> {
    match a {
        None => Ok(None),
        Some(a) => {
            let a = cstr(a);
            if check_utf8(a) {
                Ok(Some(to_string(a)))
            } else {
                Err(())
            }
        }
    }
}

fn opt_tag(t: Option<&[u8]>) -> Result<Option<Vec<u8>>, ()> {
    match t {
        None => Ok(None),
        Some(t) => {
            let t = cstr(t);
            if check_utf8(t) {
                Ok(Some(t.to_vec()))
            } else {
                Err(())
            }
        }
    }
}

/// `yaml_stream_start_event_initialize`.
pub fn stream_start(encoding: Encoding) -> Option<Event> {
    Some(Event {
        data: EventData::StreamStart { encoding },
        ..Event::default()
    })
}

/// `yaml_stream_end_event_initialize`.
pub fn stream_end() -> Option<Event> {
    Some(Event {
        data: EventData::StreamEnd,
        ..Event::default()
    })
}

/// Checks the tag directives like `yaml_document_start_event_initialize` / `yaml_document_initialize`, returning
/// the NUL-cut copies.
pub fn copy_tag_directives(tags: &[TagDirective]) -> Option<Vec<TagDirective>> {
    let mut out = Vec::with_capacity(tags.len());
    for t in tags {
        let h = cstr(t.handle.as_bytes());
        let p = cstr(&t.prefix);
        if !check_utf8(h) || !check_utf8(p) {
            return None;
        }
        out.push(TagDirective {
            handle: to_string(h),
            prefix: p.to_vec(),
        });
    }
    Some(out)
}

/// `yaml_document_start_event_initialize`.
pub fn document_start(
    version: Option<VersionDirective>,
    tags: &[TagDirective],
    implicit: bool,
) -> Option<Event> {
    let tag_directives = copy_tag_directives(tags)?;
    Some(Event {
        data: EventData::DocumentStart {
            version_directive: version,
            tag_directives,
            implicit,
        },
        ..Event::default()
    })
}

/// `yaml_document_end_event_initialize`.
pub fn document_end(implicit: bool) -> Option<Event> {
    Some(Event {
        data: EventData::DocumentEnd { implicit },
        ..Event::default()
    })
}

/// `yaml_alias_event_initialize` (the anchor must not be NULL).
pub fn alias(anchor: &[u8]) -> Option<Event> {
    let a = cstr(anchor);
    if !check_utf8(a) {
        return None;
    }
    Some(Event {
        data: EventData::Alias {
            anchor: to_string(a),
        },
        ..Event::default()
    })
}

/// `yaml_scalar_event_initialize` with the value already cut to its length.
pub fn scalar(
    anchor: Option<&[u8]>,
    tag: Option<&[u8]>,
    value: &[u8],
    plain_implicit: bool,
    quoted_implicit: bool,
    style: ScalarStyle,
) -> Option<Event> {
    let anchor = opt_anchor(anchor).ok()?;
    let tag = opt_tag(tag).ok()?;
    if !check_utf8(value) {
        return None;
    }
    Some(Event {
        data: EventData::Scalar {
            anchor,
            tag,
            value: to_string(value),
            plain_implicit,
            quoted_implicit,
            style,
        },
        ..Event::default()
    })
}

/// `yaml_scalar_event_initialize` with `length = -1`: the value is a C string.
pub fn scalar_c(
    anchor: Option<&[u8]>,
    tag: Option<&[u8]>,
    value: &[u8],
    plain_implicit: bool,
    quoted_implicit: bool,
    style: ScalarStyle,
) -> Option<Event> {
    scalar(
        anchor,
        tag,
        cstr(value),
        plain_implicit,
        quoted_implicit,
        style,
    )
}

/// `yaml_sequence_start_event_initialize`.
pub fn sequence_start(
    anchor: Option<&[u8]>,
    tag: Option<&[u8]>,
    implicit: bool,
    style: SequenceStyle,
) -> Option<Event> {
    let anchor = opt_anchor(anchor).ok()?;
    let tag = opt_tag(tag).ok()?;
    Some(Event {
        data: EventData::SequenceStart {
            anchor,
            tag,
            implicit,
            style,
        },
        ..Event::default()
    })
}

/// `yaml_sequence_end_event_initialize`.
pub fn sequence_end() -> Option<Event> {
    Some(Event {
        data: EventData::SequenceEnd,
        ..Event::default()
    })
}

/// `yaml_mapping_start_event_initialize`.
pub fn mapping_start(
    anchor: Option<&[u8]>,
    tag: Option<&[u8]>,
    implicit: bool,
    style: MappingStyle,
) -> Option<Event> {
    let anchor = opt_anchor(anchor).ok()?;
    let tag = opt_tag(tag).ok()?;
    Some(Event {
        data: EventData::MappingStart {
            anchor,
            tag,
            implicit,
            style,
        },
        ..Event::default()
    })
}

/// `yaml_mapping_end_event_initialize`.
pub fn mapping_end() -> Option<Event> {
    Some(Event {
        data: EventData::MappingEnd,
        ..Event::default()
    })
}

/// `yaml_document_initialize`.
pub fn document_new(
    version: Option<VersionDirective>,
    tags: &[TagDirective],
    start_implicit: bool,
    end_implicit: bool,
) -> Option<Document> {
    let tag_directives = copy_tag_directives(tags)?;
    Some(Document {
        nodes: Vec::new(),
        version_directive: version,
        tag_directives,
        start_implicit,
        end_implicit,
        start_mark: Mark::default(),
        end_mark: Mark::default(),
    })
}

fn push_node(doc: &mut Document, node: Node) -> NodeItem {
    doc.nodes.push(node);
    doc.nodes.len() as NodeItem
}

/// `yaml_document_add_scalar` with the value already cut to its length; `None` is the C "return 0".
pub fn doc_add_scalar(
    doc: &mut Document,
    tag: Option<&[u8]>,
    value: &[u8],
    style: ScalarStyle,
) -> Option<NodeItem> {
    let tag = cstr(tag.unwrap_or(DEFAULT_SCALAR_TAG.as_bytes()));
    if !check_utf8(tag) || !check_utf8(value) {
        return None;
    }
    Some(push_node(
        doc,
        Node {
            tag: tag.to_vec(),
            data: NodeData::Scalar {
                value: to_string(value),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        },
    ))
}

/// `yaml_document_add_scalar` with `length = -1`.
pub fn doc_add_scalar_c(
    doc: &mut Document,
    tag: Option<&[u8]>,
    value: &[u8],
    style: ScalarStyle,
) -> Option<NodeItem> {
    doc_add_scalar(doc, tag, cstr(value), style)
}

/// `yaml_document_add_sequence`.
pub fn doc_add_sequence(
    doc: &mut Document,
    tag: Option<&[u8]>,
    style: SequenceStyle,
) -> Option<NodeItem> {
    let tag = cstr(tag.unwrap_or(DEFAULT_SEQUENCE_TAG.as_bytes()));
    if !check_utf8(tag) {
        return None;
    }
    Some(push_node(
        doc,
        Node {
            tag: tag.to_vec(),
            data: NodeData::Sequence {
                items: Vec::new(),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        },
    ))
}

/// `yaml_document_add_mapping`.
pub fn doc_add_mapping(
    doc: &mut Document,
    tag: Option<&[u8]>,
    style: MappingStyle,
) -> Option<NodeItem> {
    let tag = cstr(tag.unwrap_or(DEFAULT_MAPPING_TAG.as_bytes()));
    if !check_utf8(tag) {
        return None;
    }
    Some(push_node(
        doc,
        Node {
            tag: tag.to_vec(),
            data: NodeData::Mapping {
                pairs: Vec::new(),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        },
    ))
}

//! tests/example-deconstructor-alt.c
//!
//! Quirk kept: the scalar-event "implicit" mapping is added under the key `version`.
use super::example_common::{options, Stdout};
use crate::cstdio;
use crate::cutil::file_input;
use crate::evt;
use crate::report::{self, Flavor};
use yaml::*;

const INT: &[u8] = b"tag:yaml.org,2002:int";
const BOOL: &[u8] = b"tag:yaml.org,2002:bool";

enum Fail {
    Parser,
    Emitter,
    Document,
}

type R = Result<(), Fail>;

fn id(n: Option<NodeItem>) -> Result<NodeItem, Fail> {
    n.ok_or(Fail::Document)
}

fn pair(doc: &mut Document, map: NodeItem, key: NodeItem, value: NodeItem) -> R {
    if doc.append_mapping_pair(map, key, value) {
        Ok(())
    } else {
        Err(Fail::Document)
    }
}

/// `'key': 'value'` with plain scalars, length -1.
fn kv(doc: &mut Document, map: NodeItem, key: &str, value: &str) -> R {
    let k = id(evt::doc_add_scalar_c(
        doc,
        None,
        key.as_bytes(),
        ScalarStyle::Plain,
    ))?;
    let v = id(evt::doc_add_scalar_c(
        doc,
        None,
        value.as_bytes(),
        ScalarStyle::Plain,
    ))?;
    pair(doc, map, k, v)
}

/// `'key': value` with a tagged plain scalar.
fn kv_tag(doc: &mut Document, map: NodeItem, key: &str, tag: &[u8], value: &str) -> R {
    let k = id(evt::doc_add_scalar_c(
        doc,
        None,
        key.as_bytes(),
        ScalarStyle::Plain,
    ))?;
    let v = id(evt::doc_add_scalar_c(
        doc,
        Some(tag),
        value.as_bytes(),
        ScalarStyle::Plain,
    ))?;
    pair(doc, map, k, v)
}

/// `'key': "value"` with a double-quoted scalar, length -1.
fn kv_dq(doc: &mut Document, map: NodeItem, key: &str, value: &[u8]) -> R {
    let k = id(evt::doc_add_scalar_c(
        doc,
        None,
        key.as_bytes(),
        ScalarStyle::Plain,
    ))?;
    let v = id(evt::doc_add_scalar_c(
        doc,
        None,
        value,
        ScalarStyle::DoubleQuoted,
    ))?;
    pair(doc, map, k, v)
}

fn kv_bool(doc: &mut Document, map: NodeItem, key: &str, v: bool) -> R {
    kv_tag(doc, map, key, BOOL, if v { "true" } else { "false" })
}

fn collection_props(
    doc: &mut Document,
    props: NodeItem,
    anchor: &Option<String>,
    tag: &Option<Vec<u8>>,
    implicit: bool,
) -> R {
    if let Some(a) = anchor {
        kv_dq(doc, props, "anchor", a.as_bytes())?;
    }
    if let Some(t) = tag {
        kv_dq(doc, props, "tag", t)?;
    }
    kv_bool(doc, props, "implicit", implicit)
}

fn body(parser: &mut Parser, emitter: &mut Emitter) -> Result<(), Fail> {
    emitter.open().map_err(|_| Fail::Emitter)?;
    let mut doc = evt::document_new(None, &[], false, false).ok_or(Fail::Document)?;
    let root = id(evt::doc_add_sequence(&mut doc, None, SequenceStyle::Block))?;

    let mut done = false;
    while !done {
        let input = parser.parse().map_err(|_| Fail::Parser)?;
        if matches!(input.data, EventData::StreamEnd) {
            done = true;
        }
        let props = id(evt::doc_add_mapping(&mut doc, None, MappingStyle::Block))?;
        if !doc.append_sequence_item(root, props) {
            return Err(Fail::Document);
        }
        let d = &mut doc;
        match &input.data {
            EventData::StreamStart { encoding } => {
                kv(d, props, "type", "STREAM-START")?;
                if *encoding != Encoding::Any {
                    kv(
                        d,
                        props,
                        "encoding",
                        match encoding {
                            Encoding::Utf8 => "utf-8",
                            Encoding::Utf16Le => "utf-16-le",
                            Encoding::Utf16Be => "utf-16-be",
                            Encoding::Any => "unknown",
                        },
                    )?;
                }
            }
            EventData::StreamEnd => kv(d, props, "type", "STREAM-END")?,
            EventData::DocumentStart {
                version_directive,
                tag_directives,
                implicit,
            } => {
                kv(d, props, "type", "DOCUMENT-START")?;
                if let Some(v) = version_directive {
                    let key = id(evt::doc_add_scalar_c(
                        d,
                        None,
                        b"version",
                        ScalarStyle::Plain,
                    ))?;
                    let map = id(evt::doc_add_mapping(d, None, MappingStyle::Flow))?;
                    pair(d, props, key, map)?;
                    kv_tag(d, map, "major", INT, &v.major.to_string())?;
                    kv_tag(d, map, "minor", INT, &v.minor.to_string())?;
                }
                if !tag_directives.is_empty() {
                    let key = id(evt::doc_add_scalar_c(d, None, b"tags", ScalarStyle::Plain))?;
                    let seq = id(evt::doc_add_sequence(d, None, SequenceStyle::Block))?;
                    pair(d, props, key, seq)?;
                    for tag in tag_directives {
                        let map = id(evt::doc_add_mapping(d, None, MappingStyle::Flow))?;
                        if !d.append_sequence_item(seq, map) {
                            return Err(Fail::Document);
                        }
                        kv_dq(d, map, "handle", tag.handle.as_bytes())?;
                        kv_dq(d, map, "prefix", &tag.prefix)?;
                    }
                }
                kv_bool(d, props, "implicit", *implicit)?;
            }
            EventData::DocumentEnd { implicit } => {
                kv(d, props, "type", "DOCUMENT-END")?;
                kv_bool(d, props, "implicit", *implicit)?;
            }
            EventData::Alias { anchor } => {
                kv(d, props, "type", "ALIAS")?;
                kv_dq(d, props, "anchor", anchor.as_bytes())?;
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                quoted_implicit,
                style,
            } => {
                kv(d, props, "type", "SCALAR")?;
                if let Some(a) = anchor {
                    kv_dq(d, props, "anchor", a.as_bytes())?;
                }
                if let Some(t) = tag {
                    kv_dq(d, props, "tag", t)?;
                }
                let k = id(evt::doc_add_scalar_c(d, None, b"value", ScalarStyle::Plain))?;
                // The value keeps its explicit length (may contain NUL).
                let v = id(evt::doc_add_scalar(
                    d,
                    None,
                    value.as_bytes(),
                    ScalarStyle::DoubleQuoted,
                ))?;
                pair(d, props, k, v)?;
                // Typo kept from the C: the implicit map is stored under "version".
                let key = id(evt::doc_add_scalar_c(
                    d,
                    None,
                    b"version",
                    ScalarStyle::Plain,
                ))?;
                let map = id(evt::doc_add_mapping(d, None, MappingStyle::Flow))?;
                pair(d, props, key, map)?;
                kv_bool(d, map, "plain", *plain_implicit)?;
                kv_bool(d, map, "quoted", *quoted_implicit)?;
                if *style != ScalarStyle::Any {
                    kv(
                        d,
                        props,
                        "style",
                        match style {
                            ScalarStyle::Plain => "plain",
                            ScalarStyle::SingleQuoted => "single-quoted",
                            ScalarStyle::DoubleQuoted => "double-quoted",
                            ScalarStyle::Literal => "literal",
                            ScalarStyle::Folded => "folded",
                            ScalarStyle::Any => "unknown",
                        },
                    )?;
                }
            }
            EventData::SequenceStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                kv(d, props, "type", "SEQUENCE-START")?;
                collection_props(d, props, anchor, tag, *implicit)?;
                if *style != SequenceStyle::Any {
                    kv(
                        d,
                        props,
                        "style",
                        match style {
                            SequenceStyle::Block => "block",
                            SequenceStyle::Flow => "flow",
                            SequenceStyle::Any => "unknown",
                        },
                    )?;
                }
            }
            EventData::SequenceEnd => kv(d, props, "type", "SEQUENCE-END")?,
            EventData::MappingStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                kv(d, props, "type", "MAPPING-START")?;
                collection_props(d, props, anchor, tag, *implicit)?;
                if *style != MappingStyle::Any {
                    kv(
                        d,
                        props,
                        "style",
                        match style {
                            MappingStyle::Block => "block",
                            MappingStyle::Flow => "flow",
                            MappingStyle::Any => "unknown",
                        },
                    )?;
                }
            }
            EventData::MappingEnd => kv(d, props, "type", "MAPPING-END")?,
            EventData::None => {}
        }
    }

    emitter.dump(doc).map_err(|_| Fail::Emitter)?;
    emitter.close().map_err(|_| Fail::Emitter)
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    let opts = match options(
        argv,
        " <input\nor\n",
        " -h | --help\nDeconstruct a YAML stream\n\nOptions:\n-h, --help\t\tdisplay this help and exit\n-c, --canonical\t\toutput in the canonical YAML format\n-u, --unicode\t\toutput unescaped non-ASCII characters\n",
    ) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let mut parser = Parser::new();
    let mut emitter = Emitter::new();
    parser.set_input(file_input(std::io::stdin()));
    emitter.set_output(Stdout);
    emitter.set_canonical(opts.canonical);
    emitter.set_unicode(opts.unicode);

    match body(&mut parser, &mut emitter) {
        Ok(()) => 0,
        Err(Fail::Parser) => {
            cstdio::eput(report::parser_error(Flavor::Alt, parser.error()).as_bytes());
            1
        }
        Err(Fail::Emitter) => {
            cstdio::eput(report::emitter_error(emitter.error()).as_bytes());
            1
        }
        Err(Fail::Document) => {
            cstdio::eput(b"Memory error: Not enough memory for creating a document\n");
            1
        }
    }
}

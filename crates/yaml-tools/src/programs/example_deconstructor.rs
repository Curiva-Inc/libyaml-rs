//! tests/example-deconstructor.c
use super::example_common::{options, Stdout};
use crate::cstdio;
use crate::cutil::file_input;
use crate::evt;
use crate::report::{self, Flavor};
use yaml::*;

const STR: &[u8] = b"tag:yaml.org,2002:str";
const MAP: &[u8] = b"tag:yaml.org,2002:map";
const SEQ: &[u8] = b"tag:yaml.org,2002:seq";
const INT: &[u8] = b"tag:yaml.org,2002:int";
const BOOL: &[u8] = b"tag:yaml.org,2002:bool";

enum Fail {
    Parser,
    Emitter,
    Event,
}

type R = Result<(), Fail>;

struct Ctx {
    emitter: Emitter,
}

impl Ctx {
    fn emit(&mut self, ev: Option<Event>) -> R {
        let ev = ev.ok_or(Fail::Event)?;
        self.emitter.emit(ev).map_err(|_| Fail::Emitter)
    }

    /// A plain `tag:yaml.org,2002:str` key or value, length -1.
    fn plain(&mut self, text: &str) -> R {
        self.emit(evt::scalar_c(
            None,
            Some(STR),
            text.as_bytes(),
            true,
            true,
            ScalarStyle::Plain,
        ))
    }

    /// A plain scalar with a tag and implicit flags, length -1.
    fn tagged(&mut self, tag: &[u8], text: &str, plain: bool, quoted: bool) -> R {
        self.emit(evt::scalar_c(
            None,
            Some(tag),
            text.as_bytes(),
            plain,
            quoted,
            ScalarStyle::Plain,
        ))
    }

    /// A double-quoted string value (plain_implicit 0, quoted_implicit 1); `value` is cut at NUL (length -1).
    fn dq(&mut self, value: &[u8]) -> R {
        self.emit(evt::scalar_c(
            None,
            Some(STR),
            value,
            false,
            true,
            ScalarStyle::DoubleQuoted,
        ))
    }

    fn bool_value(&mut self, v: bool) -> R {
        self.tagged(BOOL, if v { "true" } else { "false" }, true, false)
    }

    fn map_start(&mut self, style: MappingStyle) -> R {
        self.emit(evt::mapping_start(None, Some(MAP), true, style))
    }

    fn seq_start(&mut self, style: SequenceStyle) -> R {
        self.emit(evt::sequence_start(None, Some(SEQ), true, style))
    }

    fn key_value(&mut self, key: &str, value: &str) -> R {
        self.plain(key)?;
        self.plain(value)
    }

    fn type_only(&mut self, name: &str) -> R {
        self.key_value("type", name)
    }

    /// Anchor / tag / implicit / style tail shared by sequence and mapping starts.
    fn collection_props(
        &mut self,
        anchor: &Option<String>,
        tag: &Option<Vec<u8>>,
        implicit: bool,
    ) -> R {
        if let Some(a) = anchor {
            self.plain("anchor")?;
            self.dq(a.as_bytes())?;
        }
        if let Some(t) = tag {
            self.plain("tag")?;
            self.dq(t)?;
        }
        self.plain("implicit")?;
        self.bool_value(implicit)
    }
}

fn body(parser: &mut Parser, cx: &mut Ctx) -> R {
    cx.emit(evt::stream_start(Encoding::Utf8))?;
    cx.emit(evt::document_start(None, &[], false))?;
    cx.seq_start(SequenceStyle::Block)?;

    let mut done = false;
    while !done {
        let input = parser.parse().map_err(|_| Fail::Parser)?;
        if matches!(input.data, EventData::StreamEnd) {
            done = true;
        }
        cx.map_start(MappingStyle::Block)?;

        match &input.data {
            EventData::StreamStart { encoding } => {
                cx.type_only("STREAM-START")?;
                if *encoding != Encoding::Any {
                    cx.plain("encoding")?;
                    cx.plain(match encoding {
                        Encoding::Utf8 => "utf-8",
                        Encoding::Utf16Le => "utf-16-le",
                        Encoding::Utf16Be => "utf-16-be",
                        Encoding::Any => "unknown",
                    })?;
                }
            }
            EventData::StreamEnd => cx.type_only("STREAM-END")?,
            EventData::DocumentStart {
                version_directive,
                tag_directives,
                implicit,
            } => {
                cx.type_only("DOCUMENT-START")?;
                if let Some(v) = version_directive {
                    cx.plain("version")?;
                    cx.map_start(MappingStyle::Flow)?;
                    cx.plain("major")?;
                    cx.tagged(INT, &v.major.to_string(), true, true)?;
                    cx.plain("minor")?;
                    cx.tagged(INT, &v.minor.to_string(), true, true)?;
                    cx.emit(evt::mapping_end())?;
                }
                if !tag_directives.is_empty() {
                    cx.plain("tags")?;
                    cx.seq_start(SequenceStyle::Block)?;
                    for tag in tag_directives {
                        cx.map_start(MappingStyle::Flow)?;
                        cx.plain("handle")?;
                        cx.dq(tag.handle.as_bytes())?;
                        cx.plain("prefix")?;
                        cx.dq(&tag.prefix)?;
                        cx.emit(evt::mapping_end())?;
                    }
                    cx.emit(evt::sequence_end())?;
                }
                cx.plain("implicit")?;
                cx.bool_value(*implicit)?;
            }
            EventData::DocumentEnd { implicit } => {
                cx.type_only("DOCUMENT-END")?;
                cx.plain("implicit")?;
                cx.bool_value(*implicit)?;
            }
            EventData::Alias { anchor } => {
                cx.type_only("ALIAS")?;
                cx.plain("anchor")?;
                cx.dq(anchor.as_bytes())?;
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                quoted_implicit,
                style,
            } => {
                cx.type_only("SCALAR")?;
                if let Some(a) = anchor {
                    cx.plain("anchor")?;
                    cx.dq(a.as_bytes())?;
                }
                if let Some(t) = tag {
                    cx.plain("tag")?;
                    cx.dq(t)?;
                }
                cx.plain("value")?;
                // The value keeps its explicit length (may contain NUL).
                cx.emit(evt::scalar(
                    None,
                    Some(STR),
                    value.as_bytes(),
                    false,
                    true,
                    ScalarStyle::DoubleQuoted,
                ))?;
                cx.plain("implicit")?;
                cx.map_start(MappingStyle::Flow)?;
                cx.plain("plain")?;
                cx.bool_value(*plain_implicit)?;
                cx.plain("non-plain")?;
                cx.bool_value(*quoted_implicit)?;
                cx.emit(evt::mapping_end())?;
                if *style != ScalarStyle::Any {
                    cx.plain("style")?;
                    cx.plain(match style {
                        ScalarStyle::Plain => "plain",
                        ScalarStyle::SingleQuoted => "single-quoted",
                        ScalarStyle::DoubleQuoted => "double-quoted",
                        ScalarStyle::Literal => "literal",
                        ScalarStyle::Folded => "folded",
                        ScalarStyle::Any => "unknown",
                    })?;
                }
            }
            EventData::SequenceStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                cx.type_only("SEQUENCE-START")?;
                cx.collection_props(anchor, tag, *implicit)?;
                if *style != SequenceStyle::Any {
                    cx.plain("style")?;
                    cx.plain(match style {
                        SequenceStyle::Block => "block",
                        SequenceStyle::Flow => "flow",
                        SequenceStyle::Any => "unknown",
                    })?;
                }
            }
            EventData::SequenceEnd => cx.type_only("SEQUENCE-END")?,
            EventData::MappingStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                cx.type_only("MAPPING-START")?;
                cx.collection_props(anchor, tag, *implicit)?;
                if *style != MappingStyle::Any {
                    cx.plain("style")?;
                    cx.plain(match style {
                        MappingStyle::Block => "block",
                        MappingStyle::Flow => "flow",
                        MappingStyle::Any => "unknown",
                    })?;
                }
            }
            EventData::MappingEnd => cx.type_only("MAPPING-END")?,
            EventData::None => {}
        }

        cx.emit(evt::mapping_end())?;
    }

    cx.emit(evt::sequence_end())?;
    cx.emit(evt::document_end(false))?;
    cx.emit(evt::stream_end())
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
    let mut cx = Ctx {
        emitter: Emitter::new(),
    };
    parser.set_input(file_input(std::io::stdin()));
    cx.emitter.set_output(Stdout);
    cx.emitter.set_canonical(opts.canonical);
    cx.emitter.set_unicode(opts.unicode);

    match body(&mut parser, &mut cx) {
        Ok(()) => 0,
        Err(Fail::Parser) => {
            cstdio::eput(report::parser_error(Flavor::Old, parser.error()).as_bytes());
            1
        }
        Err(Fail::Emitter) => {
            cstdio::eput(report::emitter_error(cx.emitter.error()).as_bytes());
            1
        }
        Err(Fail::Event) => {
            cstdio::eput(b"Memory error: Not enough memory for creating an event\n");
            1
        }
    }
}

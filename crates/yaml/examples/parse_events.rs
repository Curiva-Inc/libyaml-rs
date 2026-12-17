//! Parse YAML into events (and, with `--tokens`, into scanner tokens) and print them with their positions.
//!
//! ```text
//! cargo run -p curiva-libyaml --example parse_events [--tokens] [file.yaml]
//! ```
//!
//! Without a file an embedded document is used. The event lines use the notation of the yaml-test-suite
//! (`+MAP`, `=VAL :text`, ...), preceded by the line and column where the event starts (both counted from 1 here;
//! the library's marks count from 0).

use yaml::{EventData, MappingStyle, Parser, ScalarStyle, SequenceStyle, TokenData};

const SAMPLE: &str = "\
%YAML 1.1
---
title: &t \"Events \\u263A\"
tags: [yaml, !!str 1.1]
owner:
  name: *t
  notes: |
    two
    lines
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut tokens = false;
    let mut input = SAMPLE.as_bytes().to_vec();
    for arg in std::env::args().skip(1) {
        if arg == "--tokens" {
            tokens = true;
        } else {
            input = std::fs::read(&arg).map_err(|e| format!("{arg}: {e}"))?;
        }
    }

    let mut parser = Parser::new();
    parser.set_input_string(&input);

    if tokens {
        // The lowest layer: one token per call, `TokenData::None` after the end of the stream.
        loop {
            let token = parser.scan()?;
            if token.data == TokenData::None {
                return Ok(());
            }
            println!(
                "{:>3}:{:<3} {:?}",
                token.start_mark.line + 1,
                token.start_mark.column + 1,
                token.data
            );
        }
    }

    // One event per call, `EventData::None` after the end of the stream.
    loop {
        let event = parser.parse()?;
        let line = match &event.data {
            EventData::None => return Ok(()),
            EventData::StreamStart { encoding } => format!("+STR ({encoding:?})"),
            EventData::StreamEnd => "-STR".to_string(),
            EventData::DocumentStart {
                version_directive,
                implicit,
                ..
            } => {
                let version = version_directive
                    .map(|v| format!(" %YAML {}.{}", v.major, v.minor))
                    .unwrap_or_default();
                format!("+DOC{}{version}", if *implicit { "" } else { " ---" })
            }
            EventData::DocumentEnd { implicit } => {
                format!("-DOC{}", if *implicit { "" } else { " ..." })
            }
            EventData::Alias { anchor } => format!("=ALI *{anchor}"),
            EventData::Scalar {
                anchor,
                tag,
                value,
                style,
                ..
            } => {
                let indicator = match style {
                    ScalarStyle::SingleQuoted => '\'',
                    ScalarStyle::DoubleQuoted => '"',
                    ScalarStyle::Literal => '|',
                    ScalarStyle::Folded => '>',
                    _ => ':',
                };
                format!(
                    "=VAL{} {indicator}{}",
                    properties(anchor, tag),
                    value.escape_debug()
                )
            }
            EventData::SequenceStart {
                anchor, tag, style, ..
            } => {
                let flow = if *style == SequenceStyle::Flow {
                    " []"
                } else {
                    ""
                };
                format!("+SEQ{flow}{}", properties(anchor, tag))
            }
            EventData::SequenceEnd => "-SEQ".to_string(),
            EventData::MappingStart {
                anchor, tag, style, ..
            } => {
                let flow = if *style == MappingStyle::Flow {
                    " {}"
                } else {
                    ""
                };
                format!("+MAP{flow}{}", properties(anchor, tag))
            }
            EventData::MappingEnd => "-MAP".to_string(),
        };
        println!(
            "{:>3}:{:<3} {line}",
            event.start_mark.line + 1,
            event.start_mark.column + 1
        );
    }
}

/// ` &anchor <tag>` for the node properties that are present. Tags are byte strings (see `yaml::TagDirective`).
fn properties(anchor: &Option<String>, tag: &Option<Vec<u8>>) -> String {
    let mut out = String::new();
    if let Some(anchor) = anchor {
        out += &format!(" &{anchor}");
    }
    if let Some(tag) = tag {
        out += &format!(" <{}>", String::from_utf8_lossy(tag));
    }
    out
}

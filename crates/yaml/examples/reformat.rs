//! Reformat YAML: parse it into events and emit them again with other settings.
//!
//! ```text
//! cargo run -p curiva-libyaml --example reformat [--canonical] [--indent N] [--width N] [--flow] [--ascii] [file.yaml]
//! ```
//!
//! Without a file an embedded document is used. `--flow` rewrites every collection in flow style, `--ascii` writes
//! non-ASCII characters as escapes (the emitter's default). Comments are not kept: libyaml drops them in the
//! scanner. The output is always UTF-8.

use yaml::{Emitter, Encoding, EventData, MappingStyle, Parser, SequenceStyle};

const SAMPLE: &str = "\
# This comment is lost.
name:    \"caf\\u00e9\"
list: [ one,
        two,   three ]
nested: {a: 1, b: {c: [x, y]}}
text: >
  folded
  paragraph
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut canonical, mut flow, mut unicode) = (false, false, true);
    let (mut indent, mut width) = (2, 80);
    let mut input = SAMPLE.as_bytes().to_vec();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--canonical" => canonical = true,
            "--flow" => flow = true,
            "--ascii" => unicode = false,
            "--indent" => indent = args.next().ok_or("--indent needs a number")?.parse()?,
            "--width" => width = args.next().ok_or("--width needs a number")?.parse()?,
            path => input = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?,
        }
    }

    let mut parser = Parser::new();
    parser.set_input_string(&input);

    let mut emitter = Emitter::new();
    emitter.set_output(std::io::stdout());
    // Without this the output would take the encoding of the input (a UTF-16 file would give UTF-16 output).
    emitter.set_encoding(Encoding::Utf8);
    emitter.set_canonical(canonical);
    emitter.set_indent(indent); // 2 to 9; anything else means 2
    emitter.set_width(width); // -1: never break lines
    emitter.set_unicode(unicode);

    loop {
        let mut event = parser.parse()?;
        match &mut event.data {
            EventData::None => break,
            // Events carry the style they were written in; the emitter follows it where it can.
            EventData::SequenceStart { style, .. } if flow => *style = SequenceStyle::Flow,
            EventData::MappingStart { style, .. } if flow => *style = MappingStyle::Flow,
            _ => {}
        }
        emitter.emit(event)?;
    }
    Ok(())
}

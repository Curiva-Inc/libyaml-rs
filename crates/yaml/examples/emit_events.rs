//! Write YAML by sending events to the emitter.
//!
//! ```text
//! cargo run -p curiva-libyaml --example emit_events [output.yaml]
//! ```
//!
//! Without a path the text goes to standard output. The events describe this document:
//!
//! ```yaml
//! name: libyaml-rs
//! keywords: [yaml, parser, emitter]
//! description: |
//!   A Rust port
//!   of libyaml.
//! first: &anchor {x: 1}
//! second: *anchor
//! ```

use yaml::{Emitter, Encoding, Event, MappingStyle, ScalarStyle, SequenceStyle};

/// An untagged scalar; the emitter picks plain style when the text allows it and quotes otherwise.
fn scalar(value: &str) -> Event {
    Event::scalar(None, None, value, true, true, ScalarStyle::Any)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let events = vec![
        Event::stream_start(Encoding::Utf8),
        // No %YAML or %TAG directives, and no `---` line (implicit start).
        Event::document_start(None, &[], true),
        Event::mapping_start(None, None, true, MappingStyle::Block),
        scalar("name"),
        scalar("libyaml-rs"),
        scalar("keywords"),
        Event::sequence_start(None, None, true, SequenceStyle::Flow),
        scalar("yaml"),
        scalar("parser"),
        scalar("emitter"),
        Event::sequence_end(),
        scalar("description"),
        Event::scalar(
            None,
            None,
            "A Rust port\nof libyaml.\n",
            true,
            true,
            ScalarStyle::Literal,
        ),
        scalar("first"),
        Event::mapping_start(Some("anchor"), None, true, MappingStyle::Flow),
        scalar("x"),
        scalar("1"),
        Event::mapping_end(),
        scalar("second"),
        Event::alias("anchor"),
        Event::mapping_end(),
        Event::document_end(true),
        Event::stream_end(),
    ];

    let mut emitter = Emitter::new();
    match std::env::args().nth(1) {
        // Any `std::io::Write` can be the output.
        Some(path) => {
            emitter.set_output(std::fs::File::create(&path).map_err(|e| format!("{path}: {e}"))?)
        }
        None => emitter.set_output(std::io::stdout()),
    }
    emitter.set_unicode(true); // write non-ASCII characters as they are instead of as \x and \u escapes
    for event in events {
        emitter.emit(event)?;
    }
    // STREAM-END flushes the output; an explicit `flush` is only needed to push out a stream that is still open.
    Ok(())
}

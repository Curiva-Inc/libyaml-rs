//! Build a document tree in memory, write it with the dumper, and load the text back.
//!
//! ```text
//! cargo run -p curiva-libyaml --example build_document
//! ```
//!
//! Takes no arguments. Nodes are added to a `Document` and connected by their 1-based indices; a node that is
//! connected twice is written once with an anchor and then as an alias.

use yaml::{
    Document, Emitter, MappingStyle, NodeData, Parser, ScalarStyle, SequenceStyle, INT_TAG,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut document = Document::new(None, &[], true, true);

    // The first node added is the root.
    let root = document.add_mapping(None, MappingStyle::Block);
    let pair = |document: &mut Document, key: &str, value| {
        let key = document.add_scalar(None, key, ScalarStyle::Plain);
        assert!(document.append_mapping_pair(root, key, value));
    };

    let name = document.add_scalar(None, "build_document", ScalarStyle::Plain);
    pair(&mut document, "name", name);

    // `None` as the tag means the default (`!!str`, `!!seq`, `!!map`); anything else is written out.
    let answer = document.add_scalar(Some(INT_TAG), "42", ScalarStyle::Plain);
    pair(&mut document, "answer", answer);

    let colours = document.add_sequence(None, SequenceStyle::Flow);
    for colour in ["red", "green", "blue"] {
        let item = document.add_scalar(None, colour, ScalarStyle::Plain);
        assert!(document.append_sequence_item(colours, item));
    }
    pair(&mut document, "colours", colours);
    pair(&mut document, "palette", colours); // the same node again: `&id001` and `*id001` in the output

    let text = document.add_scalar(None, "kept\nas written\n", ScalarStyle::Literal);
    pair(&mut document, "text", text);

    // Dump into a string owned by the emitter. `dump` opens the stream if needed; `close` ends it.
    let mut emitter = Emitter::new();
    emitter.set_output_string(usize::MAX);
    emitter.dump(document)?;
    emitter.close()?;
    let yaml = String::from_utf8(emitter.output_string().to_vec())?;
    print!("{yaml}");

    // Load it back and check that both keys point at one sequence node.
    let mut parser = Parser::new();
    parser.set_input_string(yaml.as_bytes());
    let loaded = parser.load()?.ok_or("no document")?;
    let NodeData::Mapping { pairs, .. } = &loaded.get_root_node().ok_or("empty document")?.data
    else {
        return Err("the root is not a mapping".into());
    };
    assert_eq!(pairs.len(), 5);
    assert_eq!(pairs[2].value, pairs[3].value);
    eprintln!(
        "reloaded: {} nodes, `colours` and `palette` share node #{}",
        loaded.nodes.len(),
        pairs[2].value
    );
    Ok(())
}

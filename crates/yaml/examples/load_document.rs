//! Load each document of a YAML stream into a node tree and walk it.
//!
//! ```text
//! cargo run -p curiva-libyaml --example load_document [file.yaml]
//! ```
//!
//! Without a file an embedded stream of two documents is used. A document is a flat list of nodes; sequences and
//! mappings refer to their children by 1-based index, and an alias is simply a second reference to the same index.

use yaml::{Document, NodeData, NodeItem, Parser};

const SAMPLE: &str = "\
server: &defaults
  host: example.org
  ports: [80, 443]
staging:
  settings: *defaults
  tags: !!set {blue, green}
---
- second document
- 'all scalars are strings: libyaml does not resolve 42 or true'
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = match std::env::args().nth(1) {
        Some(path) => std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?,
        None => SAMPLE.as_bytes().to_vec(),
    };

    let mut parser = Parser::new();
    parser.set_input_string(&input);

    // `load` returns one document per call and `None` once the stream has ended.
    let mut count = 0;
    while let Some(document) = parser.load()? {
        count += 1;
        println!("document {count}: {} nodes", document.nodes.len());
        if document.get_root_node().is_some() {
            let mut path = Vec::new();
            print_node(&document, 1, 1, &mut path);
        }
    }
    println!("{count} document(s)");
    Ok(())
}

/// Prints the node with index `index` and everything below it. `path` holds the indices of the nodes being printed,
/// so that a node which contains itself through an alias does not recurse for ever.
fn print_node(document: &Document, index: NodeItem, depth: usize, path: &mut Vec<NodeItem>) {
    let pad = "  ".repeat(depth);
    let node = document
        .get_node(index)
        .expect("the loader only produces valid indices");
    let tag = String::from_utf8_lossy(&node.tag);
    // Show only the part after the standard prefix: `tag:yaml.org,2002:str` -> `str`.
    let tag = tag.strip_prefix("tag:yaml.org,2002:").unwrap_or(&tag);
    if path.contains(&index) {
        println!("{pad}#{index} (the enclosing {tag}, reached through an alias)");
        return;
    }
    path.push(index);
    match &node.data {
        NodeData::Scalar { value, .. } => println!("{pad}#{index} {tag} {value:?}"),
        NodeData::Sequence { items, .. } => {
            println!("{pad}#{index} {tag} with {} item(s)", items.len());
            for &item in items {
                print_node(document, item, depth + 1, path);
            }
        }
        NodeData::Mapping { pairs, .. } => {
            println!("{pad}#{index} {tag} with {} pair(s)", pairs.len());
            for pair in pairs {
                print_node(document, pair.key, depth + 1, path);
                print_node(document, pair.value, depth + 2, path);
            }
        }
    }
    path.pop();
}

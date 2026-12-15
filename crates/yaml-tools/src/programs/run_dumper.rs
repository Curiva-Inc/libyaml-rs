//! tests/run-dumper.c
use super::roundtrip::{parse_options, print_output, PrintLines, BUFFER_SIZE};
use crate::cstdio;
use crate::cutil::{cstr, file_input, fopen_rb, strcmp_eq, strncmp_eq};
use crate::evt;
use crate::{c_assert, cprintf};
use yaml::*;

const FILE: &str = "run-dumper.c";
const MAX_DOCUMENTS: usize = 16;
const PL: PrintLines = PrintLines {
    file: FILE,
    fopen: 175,
    ferror: 178,
    fwrite: 180,
    what: "document",
};

/// `copy_document`: `None` is the C "return 0".
fn copy_document(from: &Document) -> Option<Document> {
    let mut to = evt::document_new(
        from.version_directive,
        &from.tag_directives,
        from.start_implicit,
        from.end_implicit,
    )?;
    for node in &from.nodes {
        match &node.data {
            NodeData::Scalar { value, style } => {
                evt::doc_add_scalar(&mut to, Some(&node.tag), value.as_bytes(), *style)?;
            }
            NodeData::Sequence { style, .. } => {
                evt::doc_add_sequence(&mut to, Some(&node.tag), *style)?;
            }
            NodeData::Mapping { style, .. } => {
                evt::doc_add_mapping(&mut to, Some(&node.tag), *style)?;
            }
        }
    }
    for (i, node) in from.nodes.iter().enumerate() {
        let idx = i as NodeItem + 1;
        match &node.data {
            NodeData::Sequence { items, .. } => {
                for &item in items {
                    if !to.append_sequence_item(idx, item) {
                        return None;
                    }
                }
            }
            NodeData::Mapping { pairs, .. } => {
                for p in pairs {
                    if !to.append_mapping_pair(idx, p.key, p.value) {
                        return None;
                    }
                }
            }
            NodeData::Scalar { .. } => {}
        }
    }
    Some(to)
}

fn compare_nodes(d1: &Document, i1: NodeItem, d2: &Document, i2: NodeItem, level: i32) -> bool {
    let lv = level;
    if lv > 1000 {
        return false;
    }
    let level = lv + 1;
    let n1 = d1.get_node(i1);
    let n2 = d2.get_node(i2);
    c_assert!(n1.is_some(), FILE, 89, "compare_nodes", "node1");
    c_assert!(n2.is_some(), FILE, 90, "compare_nodes", "node2");
    let (n1, n2) = (n1.unwrap(), n2.unwrap());
    if std::mem::discriminant(&n1.data) != std::mem::discriminant(&n2.data) {
        return false;
    }
    if !strcmp_eq(&n1.tag, &n2.tag) {
        return false;
    }
    match (&n1.data, &n2.data) {
        (NodeData::Scalar { value: v1, .. }, NodeData::Scalar { value: v2, .. }) => {
            if v1.len() != v2.len() {
                return false;
            }
            strncmp_eq(v1.as_bytes(), v2.as_bytes(), v1.len())
        }
        (NodeData::Sequence { items: a, .. }, NodeData::Sequence { items: b, .. }) => {
            if a.len() != b.len() {
                return false;
            }
            for k in 0..a.len() {
                if !compare_nodes(d1, a[k], d2, b[k], level) {
                    return false;
                }
            }
            true
        }
        (NodeData::Mapping { pairs: a, .. }, NodeData::Mapping { pairs: b, .. }) => {
            if a.len() != b.len() {
                return false;
            }
            for k in 0..a.len() {
                if !compare_nodes(d1, a[k].key, d2, b[k].key, level) {
                    return false;
                }
                if !compare_nodes(d1, a[k].value, d2, b[k].value, level) {
                    return false;
                }
            }
            true
        }
        _ => unreachable!(),
    }
}

fn compare_documents(d1: &Document, d2: &Document) -> bool {
    if d1.version_directive != d2.version_directive {
        return false;
    }
    if d1.tag_directives.len() != d2.tag_directives.len() {
        return false;
    }
    for (a, b) in d1.tag_directives.iter().zip(&d2.tag_directives) {
        if !strcmp_eq(a.handle.as_bytes(), b.handle.as_bytes()) || !strcmp_eq(&a.prefix, &b.prefix)
        {
            return false;
        }
    }
    if d1.nodes.len() != d2.nodes.len() {
        return false;
    }
    if !d1.nodes.is_empty() && !compare_nodes(d1, 1, d2, 1, 0) {
        return false;
    }
    true
}

pub fn main(argv: &[Vec<u8>]) -> i32 {
    let (canonical, unicode, argv) = match parse_options(argv) {
        Ok(v) => v,
        Err(code) => return code,
    };

    for number in 1..argv.len() {
        let name = &argv[number];
        let mut documents: Vec<Document> = Vec::new();
        let mut done = false;
        let mut count: i64 = 0;
        let mut error = false;

        cprintf!("[{}] Loading, dumping, and loading again '", number);
        cstdio::put(cstr(name));
        cstdio::put(b"': ");
        cstdio::flush();

        let file = fopen_rb(name);
        c_assert!(file.is_some(), FILE, 247, "main", "file");

        let mut parser = Parser::new();
        parser.set_input(file_input(file.unwrap()));
        let mut emitter = Emitter::new();
        if canonical {
            emitter.set_canonical(true);
        }
        if unicode {
            emitter.set_unicode(true);
        }
        emitter.set_output_string(BUFFER_SIZE);
        let _ = emitter.open();

        while !done {
            let document = match parser.load() {
                Ok(d) => d,
                Err(_) => {
                    error = true;
                    break;
                }
            };
            done = document.is_none();
            if let Some(document) = document {
                c_assert!(
                    documents.len() < MAX_DOCUMENTS,
                    FILE,
                    270,
                    "main",
                    "document_number < MAX_DOCUMENTS"
                );
                let copy = copy_document(&document);
                c_assert!(
                    copy.is_some(),
                    FILE,
                    271,
                    "main",
                    "copy_document(&(documents[document_number++]), &document)"
                );
                documents.push(copy.unwrap());
                if emitter.dump(document).is_err() {
                    if emitter.flush().is_ok() {
                        let out = emitter.output_string().to_vec();
                        print_output(&PL, name, &out, out.len(), count);
                    }
                    cstdio::assert_fail(
                        FILE,
                        272,
                        "main",
                        "yaml_emitter_dump(&emitter, &document) || (yaml_emitter_flush(&emitter) && print_output(argv[number], buffer, written, count))",
                    );
                }
                count += 1;
            }
        }
        drop(parser);
        let _ = emitter.close();
        let written: Vec<u8> = emitter.output_string().to_vec();
        drop(emitter);

        if !error {
            count = 0;
            done = false;
            let mut parser = Parser::new();
            parser.set_input_string(&written);
            while !done {
                let document = match parser.load() {
                    Ok(d) => d,
                    Err(_) => {
                        print_output(&PL, name, &written, written.len(), count);
                        cstdio::assert_fail(
                            FILE,
                            294,
                            "main",
                            "yaml_parser_load(&parser, &document) || print_output(argv[number], buffer, written, count)",
                        );
                    }
                };
                done = document.is_none();
                if let Some(document) = document {
                    let same = documents
                        .get(count as usize)
                        .map(|d| compare_documents(d, &document))
                        .unwrap_or(false);
                    if !same {
                        print_output(&PL, name, &written, written.len(), count);
                        cstdio::assert_fail(
                            FILE,
                            297,
                            "main",
                            "compare_documents(documents+count, &document) || print_output(argv[number], buffer, written, count)",
                        );
                    }
                    count += 1;
                }
            }
        }

        cprintf!("PASSED (length: {})\n", written.len());
        print_output(&PL, name, &written, written.len(), -1);
    }
    0
}

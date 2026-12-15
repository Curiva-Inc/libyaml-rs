//! Deep documents must not overflow the stack (the C dumper recurses per level; this port is iterative).
mod emitter_common;
use emitter_common::*;
use yaml::*;

struct Counter(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl std::io::Write for Counter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0
            .fetch_add(b.len(), std::sync::atomic::Ordering::SeqCst);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn million_deep_document_does_not_crash() {
    let depth: i32 = 1_000_000;
    let mut doc = Document::new(None, &[], true, true);
    let mut prev = 0;
    for i in 0..depth {
        let s = doc.add_sequence(None, SequenceStyle::Block);
        assert_eq!(s, i + 1);
        if prev != 0 {
            doc.append_sequence_item(prev, s);
        }
        prev = s;
    }
    let leaf = doc.add_scalar(None, "leaf", ScalarStyle::Plain);
    doc.append_sequence_item(prev, leaf);
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut e = Emitter::new();
    e.set_output(Counter(count.clone()));
    e.dump(doc).unwrap();
    e.close().unwrap();
    // every level writes "- " on one line: 2 bytes per level plus the leaf and the newline
    assert_eq!(
        count.load(std::sync::atomic::Ordering::SeqCst),
        2 * depth as usize + "leaf\n".len()
    );
}

#[test]
fn million_deep_events_do_not_crash() {
    let depth = 1_000_000;
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut e = Emitter::new();
    e.set_output(Counter(count.clone()));
    e.emit(Event::stream_start(Encoding::Any)).unwrap();
    e.emit(Event::document_start(None, &[], true)).unwrap();
    for _ in 0..depth {
        e.emit(Event::sequence_start(
            None,
            None,
            true,
            SequenceStyle::Block,
        ))
        .unwrap();
    }
    e.emit(Event::scalar(
        None,
        None,
        "leaf",
        true,
        true,
        ScalarStyle::Plain,
    ))
    .unwrap();
    for _ in 0..depth {
        e.emit(Event::sequence_end()).unwrap();
    }
    e.emit(Event::document_end(true)).unwrap();
    e.emit(Event::stream_end()).unwrap();
    assert_eq!(
        count.load(std::sync::atomic::Ordering::SeqCst),
        2 * depth as usize + "leaf\n".len()
    );
}

#[test]
fn moderately_deep_documents_match_c() {
    // 1000 levels: deep for the iterative walk, still safe for the recursive C dumper (the output is quadratic in depth)
    let depth: i32 = 1000;
    for kind in ['Q', 'M'] {
        let mut nodes = Vec::new();
        for i in 0..depth {
            let mut n = NodeSpec {
                kind,
                tag: None,
                value: String::new(),
                style: 0,
                items: vec![],
                pairs: vec![],
            };
            if i + 1 < depth {
                if kind == 'Q' {
                    n.items.push(i + 2);
                } else {
                    n.pairs.push((depth + 1, i + 2));
                }
            }
            nodes.push(n);
        }
        if kind == 'M' {
            nodes.push(NodeSpec {
                kind: 'S',
                tag: None,
                value: "k".into(),
                style: 0,
                items: vec![],
                pairs: vec![],
            });
        }
        let d = DocSpec {
            start_implicit: true,
            end_implicit: true,
            nodes,
            ..Default::default()
        };
        let mut cases = Vec::new();
        for o in option_grid().into_iter().step_by(29) {
            cases.push((o, vec![Cmd::Dump(d.clone()), Cmd::Close]));
        }
        let rep = compare_cases(cases);
        println!(
            "deep {}: compared {}, mismatches {}",
            kind, rep.compared, rep.mismatches
        );
        assert_eq!(rep.mismatches, 0);
    }
}

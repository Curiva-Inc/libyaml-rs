//! Event stream (with marks, errors) of the port against the C parser.

use yaml::Encoding;
use yaml_difftest::compare::*;
use yaml_difftest::corpus::*;
use yaml_difftest::harness::*;

#[test]
fn events_whole_input() {
    let corpus = corpus_with_reencodings();
    let stage = Stage::new("events/whole");
    stage.run_all(
        &corpus,
        |i| i.name.clone(),
        |i| compare_events(&i.data, i.encoding, Chunking::Whole),
    );
    stage.finish();
}

#[test]
fn events_chunked_and_failing_readers() {
    let corpus = corpus_with_reencodings();
    let items: Vec<(&Input, Chunking)> = corpus
        .iter()
        .filter(|i| i.data.len() <= 40_000 && !i.name.contains("deep-flow"))
        .flat_map(|i| all_chunkings().into_iter().skip(1).map(move |c| (i, c)))
        .collect();
    let stage = Stage::new("events/chunked");
    stage.run_all(
        &items,
        |(i, c)| format!("{} {c:?}", i.name),
        |(i, c)| compare_events(&i.data, i.encoding, *c),
    );
    stage.finish();
}

#[test]
fn events_forced_encoding() {
    let corpus = corpus_with_reencodings();
    let items: Vec<(&Input, Encoding)> = corpus
        .iter()
        .filter(|i| i.data.len() <= 6000)
        .flat_map(|i| {
            [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be]
                .into_iter()
                .map(move |e| (i, e))
        })
        .collect();
    let stage = Stage::new("events/forced-encoding");
    stage.run_all(
        &items,
        |(i, e)| format!("{} {e:?}", i.name),
        |(i, e)| compare_events(&i.data, Some(*e), Chunking::Whole),
    );
    stage.finish();
}

//! Reader behaviour (UTF-8/UTF-16 decoding, BOM handling, buffer state, errors) of the port against the C reader.

use yaml::Encoding;
use yaml_difftest::compare::*;
use yaml_difftest::corpus::*;
use yaml_difftest::harness::*;

fn op(update: usize, consume_chars: usize) -> ReaderOp {
    ReaderOp {
        update,
        consume_chars,
    }
}

/// Step patterns: one character at a time, large look-ahead with small consumption, and a mix.
fn patterns() -> Vec<Vec<ReaderOp>> {
    vec![
        (0..300).map(|_| op(1, 1)).collect(),
        (0..120).map(|_| op(4, 1)).collect(),
        (0..60).map(|_| op(64, 37)).collect(),
        (0..40)
            .map(|i| op([1, 2, 3, 5, 8, 100][i % 6], [0, 1, 2, 7, 50, 1000][i % 6]))
            .collect(),
        vec![op(1, 0), op(1, 0), op(2, 2), op(1000, 0)],
        (0..2000).map(|_| op(1, 40)).collect(),
    ]
}

#[test]
fn reader_whole_input() {
    let corpus = corpus_with_reencodings();
    let pats = patterns();
    let items: Vec<(&Input, usize)> = corpus
        .iter()
        .flat_map(|i| (0..pats.len()).map(move |p| (i, p)))
        .collect();
    let stage = Stage::new("reader/whole");
    stage.run_all(
        &items,
        |(i, p)| format!("{} pattern {p}", i.name),
        |(i, p)| compare_reader(&i.data, i.encoding, Chunking::Whole, &pats[*p]),
    );
    stage.finish();
}

#[test]
fn reader_chunked_and_failing() {
    let corpus = corpus_with_reencodings();
    let pats = patterns();
    let items: Vec<(&Input, Chunking, usize)> = corpus
        .iter()
        .filter(|i| i.data.len() <= 20_000 && !i.name.contains("deep-flow"))
        .flat_map(|i| {
            all_chunkings()
                .into_iter()
                .skip(1)
                .flat_map(move |c| [0usize, 3].into_iter().map(move |p| (i, c, p)))
        })
        .collect();
    let stage = Stage::new("reader/chunked");
    stage.run_all(
        &items,
        |(i, c, p)| format!("{} {c:?} pattern {p}", i.name),
        |(i, c, p)| compare_reader(&i.data, i.encoding, *c, &pats[*p]),
    );
    stage.finish();
}

#[test]
fn reader_forced_encoding() {
    let corpus = corpus_with_reencodings();
    let pats = patterns();
    let items: Vec<(&Input, Encoding, Chunking)> = corpus
        .iter()
        .filter(|i| i.data.len() <= 6000)
        .flat_map(|i| {
            [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be]
                .into_iter()
                .flat_map(move |e| {
                    [Chunking::Whole, Chunking::Chunk(1), Chunking::Chunk(3)]
                        .into_iter()
                        .map(move |c| (i, e, c))
                })
        })
        .collect();
    let stage = Stage::new("reader/forced-encoding");
    stage.run_all(
        &items,
        |(i, e, c)| format!("{} {e:?} {c:?}", i.name),
        |(i, e, c)| compare_reader(&i.data, Some(*e), *c, &pats[0]),
    );
    stage.finish();
}

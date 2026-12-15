//! At least 20000 fixed-seed mutants of the corpus (YAML_DIFFTEST_MUTANTS, seed YAML_DIFFTEST_SEED) through the scanner,
//! parser and loader, whole and chunked, and through the reader.

use yaml_difftest::compare::*;
use yaml_difftest::corpus::*;
use yaml_difftest::harness::*;
use yaml_difftest::mutate::*;

fn the_mutants() -> Vec<Input> {
    let seed = env_usize("YAML_DIFFTEST_SEED", 0x6c69_6279_616d_6c31) as u64;
    mutants(seed, mutant_count(20_000), &corpus_with_reencodings())
}

#[test]
fn mutants_tokens_events_load() {
    let ms = the_mutants();
    println!("mutants generated: {}", ms.len());
    assert!(
        ms.len() >= mutant_count(20_000) * 99 / 100,
        "could not generate enough distinct mutants: {}",
        ms.len()
    );
    let stage = Stage::new("mutants/tokens+events+load (whole)");
    stage.run_all(
        &ms,
        |i| i.name.clone(),
        |i| {
            compare_tokens(&i.data, None, Chunking::Whole)?;
            compare_events(&i.data, None, Chunking::Whole)?;
            compare_load(&i.data, None, Chunking::Whole)
        },
    );
    stage.finish();
}

#[test]
fn mutants_chunked() {
    let ms = the_mutants();
    let chunkings = [
        Chunking::Chunk(1),
        Chunking::Chunk(3),
        Chunking::Chunk(7),
        Chunking::Chunk(4096),
        Chunking::FailAfter(0),
        Chunking::FailAfter(7),
        Chunking::FailAfter(100),
    ];
    let items: Vec<(&Input, Chunking)> = ms
        .iter()
        .enumerate()
        .map(|(n, i)| (i, chunkings[n % chunkings.len()]))
        .collect();
    let stage = Stage::new("mutants/chunked");
    stage.run_all(
        &items,
        |(i, c)| format!("{} {c:?}", i.name),
        |(i, c)| {
            compare_tokens(&i.data, None, *c)?;
            compare_events(&i.data, None, *c)?;
            compare_load(&i.data, None, *c)
        },
    );
    stage.finish();
}

#[test]
fn mutants_reader() {
    let ms = the_mutants();
    let ops: Vec<ReaderOp> = (0..400)
        .map(|k| ReaderOp {
            update: 1 + k % 3,
            consume_chars: 1 + k % 5,
        })
        .collect();
    let stage = Stage::new("mutants/reader");
    stage.run_all(
        &ms,
        |i| i.name.clone(),
        |i| compare_reader(&i.data, None, Chunking::Whole, &ops),
    );
    stage.finish();
}

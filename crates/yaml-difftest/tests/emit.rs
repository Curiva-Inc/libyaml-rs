//! Emitted bytes of the port against the C emitter: from event streams (valid ones taken from the C parser over the
//! corpus, and mutated ones that are often invalid) and from documents (open/dump/close), over the option grid.

use yaml::{Document, Event};
use yaml_difftest::compare::*;
use yaml_difftest::corpus::*;
use yaml_difftest::eventgen::*;
use yaml_difftest::harness::*;
use yaml_difftest::mutate::Rng;

fn seed() -> u64 {
    env_usize("YAML_DIFFTEST_SEED", 0x6c69_6279_616d_6c31) as u64
}

fn total_cases() -> usize {
    env_usize("YAML_DIFFTEST_EMIT_CASES", 40_000)
}

fn exhaustive() -> bool {
    env_flag("YAML_DIFFTEST_EXHAUSTIVE")
}

struct Bases {
    events: Vec<(String, Vec<Event>)>,
    documents: Vec<(String, Vec<Document>)>,
}

fn bases() -> Bases {
    let corpus = base_corpus();
    let mut events = Vec::new();
    let mut documents = Vec::new();
    for i in corpus.iter().filter(|i| i.data.len() <= 200_000) {
        // The output of a deeply nested document grows with depth squared (indentation per level): beyond ~1100
        // levels it is gigabytes, which is not a useful emitter input (the scanner/parser stages cover depth).
        let events_of = events_from_input(&i.data);
        let Some(events_of) = events_of else { continue };
        if max_depth(&events_of) > 1100 {
            continue;
        }
        let events_of = Some(events_of);
        // A few inputs (edge/tag1, tag28, tag31) decode to tags holding overlong UTF-8 (percent escapes are not
        // validated by the scanner); the C event/document constructors refuse those, so no C caller can emit them.
        if !events_constructible(&events_of.clone().unwrap()) {
            continue;
        }
        if let Some(e) = events_of {
            if e.len() <= 60_000 {
                events.push((i.name.clone(), e));
            }
        }
        if let Some(d) = documents_from_input(&i.data) {
            documents.push((i.name.clone(), d));
        }
    }
    println!(
        "emit bases: {} event streams, {} document sets",
        events.len(),
        documents.len()
    );
    Bases { events, documents }
}

fn default_opts() -> EmitOptions {
    EmitOptions::default()
}

#[test]
fn emit_events_of_valid_inputs() {
    let b = bases();
    let mut items: Vec<(&str, &[Event], EmitOptions)> = Vec::new();
    let mut rng = Rng::new(seed() ^ 1);
    for (name, ev) in &b.events {
        let size = events_size(ev);
        items.push((name, ev, default_opts()));
        items.push((
            name,
            ev,
            EmitOptions {
                canonical: true,
                unicode: true,
                ..default_opts()
            },
        ));
        for _ in 0..3 {
            items.push((name, ev, c_safe_options(sample_options(&mut rng), size)));
        }
    }
    let stage = Stage::new("emit/valid-events");
    stage.run_all(
        &items,
        |(n, _, o)| format!("{n} {o:?}"),
        |(_, ev, o)| compare_emit(ev, o),
    );
    stage.finish();
}

#[test]
fn emit_mutated_events() {
    let b = bases();
    let n = total_cases() / 2;
    let mut rng = Rng::new(seed() ^ 2);
    let cases: Vec<(String, Vec<Event>, EmitOptions)> = (0..n)
        .map(|k| {
            let (name, base) = &b.events[rng.below(b.events.len())];
            let mut events = mutate_events(&mut rng, base);
            for _ in 0..50 {
                if events_constructible(&events) {
                    break;
                }
                events = mutate_events(&mut rng, base);
            }
            let opts = c_safe_options(sample_options(&mut rng), events_size(&events));
            (format!("{name}#{k}"), events, opts)
        })
        .collect();
    let stage = Stage::new("emit/mutated-events");
    stage.run_all(
        &cases,
        |(n, _, o)| format!("{n} {o:?}"),
        |(_, ev, o)| compare_emit(ev, o),
    );
    stage.finish();
}

#[test]
fn dump_documents_of_valid_inputs() {
    let b = bases();
    let mut items: Vec<(&str, &[Document], EmitOptions, bool)> = Vec::new();
    let mut rng = Rng::new(seed() ^ 3);
    for (name, d) in &b.documents {
        let size = documents_size(d);
        items.push((name, d, default_opts(), false));
        items.push((name, d, default_opts(), true));
        items.push((
            name,
            d,
            EmitOptions {
                canonical: true,
                unicode: true,
                ..default_opts()
            },
            false,
        ));
        for _ in 0..3 {
            let opts = c_safe_options(sample_options(&mut rng), size);
            items.push((name, d, opts, rng.chance(2)));
        }
    }
    let stage = Stage::new("dump/valid-documents");
    stage.run_all(
        &items,
        |(n, _, o, x)| format!("{n} {o:?} open={x}"),
        |(_, d, o, x)| compare_dump(d, o, *x),
    );
    stage.finish();
}

#[test]
fn dump_mutated_documents() {
    let b = bases();
    let n = total_cases() / 2;
    let mut rng = Rng::new(seed() ^ 4);
    let cases: Vec<(String, Vec<Document>, EmitOptions, bool)> = (0..n)
        .map(|k| {
            let (name, base) = &b.documents[rng.below(b.documents.len())];
            let mut docs = mutate_documents(&mut rng, base);
            for _ in 0..50 {
                if documents_constructible(&docs) {
                    break;
                }
                docs = mutate_documents(&mut rng, base);
            }
            let opts = c_safe_options(sample_options(&mut rng), documents_size(&docs));
            (format!("{name}#{k}"), docs, opts, rng.chance(2))
        })
        .collect();
    let stage = Stage::new("dump/mutated-documents");
    stage.run_all(
        &cases,
        |(n, _, o, x)| format!("{n} {o:?} open={x}"),
        |(_, d, o, x)| compare_dump(d, o, *x),
    );
    stage.finish();
}

/// The full option cross product over a few representative inputs (opt in: YAML_DIFFTEST_EXHAUSTIVE=1).
#[test]
fn emit_option_grid() {
    if !exhaustive() {
        // Still run a thinned grid so the default run exercises every option value at least once per axis.
        let grid: Vec<EmitOptions> = all_options().into_iter().step_by(37).collect();
        run_grid(&grid);
        return;
    }
    run_grid(&all_options());
}

fn run_grid(grid: &[EmitOptions]) {
    let b = bases();
    let wanted = [
        "suite/229Q",
        "suite/2XXW",
        "suite/6BCT",
        "suite/9MMW",
        "suite/J9HZ",
        "suite/Q9WF",
        "suite/UGM3",
        "suite/M5C3",
        "suite/T26H",
        "suite/6JQW",
    ];
    let picks: Vec<&(String, Vec<Event>)> = b
        .events
        .iter()
        .filter(|(n, _)| wanted.contains(&n.as_str()) || n.starts_with("c/examples/"))
        .collect();
    let items: Vec<(&str, &[Event], EmitOptions)> = picks
        .iter()
        .flat_map(|(n, e)| grid.iter().map(move |o| (n.as_str(), e.as_slice(), *o)))
        .collect();
    let stage = Stage::new("emit/option-grid");
    stage.run_all(
        &items,
        |(n, _, o)| format!("{n} {o:?}"),
        |(_, ev, o)| compare_emit(ev, o),
    );
    stage.finish();
}

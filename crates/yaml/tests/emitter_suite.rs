//! Event streams derived from parsing the yaml-test-suite `in.yaml` files, re-emitted with every combination of the
//! option grid and compared against the C emitter (bytes, per-event results and error state).
mod emitter_common;
use emitter_common::*;

#[test]
fn suite_events_full_option_grid() {
    let inputs = suite_inputs();
    assert!(inputs.len() > 300, "test suite missing");
    let grid = option_grid();
    let mut streams: Vec<Vec<Cmd>> = Vec::new();
    for (_, input) in &inputs {
        let evs = parse_events(input);
        streams.push(evs.into_iter().map(Cmd::Ev).collect());
    }
    let mut cases = Vec::new();
    for s in &streams {
        for o in &grid {
            cases.push((o.clone(), s.clone()));
        }
    }
    let n = cases.len();
    let r = compare_cases(cases);
    println!(
        "{} event streams x {} option sets = {} cases: compared {}, skipped {}, mismatches {}",
        streams.len(),
        grid.len(),
        n,
        r.compared,
        r.skipped,
        r.mismatches
    );
    for e in &r.examples {
        println!("{}", e);
    }
    assert_eq!(r.mismatches, 0);
}

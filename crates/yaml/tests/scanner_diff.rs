//! Differential test of the scanner against the original C (`scanner_dump.c`, compiled with gcc from
//! `oracle/libyaml`): the token stream with marks, the errors (kind, problem, context, marks), the behaviour of
//! repeated `scan()` after an error or the end of the stream, and the final reader mark must be identical.

mod scanner_common;
use scanner_common::*;

fn report(what: &str, compared: usize, mismatches: usize, reports: &[String]) {
    eprintln!("{what}: {compared} inputs compared, {mismatches} mismatches");
    for r in reports {
        eprintln!("{r}\n");
    }
    assert_eq!(mismatches, 0, "{what}: {mismatches} mismatches");
}

#[test]
fn suite_inputs_match_c() {
    let suite = suite_inputs();
    assert!(suite.len() > 300, "yaml-test-suite not found ({} inputs)", suite.len());
    let inputs: Vec<Vec<u8>> = suite.into_iter().map(|(_, d)| d).collect();
    let (n, m, r) = compare(&inputs);
    report("yaml-test-suite in.yaml", n, m, &r);
}

#[test]
fn stress_inputs_match_c() {
    let inputs = stress_inputs();
    let (n, m, r) = compare(&inputs);
    report("hand-written stress inputs", n, m, &r);
}

fn mutants(seed: u64, count: usize) -> Vec<Vec<u8>> {
    let mut rng = Rng(seed);
    let mut bases: Vec<Vec<u8>> = suite_inputs().into_iter().map(|(_, d)| d).collect();
    bases.extend(stress_inputs().into_iter().filter(|b| b.len() < 4000));
    (0..count)
        .map(|_| {
            let base = bases[rng.below(bases.len())].clone();
            mutate(&mut rng, &base)
        })
        .collect()
}

#[test]
fn mutants_of_suite_match_c() {
    let inputs = mutants(0x9E37_79B9_7F4A_7C15, 40_000);
    let (n, m, r) = compare(&inputs);
    report("mutants (seed 1)", n, m, &r);
}

#[test]
fn mutants_of_suite_match_c_seed2() {
    let inputs = mutants(0xD1B5_4A32_D192_ED03, 40_000);
    let (n, m, r) = compare(&inputs);
    report("mutants (seed 2)", n, m, &r);
}

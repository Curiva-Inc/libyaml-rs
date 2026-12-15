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
    assert!(
        suite.len() > 300,
        "yaml-test-suite not found ({} inputs)",
        suite.len()
    );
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

/// Every scanner error problem string of scanner.c must be reached by the corpus (so the comparison above
/// really exercises each error path).
#[test]
fn corpus_reaches_every_scanner_error() {
    const PROBLEMS: &[&str] = &[
        "block sequence entries are not allowed in this context",
        "could not find expected ':'",
        "could not find expected directive name",
        "did not find URI escaped octet",
        "did not find expected '!'",
        "did not find expected alphabetic or numeric character",
        "did not find expected comment or line break",
        "did not find expected digit or '.' character",
        "did not find expected hexdecimal number",
        "did not find expected tag URI",
        "did not find expected version number",
        "did not find expected whitespace",
        "did not find expected whitespace or line break",
        "did not find the expected '>'",
        "found a tab character that violates indentation",
        "found a tab character where an indentation space is expected",
        "found an incorrect leading UTF-8 octet",
        "found an incorrect trailing UTF-8 octet",
        "found an indentation indicator equal to 0",
        "found character that cannot start any token",
        "found extremely long version number",
        "found invalid Unicode character escape code",
        "found unexpected ':'",
        "found unexpected document indicator",
        "found unexpected end of stream",
        "found unexpected non-alphabetical character",
        "found unknown directive name",
        "found unknown escape character",
        "mapping keys are not allowed in this context",
        "mapping values are not allowed in this context",
    ];
    let mut inputs: Vec<Vec<u8>> = suite_inputs().into_iter().map(|(_, d)| d).collect();
    inputs.extend(stress_inputs());
    inputs.extend(mutants(0x9E37_79B9_7F4A_7C15, 40_000));
    let mut seen = std::collections::HashSet::new();
    for (i, input) in inputs.iter().enumerate() {
        for line in rust_dump(input, i).lines() {
            if let Some(rest) = line.strip_prefix("E kind=3 problem=\"") {
                if let Some(end) = rest.find("\" offset=") {
                    seen.insert(rest[..end].to_string());
                }
            }
        }
    }
    let missing: Vec<&&str> = PROBLEMS.iter().filter(|p| !seen.contains(**p)).collect();
    eprintln!(
        "scanner error paths reached: {}/{}; missing: {missing:?}",
        PROBLEMS.len() - missing.len(),
        PROBLEMS.len()
    );
    assert!(missing.is_empty(), "error paths never reached: {missing:?}");
}

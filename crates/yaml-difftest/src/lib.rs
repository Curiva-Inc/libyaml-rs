//! Differential testing of the Rust port (`yaml`) against the original C library (`yaml-oracle`).
//!
//! * [`corpus`]: the inputs (yaml-test-suite, the C repository's inputs, edge cases, re-encodings).
//! * [`mutate`]: the deterministic seeded mutator.
//! * [`eventgen`]: event streams, documents and option grids for the emitter comparisons.
//! * [`compare`]: the comparison functions (tokens, events, load, emit, dump, reader).
//! * [`harness`]: panic guard, saved findings, the parallel stage runner with its summary line.
//! * [`traits`]: `YamlParser` / `YamlEmitter`, implemented for both the port and the oracle.
//!
//! Environment: `YAML_DIFFTEST_MUTANTS` (number of mutants, default 20000), `YAML_DIFFTEST_EMIT_CASES` (emit/dump
//! cases, default 40000), `YAML_DIFFTEST_EXHAUSTIVE=1` (full emitter option grid), `YAML_DIFFTEST_SEED`.

pub mod compare;
pub mod corpus;
pub mod eventgen;
pub mod harness;
pub mod kat;
pub mod mutate;
pub mod traits;

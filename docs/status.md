# libyaml-rs: full status record

This is the detailed record of what is ported, how each part was checked against the original C code, the known
gaps, and how to run every test suite. The short introduction is the [README](../README.md). Paths below are
relative to the repository root. The text is the previous README, unchanged except for the targets of the links to
`PORTING.md` and `docs/deviations.md`.

A Rust port of [libyaml](https://github.com/yaml/libyaml) 0.2.5 (tag `0.2.5`, commit
`2c891fc7a770e8ba2fec34fc6b545c672beb37e6`, MIT licence, see `LICENSE.libyaml`). The aim is *behavioural equality*
with the C library: the same token stream, event stream (with marks), document tree, emitted bytes, and the same
error kind, `problem` string, `context` string and marks for every input. The method is differential testing against
the original C code, which is compiled into the test binaries (never shipped).

Conventions for contributors are in [`PORTING.md`](../PORTING.md). Known differences from the C are in
[`docs/deviations.md`](deviations.md).

## What is Rust and what is not

| Part | Language | Notes |
| --- | --- | --- |
| `crates/yaml` | Rust, `#![forbid(unsafe_code)]`, no dependencies | The port: reader, scanner, parser, loader, emitter, writer, dumper. This is the library. |
| `crates/yaml-capi` | Rust with `unsafe`, depends on `libc` | The C ABI (`libyaml_rs.a` / `libyaml_rs.so`) that exports every function of `yaml.h`; the header in `crates/yaml-capi/include/yaml.h` is the unmodified original. It uses `libc` for `malloc`/`free` and `FILE *` I/O. It is the only crate that depends on `libc`. |
| `crates/yaml-tools` | Rust, `forbid(unsafe_code)`, std only | Ports of the programs in libyaml's `tests/` directory (`run-scanner`, `run-parser`, ..., `test-reader`, `test-version`). |
| `crates/yaml-fuzz` | Rust, std only | Seeded fuzz loops (no fuzzing engine). |
| `crates/xtask` | Rust, std only | All scripting (`cargo xtask ...`); no shell scripts. |
| `crates/yaml-oracle` | **C** (original libyaml 0.2.5, symbols renamed `c_yaml_*`) built by `cc`, plus Rust FFI wrappers | Test oracle. Not part of the port; needs `oracle/libyaml` (see below). Compiled with `-DNDEBUG`. |
| `crates/yaml-difftest` | Rust, uses the oracle | Differential comparisons and corpus generators. |
| `oracle/libyaml` | C, git-ignored, read-only | The original source, fetched by `cargo xtask fetch-oracle`. |
| `third_party/yaml-test-suite` | data, git-ignored | The yaml-test-suite `data` branch, fetched by `cargo xtask fetch-testsuite`. Used as a corpus. |

Nothing in the shipped libraries (`yaml`, `yaml-capi`) links the original C code. The C appears only in
`yaml-oracle` (tests) and in tests that compile the original sources next to the Rust library.

Module paths of `crates/yaml/src` mirror the C tree (`api.rs` = `api.c`, `reader.rs`, `scanner.rs`, `parser.rs`,
`loader.rs`, `emitter.rs`, `writer.rs`, `dumper.rs`; `types.rs` = the types of `yaml.h`). Functions keep their C order
and carry a `// C: file:line` pointer.

## Using the library

```rust
use yaml::{EventData, Parser};

let mut parser = Parser::new();
parser.set_input_string(b"- a\n- b\n");
loop {
    let event = parser.parse().unwrap();
    if event.data == EventData::None { break; }
    println!("{:?}", event.data);
}
```

From C: build `crates/yaml-capi` (`cargo build --release -p yaml-capi`), include
`crates/yaml-capi/include/yaml.h`, and link `target/release/libyaml_rs.a` (or `.so`) in place of libyaml. Static
linking needs `-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`.

## Running things

All commands from the repository root. The host is expected to be Linux with a C compiler (`cc`), `git` and `nm`.

```
cargo xtask fetch-oracle        # original C libyaml 0.2.5 -> oracle/libyaml (verified against the pinned commit)
cargo xtask fetch-testsuite     # yaml-test-suite data branch -> third_party/yaml-test-suite
cargo test --workspace          # unit, integration and differential tests (needs oracle/libyaml; the tests that
                                #   use the yaml-test-suite fail with a message when it is missing)
cargo test -p yaml-difftest --release   # Rust vs original C: tokens, events, load, reader, emit, dump over the corpus
                                #   and 20000 fixed-seed mutants (about 40 s)
cargo test -p yaml-capi         # struct layouts, exported symbols, C programs against the Rust library and the C
cargo xtask build-c             # original C library + its tests/*.c programs -> target/c-ref
cargo xtask build-capi-tests    # the same C programs linked unchanged against yaml-capi -> target/c-rs
cargo xtask upstream-tests      # libyaml's test programs three ways (C, C on yaml-capi, Rust ports) [--quick]
cargo xtask fuzz [N]            # fuzz loops, N iterations per target (default 100000), fixed seeds
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

### Fuzzing

`cargo xtask fuzz N` builds `yaml-fuzz` with the `fuzzcheck` profile (release optimisation plus integer-overflow checks
and debug assertions, so an overflow that C wraps silently and the port is meant to wrap with `wrapping_*` becomes a
panic) and runs three targets over four fixed seeds each, in parallel:

* `parser`: scanner, parser, loader and the reader on mutated inputs (yaml-test-suite `in.yaml` files plus built-in
  seeds; byte flips, splices, repeats, long scalars, re-encoding), with chunked and failing input handlers. Checks
  termination, balanced collection events and valid node indices.
* `emitter`: events parsed from the inputs, random (partly invalid) event streams and random documents (shared nodes,
  cycles), with random emitter options and output sinks (full string buffers, failing writers).
* `roundtrip`: events -> emit -> reparse and document -> dump -> reload must give the same structure, anchors,
  aliases, values and explicit tags (styles, implicit flags and encodings may change). libyaml itself does not
  round-trip every stream; a failure that the original C library reproduces byte for byte is counted separately
  ("identical to the C library") and is not a port bug. Any other failure is reported as a mismatch.

Last full run (`cargo xtask fuzz 700000`, 2026-12-15, `fuzzcheck` profile): 2,100,000 iterations (700,000 per target,
four seeds each), 0 panics, 0 hangs, 0 round-trip mismatches; 1,259,974 round trips compared, 2,840 of them fail the
same way in the original C library (byte-identical output). Wall time 4m55s on a heavily loaded 20-core host.

Every iteration has a watchdog (a hang aborts the run and saves the input), a panic is caught and saved. Any panic, hang
or mismatch makes the command exit non-zero. Findings go to `target/fuzz-findings/`. A single target can be run with
`cargo run --profile fuzzcheck -p yaml-fuzz -- roundtrip --iterations 100000 --seed 1`.

## The equality guarantee and what actually backs it

The claim is *tested equality*, not proof. What is compared against the original C library, and how:

* **Scanner, parser, loader**: token streams, event streams, document trees, error kind / problem / context / marks,
  and the behaviour of further calls after an error or the end of the stream, over the yaml-test-suite inputs and
  seeded mutations (`crates/yaml/tests/scanner_diff.rs`, `crates/yaml-difftest`).
* **Emitter, writer, dumper**: emitted bytes, per-event results and error state over event streams derived from the
  test suite crossed with an emitter option grid, plus hand-written and generated streams
  (`crates/yaml/tests/emitter_*.rs`, `crates/yaml-difftest`).
* **C ABI**: struct layouts against the C compiler, every `YAML_DECLARE` function (and the exported internals) present
  in the static and the shared library, and C programs compiled unchanged against `yaml.h` and run against both the
  port and the original C source with byte-identical output (`crates/yaml-capi/tests`): events and errors on 40+
  inputs, token scanning, document loading, the document-building API, emitting with options, custom read handlers
  that return one byte per call or fail after N bytes, custom write handlers, `FILE *` input and output, and
  parse -> load -> modify -> dump with four emitter configurations.
* **Upstream tests**: the programs of libyaml's `tests/` directory built three ways (C; the same C programs linked to
  `yaml-capi`; the Rust ports in `yaml-tools`), compared over upstream's own test list, the yaml-test-suite and a
  generated corpus (`cargo xtask upstream-tests`).

Last full runs (2026-12-15): `cargo test -p yaml-difftest --release` 0 mismatches in every stage, including
20,000 fixed-seed mutants each through the whole-input token/event/load comparison, the chunked/failing-reader
comparison and the reader comparison, plus 20,000 mutated event streams and 20,000 mutated documents through
emit/dump. `cargo xtask upstream-tests`: 94,207 program runs x 3 implementations, 94,207 identical, 0 different
(233 where the C reference itself aborts and the other two abort the same way). The yaml-test-suite cases that fail
in the "latest" snapshot fail identically in C, C-on-capi and Rust.

Coverage limits, stated plainly:

* The inputs are the yaml-test-suite, the C repository's own inputs, hand-written edge cases and seeded mutations of
  them. Equality outside that set is expected, not demonstrated. Rerun with other seeds to widen it
  (`YAML_DIFFTEST_SEED`, `YAML_DIFFTEST_MUTANTS`, `YAML_DIFFTEST_EMIT_CASES`; see `crates/yaml-difftest/src/lib.rs`).
* The oracle is compiled with `-DNDEBUG`, so inputs on which the real C library asserts (API misuse) are not
  comparable. Where the C asserts the port returns failure or does nothing.
* The fuzz loops check "no panic, no hang, no overflow, round trips hold or match the C"; they do not compare every
  output with the C (that is the differential tests' job).
* Behaviour that depends on process memory (allocation failure, stack exhaustion, uninitialised reads) is not
  reproduced; see below.

## Known gaps and deviations

The complete list is in [`docs/deviations.md`](deviations.md). In short:

* Memory-limit and allocation-failure paths are not reproduced: Rust aborts on out-of-memory, so `YAML_MEMORY_ERROR`
  from the C is unreachable. The C API's `yaml_malloc` family still exists in `yaml-capi`, backed by `libc`.
* Nesting depth: libyaml 0.2.5 has no depth limit in the scanner, parser or loader and neither does the port (they
  use explicit stacks, no recursion; flow nesting is quadratic in time in both). The C dumper recurses once per level and overflows the C stack on very deep
  documents; the port's dumper is iterative and emits the same events, so it succeeds where the C would crash.
* Strings are Rust `String`s for anchors, scalar values and tag-directive handles, so the C's
  `yaml_check_utf8`-accepted but non-UTF-8 strings (encoded surrogates, code points above U+10FFFF) are refused by the
  constructors and the emitter. Tags and tag prefixes are byte strings and keep the C check.
* Inputs on which the C loops forever or reads past a buffer (non-lead bytes in emitter strings, buffers too small for
  decoded characters) are handled instead; see the `DEVIATION` comments.
* A panic inside the port is caught at the C boundary in `yaml-capi` and reported as `YAML_MEMORY_ERROR` with problem
  `"internal error: panic"`. No panic has been found by the fuzz loops, so this path is a safety net.
* C `assert`s become `debug_assert!` in `yaml` and failure/no-op returns in `yaml-capi`.
* `yaml-capi`: `yaml_emitter_emit` consumes the event's strings (the C leaves the struct as it was); `yaml_parser_fetch_more_tokens`
  only reports whether the parser is error-free because the token queue is private to the Rust scanner.

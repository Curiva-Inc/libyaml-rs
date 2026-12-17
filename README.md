# libyaml-rs

A Rust port of [libyaml](https://github.com/yaml/libyaml) 0.2.5, the C library for reading and writing YAML 1.1:
scanner, parser, document loader, emitter and dumper, plus a C ABI and ports of libyaml's test programs.

- **No dependencies, no `unsafe`.** The library crate uses only the Rust standard library and is
  `#![forbid(unsafe_code)]`. No C is compiled in a normal build.
- **Same behaviour as the C library.** The aim is the same tokens, events, positions, document trees, emitted
  bytes and error messages as libyaml, checked by running both on the same inputs. See [Status](#status).
- **Same API as the C library.** `yaml_parser_parse` is `Parser::parse`, `yaml_emitter_emit` is `Emitter::emit`,
  and so on.

Like libyaml, this is a YAML *processor*: it gives you tokens, events or a tree of string nodes and writes them
back. It does not map YAML onto Rust types, and it does not decide that `42` is an integer.

## Install

```toml
[dependencies]
curiva-libyaml = "0.1"
```

The package is `curiva-libyaml`; the library inside it is named `yaml`, so code says `use yaml::...`.

## Quick start

```rust
use yaml::{Emitter, Parser};

fn main() -> Result<(), yaml::Error> {
    // Load a document tree (or read events one by one with `parser.parse()`).
    let mut parser = Parser::new();
    parser.set_input_string(b"name: demo\nports: [80, 443]\n");
    let document = parser.load()?.expect("one document");
    println!("{} nodes", document.nodes.len());

    // Write it back.
    let mut emitter = Emitter::new();
    emitter.set_output_string(usize::MAX);
    emitter.dump(document)?;
    emitter.close()?;
    print!("{}", String::from_utf8_lossy(emitter.output_string()));
    Ok(())
}
```

## What to use for what

| Task | Start at | Example |
|---|---|---|
| Read tokens or events, with positions | `Parser::scan`, `Parser::parse` | `parse_events` |
| Load documents as node trees (aliases resolved) | `Parser::load`, `Document`, `Node` | `load_document` |
| Write YAML from events | `Event::scalar` and the other constructors, `Emitter::emit` | `emit_events` |
| Build a tree and write it | `Document::add_scalar`, `add_sequence`, `add_mapping`, `Emitter::dump` | `build_document` |
| Reformat: indent, width, canonical, flow style | `Emitter::set_indent`, `set_width`, `set_canonical`, ... | `reformat` |
| Report errors with line and column | `yaml::Error`: `kind`, `problem`, `problem_mark`, `context` | `error_report` |

The examples are in `crates/yaml/examples`. Each runs with no arguments; all but `build_document` also take a file:

```
cargo run -p curiva-libyaml --example parse_events
cargo run -p curiva-libyaml --example reformat -- --canonical --indent 4 file.yaml
cargo doc -p curiva-libyaml --no-deps --open     # API documentation
```

Malformed input is returned as an `Err(yaml::Error)`, not as a panic. Input may be UTF-8 or UTF-16 (detected from
the byte order mark); output is UTF-8 or, on request, UTF-16.

## Command-line tools

`crates/yaml-tools` has ports of the programs in libyaml's `tests/` directory, with the same output as the C ones:

```
cargo run --release -p yaml-tools --bin run-parser-test-suite -- file.yaml    # events, yaml-test-suite notation
cargo run --release -p yaml-tools --bin example-reformatter -- --canonical < file.yaml
cargo run --release -p yaml-tools --bin example-deconstructor < file.yaml     # the events as a YAML document
```

Also there: `run-scanner`, `run-parser`, `run-loader`, `run-emitter`, `run-dumper`, `run-emitter-test-suite`,
`example-reformatter-alt`, `example-deconstructor-alt`, `test-version`, `test-reader`.
To use the port from C, link `crates/yaml-capi` in place of libyaml: see [docs/status.md](docs/status.md).

## Repository layout

| Crate | What it is |
|---|---|
| `crates/yaml` | The library: reader, scanner, parser, loader, emitter, writer, dumper |
| `crates/yaml-capi` | C ABI library `libyaml_rs` exporting every function of `yaml.h` (the only crate with `unsafe` and `libc`) |
| `crates/yaml-tools` | Ports of libyaml's test and example programs |
| `crates/yaml-oracle` | The original C library built for tests only, symbols renamed `c_yaml_*` |
| `crates/yaml-difftest` | Tests that run the port and the C library on the same inputs and compare |
| `crates/yaml-fuzz` | Seeded fuzz loops |
| `crates/xtask` | Scripting: `cargo xtask ...` |

## Tests

```
cargo test --release -p curiva-libyaml --test api_roundtrip    # public API tests; nothing to download
cargo test --release -p curiva-libyaml --doc                   # the examples in the documentation
```

Every other test compares with the original C library and needs its source, a C compiler and `git`:

```
cargo xtask fetch-oracle        # libyaml 0.2.5 at the pinned commit -> oracle/libyaml
cargo xtask fetch-testsuite     # yaml-test-suite -> third_party/yaml-test-suite
cargo test --workspace
```

## Status

- All of libyaml 0.2.5 is ported: reader (UTF-8, UTF-16), scanner, parser, loader, emitter, writer, dumper and
  the public API of `yaml.h`.
- Equality with the C library is tested, not proved. The comparison runs (yaml-test-suite, libyaml's own tests,
  seeded mutations, fuzz loops) were done on aarch64 Linux; counts per area and what was **not** checked are in
  [docs/status.md](docs/status.md).
- On macOS (Apple silicon) the API tests, the documentation tests, the examples and the tools shown above were
  run and pass. The comparison tests were not run there, so treat macOS as unverified against the C library.
- Known differences from the C library (no allocation-failure paths, strings must be valid UTF-8, C assertions
  become error returns) are listed in [docs/deviations.md](docs/deviations.md).

More detail: [docs/status.md](docs/status.md) (full record and every test command),
[PORTING.md](PORTING.md) (conventions for contributors).

## Licence

MIT, as libyaml. `LICENSE.libyaml` carries the original copyright notice.

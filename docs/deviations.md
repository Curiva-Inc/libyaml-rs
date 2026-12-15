# Deviations from libyaml 0.2.5

The port aims at identical observable behaviour. This file lists every place where it is known not to be, and the
places where the C is undefined, asserts, or depends on process memory. Each deviation in the source is marked with a
`DEVIATION` comment; `grep -rn DEVIATION crates` should match this list.

Items are grouped by cause. "Port" means the `yaml` crate, "C ABI" means `yaml-capi`.

## 1. Allocation and resource limits

* **Allocation failure is not reproduced.** Rust aborts the process on out-of-memory, so the C `YAML_MEMORY_ERROR`
  paths (every `yaml_malloc` / `yaml_realloc` / `yaml_strdup` failure, stack/queue/string extension failure) are
  unreachable in the port and in the C ABI. The `STACK_LIMIT` (`INT_MAX - 1`) checks of the C document stacks are kept
  where they are observable in the loader. The `yaml_malloc` family exported by the C ABI forwards to `libc`.
* **Lists that the C grows with `STACK_EXTEND` / `QUEUE_EXTEND` simply grow** (`Vec`), so the C's initial sizes and
  doubling are not visible.

## 2. Nesting depth and stack use

* libyaml 0.2.5 has **no nesting limit** in the scanner, parser or loader (`grep -rni nesting oracle/libyaml/src`
  finds nothing) and the port has none either. The port's scanner, parser, loader and emitter use explicit
  stacks and do not recurse per level, so depth is limited by memory only. Parsing very deep *flow* nesting
  (`[[[[...`) is quadratic in time in both the C and the port: the C's `yaml_parser_stale_simple_keys` walks the whole
  simple-key stack for every token, and the port mirrors it. A 30000-level input took 5.7 s (C) and 4.1 s (port) for
  `run-parser` on one loaded machine; do not treat the port as faster, it is equivalent.
* **Dumper**: the C `yaml_emitter_anchor_node` and `yaml_emitter_dump_node` recurse once per nesting level and overflow
  the C stack on deep documents. The port's `dumper.rs` walks the document with an explicit stack in the same order,
  so the events are identical and a deep document that crashes the C dumps successfully.

## 3. Behaviour where the C is undefined or does not terminate

* **Emitter strings that are not valid UTF-8** (`emitter.rs`, `writer.rs`): the C `COPY`/`WRITE` macros take the width
  from the lead byte; a byte that is not a lead byte has width 0, so the C never advances and loops forever. The port
  copies such a byte as one byte (emitter) or skips it (writer, unreachable because the writer only sees emitter
  output). A character truncated by the end of the string is cut there; the C reads past the end of the string.
* **Reader buffer too small** (`reader.rs`): the C would write past the end of the raw/decoded buffer if it were too
  small for the characters decoded in one step. That cannot happen for the lengths the library itself asks for; the
  port stops decoding instead of writing out of bounds.
* **Look-ahead past the decoded input**: the C scanner reads a few bytes past the last decoded character. The port's
  buffer is a fixed `INPUT_BUFFER_SIZE` vector managed like the C buffer (same compaction), zero-filled once, so it
  sees the same bytes as a zeroed C buffer. The C leaves that region uninitialised; the oracle used for testing zeroes
  it too (`yaml-oracle`), so equality is established against a zero-initialised C buffer.
* **API misuse** (`assert` in the C): setting the input or output twice, parsing without input, closing an emitter that
  was never opened or flushing before the stream started, invalid node ids, NULL arguments. The C aborts (or crashes
  when built with `NDEBUG`). The port uses `debug_assert!` (so debug builds panic) and in release builds, and always in
  the C ABI, returns failure or does nothing. Example: `yaml_emitter_close` on an unopened emitter aborts in the C
  (`Assertion emitter->opened failed`, verified) and returns 0 in the C ABI.
* **Calls after an error or after the end of the stream**: the port repeats the C's behaviour (the old error stays,
  `yaml_parser_load` after an error returns failure) as seen from a C built with `NDEBUG`. Built without `NDEBUG` the C
  would abort on `assert(event.type == YAML_DOCUMENT_START_EVENT)` in `yaml_parser_load`; that case is not comparable.
* **Document ownership after a failed dump**: the C frees part of the document on a failed `yaml_emitter_dump` and
  leaves the rest in the caller's struct, so calling `yaml_document_delete` afterwards double-frees (verified under
  AddressSanitizer). The C ABI always deletes and zeroes the document inside `yaml_emitter_dump` (success or failure),
  so a later `yaml_document_delete` is harmless there. A C program that is correct for the C library (does not touch a
  document after handing it to `yaml_emitter_dump`) behaves identically.

## 4. Types (the Rust API and the C ABI)

* **Strings are Rust `String`s** for anchors, scalar values and tag-directive handles. A byte string that the C
  `yaml_check_utf8` accepts but that is not valid UTF-8 (an encoded surrogate U+D800..U+DFFF, a code point above
  U+10FFFF) cannot be represented, so the C ABI constructors (`yaml_scalar_event_initialize`, `yaml_alias_event_initialize`,
  `yaml_document_add_scalar`, ...) return 0, and `yaml_emitter_emit` / `yaml_emitter_dump` fail with an emitter error.
  The C accepts these strings and writes them out. In the port's own API the same strings are impossible by
  construction (`&str`).
* **Tags and tag prefixes are byte strings** and keep the C check only. Like the C, tags, tag handles and prefixes are
  C strings: an embedded NUL ends them where the C code compares or copies with `strlen`/`strcmp`.
* **Booleans**: the `implicit`, `plain_implicit` and `quoted_implicit` flags are `bool` in the Rust API; the C ABI
  converts a non-zero C `int` to true.

## 5. C ABI only

* **Parser and emitter structs**: `yaml_parser_t` and `yaml_emitter_t` have the C layout (verified against the C
  compiler by `tests/layout.rs`), but the real state is a boxed Rust object whose address is kept in an otherwise
  unused slot (`parser->tokens.start`, `emitter->events.start`). The public result fields (`error`, `problem`,
  `problem_offset`, `problem_value`, `problem_mark`, `context`, `context_mark`, `mark`, the `stream_end_produced` /
  `eof` style flags exposed by the header) are copied into the C struct after every call. Private fields that mirror
  Rust state (`raw_buffer`, `tokens`, `indents`, `states`, `marks`, `simple_keys`, the emitter's `states`, `events`,
  `indents`, `tag_directives`, `anchor_data`, ...) are not populated; a C program that reads them sees zeros. The
  exported internals that `tests/test-reader.c` needs (`yaml_parser_update_buffer`, buffer pointers) are provided;
  `yaml_parser_fetch_more_tokens` only reports whether the parser is error-free because the token queue is private to
  the Rust scanner.
* **Panic safety**: a panic inside the port is caught at the boundary; the call returns 0 (or does nothing), the
  parser/emitter error becomes `YAML_MEMORY_ERROR` with problem `"internal error: panic"`, and every later call on that
  object fails the same way. The C has no such error. No panic has been found by the fuzz loops (2.1 million
  iterations, see `README.md`), so this is a safety net.
* **`yaml_emitter_emit` consumes the event**: the event's strings are freed and its payload zeroed (`type` and the
  marks stay readable). The C emitter takes ownership of the strings as well but leaves the struct bytes as they were.
  A correct C caller does not touch the event after `yaml_emitter_emit`, so this is not observable.
* **`FILE *` I/O** uses the C library's `fread`/`fwrite` through `libc`; a `FILE *` opened by the caller is never closed
  by the library, as in the C.
* The version functions report 0.2.5 (`yaml_get_version`, `yaml_get_version_string`), from `yaml::get_version*`.

## 6. Things that are *not* deviations (checked against the C)

libyaml does not round-trip every stream, and the port reproduces that. The round-trip fuzz target
(`cargo xtask fuzz`, target `roundtrip`) re-runs every failing case through the original C library and counts it as
"identical to the C library" only when the C emits the same bytes. Examples seen: a folded (`>`) scalar whose
continuation line begins with text such as `%YAML` is re-read with a different line break; an empty plain scalar as the
only node of an implicit document is emitted as nothing, so the document is gone on reload; event streams
that are damaged on purpose by the generator (a missing or duplicated event) can still be accepted by the emitter and
reparse with different document or stream end events. A scalar
that needs quoting although only `plain_implicit` is set is written with the non-specific tag `!` (the round-trip
check accepts a missing tag or `!` there). None of these is a port bug; in the 2.1 million iteration run about 2800
such cases were found and every one was byte-identical to the C.

## 7. Testing limits that follow from the above

* The oracle (original C) is built with `-DNDEBUG`; inputs on which the C asserts are excluded from comparison.
* No test compares behaviour under allocation failure or stack exhaustion.
* Memory safety of the port is by construction (`forbid(unsafe_code)` in `crates/yaml`); memory safety of `yaml-capi`
  rests on the C API contracts and on the tests listed in `README.md`, not on a proof.

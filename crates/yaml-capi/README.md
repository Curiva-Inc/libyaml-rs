# yaml-capi

C ABI over the `yaml` crate. Library name `yaml_rs` (`libyaml_rs.a`, `libyaml_rs.so`, rlib). It exports every function
of libyaml 0.2.5's `yaml.h` plus the internals the C library exports (`yaml_malloc`, `yaml_realloc`, `yaml_free`,
`yaml_strdup`, `yaml_parser_update_buffer`, `yaml_parser_fetch_more_tokens`, `yaml_string_extend`,
`yaml_string_join`, `yaml_stack_extend`, `yaml_queue_extend`). `include/yaml.h` is the unmodified original header;
C programs compile against it unchanged.

`yaml_parser_t` / `yaml_emitter_t` are the C structs; the real state is a boxed Rust object whose address is kept in
an unused slot (`parser->tokens.start`, `emitter->events.start`) and the public result fields are copied into the C
struct after every call. Documents use the C layout directly (`nodes.start/top`, `items`, `pairs`).

## DEVIATION from the C library

* Anchors, scalar values and tag-directive handles are Rust `String`s. Strings that the C `yaml_check_utf8` accepts
  but that are not valid UTF-8 (encoded surrogates, code points above U+10FFFF) are rejected: constructors return 0;
  `yaml_emitter_emit` / `yaml_emitter_dump` fail with an emitter error. Tags and tag prefixes are byte strings and keep
  the C check only.
* A panic inside the port is caught at the boundary: the call returns 0 and the parser/emitter error becomes
  `YAML_MEMORY_ERROR` with problem `"internal error: panic"`.
* Where the C `assert`s (second `set_input`, invalid node ids, NULL arguments, parsing without input) the port
  returns 0 / does nothing.
* Allocation failure aborts instead of `YAML_MEMORY_ERROR`.
* `yaml_emitter_emit` frees the event's strings and zeroes its payload (the C leaves the struct as it was) but keeps
  `type` and the marks readable.
* `yaml_parser_fetch_more_tokens` only reports whether the parser is error-free (the token queue is private to the
  Rust scanner).

## Tests

`cargo test -p yaml-capi`: struct layouts vs the C compiler, exported symbols (`nm`), and C smoke programs
(`tests/c/*.c`) whose output against the port is compared byte for byte with the same programs built against the
original C library (`oracle/libyaml`), plus the upstream `test-reader.c` and `test-version.c`.

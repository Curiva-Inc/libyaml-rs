//! Raw declarations of the C library (symbols renamed `c_yaml_*`) and `#[repr(C)]` mirrors of its structs.
//! The layouts are copied from include/yaml.h and checked against the C compiler's `sizeof`/`offsetof` by the
//! `layout` test.
#![allow(non_camel_case_types, dead_code)]

use std::os::raw::{c_char, c_int, c_void};

pub type yaml_char_t = u8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct yaml_mark_t {
    pub index: usize,
    pub line: usize,
    pub column: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct yaml_version_directive_t {
    pub major: c_int,
    pub minor: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_tag_directive_t {
    pub handle: *mut yaml_char_t,
    pub prefix: *mut yaml_char_t,
}

// ---- tokens ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokStreamStart {
    pub encoding: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokValue {
    pub value: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokTag {
    pub handle: *mut yaml_char_t,
    pub suffix: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokScalar {
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokVersion {
    pub major: c_int,
    pub minor: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokTagDirective {
    pub handle: *mut yaml_char_t,
    pub prefix: *mut yaml_char_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union TokenUnion {
    pub stream_start: TokStreamStart,
    pub alias: TokValue,
    pub anchor: TokValue,
    pub tag: TokTag,
    pub scalar: TokScalar,
    pub version_directive: TokVersion,
    pub tag_directive: TokTagDirective,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_token_t {
    pub type_: u32,
    pub data: TokenUnion,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- events ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvTagDirectives {
    pub start: *mut yaml_tag_directive_t,
    pub end: *mut yaml_tag_directive_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvDocumentStart {
    pub version_directive: *mut yaml_version_directive_t,
    pub tag_directives: EvTagDirectives,
    pub implicit: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvDocumentEnd {
    pub implicit: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvAlias {
    pub anchor: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvScalar {
    pub anchor: *mut yaml_char_t,
    pub tag: *mut yaml_char_t,
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub plain_implicit: c_int,
    pub quoted_implicit: c_int,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EvCollectionStart {
    pub anchor: *mut yaml_char_t,
    pub tag: *mut yaml_char_t,
    pub implicit: c_int,
    pub style: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union EventUnion {
    pub stream_start: TokStreamStart,
    pub document_start: EvDocumentStart,
    pub document_end: EvDocumentEnd,
    pub alias: EvAlias,
    pub scalar: EvScalar,
    pub sequence_start: EvCollectionStart,
    pub mapping_start: EvCollectionStart,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_event_t {
    pub type_: u32,
    pub data: EventUnion,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- documents ----

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct yaml_node_pair_t {
    pub key: c_int,
    pub value: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeScalar {
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeItems {
    pub start: *mut c_int,
    pub end: *mut c_int,
    pub top: *mut c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeSequence {
    pub items: NodeItems,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodePairs {
    pub start: *mut yaml_node_pair_t,
    pub end: *mut yaml_node_pair_t,
    pub top: *mut yaml_node_pair_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeMapping {
    pub pairs: NodePairs,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union NodeUnion {
    pub scalar: NodeScalar,
    pub sequence: NodeSequence,
    pub mapping: NodeMapping,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_node_t {
    pub type_: u32,
    pub tag: *mut yaml_char_t,
    pub data: NodeUnion,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DocNodes {
    pub start: *mut yaml_node_t,
    pub end: *mut yaml_node_t,
    pub top: *mut yaml_node_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_document_t {
    pub nodes: DocNodes,
    pub version_directive: *mut yaml_version_directive_t,
    pub tag_directives: EvTagDirectives,
    pub start_implicit: c_int,
    pub end_implicit: c_int,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- parser ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Stack3<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub top: *mut T,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Queue4<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub head: *mut T,
    pub tail: *mut T,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Buf4<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub pointer: *mut T,
    pub last: *mut T,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputString {
    pub start: *const u8,
    pub end: *const u8,
    pub current: *const u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union InputUnion {
    pub string: InputString,
    pub file: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct yaml_simple_key_t {
    pub possible: c_int,
    pub required: c_int,
    pub token_number: usize,
    pub mark: yaml_mark_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_alias_data_t {
    pub anchor: *mut yaml_char_t,
    pub index: c_int,
    pub mark: yaml_mark_t,
}

pub type yaml_read_handler_t = unsafe extern "C" fn(
    data: *mut c_void,
    buffer: *mut u8,
    size: usize,
    size_read: *mut usize,
) -> c_int;
pub type yaml_write_handler_t =
    unsafe extern "C" fn(data: *mut c_void, buffer: *mut u8, size: usize) -> c_int;

#[repr(C)]
pub struct yaml_parser_t {
    pub error: u32,
    pub problem: *const c_char,
    pub problem_offset: usize,
    pub problem_value: c_int,
    pub problem_mark: yaml_mark_t,
    pub context: *const c_char,
    pub context_mark: yaml_mark_t,
    pub read_handler: Option<yaml_read_handler_t>,
    pub read_handler_data: *mut c_void,
    pub input: InputUnion,
    pub eof: c_int,
    pub buffer: Buf4<yaml_char_t>,
    pub unread: usize,
    pub raw_buffer: Buf4<u8>,
    pub encoding: u32,
    pub offset: usize,
    pub mark: yaml_mark_t,
    pub stream_start_produced: c_int,
    pub stream_end_produced: c_int,
    pub flow_level: c_int,
    pub tokens: Queue4<yaml_token_t>,
    pub tokens_parsed: usize,
    pub token_available: c_int,
    pub indents: Stack3<c_int>,
    pub indent: c_int,
    pub simple_key_allowed: c_int,
    pub simple_keys: Stack3<yaml_simple_key_t>,
    pub states: Stack3<u32>,
    pub state: u32,
    pub marks: Stack3<yaml_mark_t>,
    pub tag_directives: Stack3<yaml_tag_directive_t>,
    pub aliases: Stack3<yaml_alias_data_t>,
    pub document: *mut yaml_document_t,
}

// ---- emitter ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OutputString {
    pub buffer: *mut u8,
    pub size: usize,
    pub size_written: *mut usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union OutputUnion {
    pub string: OutputString,
    pub file: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AnchorData {
    pub anchor: *mut yaml_char_t,
    pub anchor_length: usize,
    pub alias: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TagData {
    pub handle: *mut yaml_char_t,
    pub handle_length: usize,
    pub suffix: *mut yaml_char_t,
    pub suffix_length: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScalarData {
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub multiline: c_int,
    pub flow_plain_allowed: c_int,
    pub block_plain_allowed: c_int,
    pub single_quoted_allowed: c_int,
    pub block_allowed: c_int,
    pub style: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct yaml_anchors_t {
    pub references: c_int,
    pub anchor: c_int,
    pub serialized: c_int,
}

#[repr(C)]
pub struct yaml_emitter_t {
    pub error: u32,
    pub problem: *const c_char,
    pub write_handler: Option<yaml_write_handler_t>,
    pub write_handler_data: *mut c_void,
    pub output: OutputUnion,
    pub buffer: Buf4<yaml_char_t>,
    pub raw_buffer: Buf4<u8>,
    pub encoding: u32,
    pub canonical: c_int,
    pub best_indent: c_int,
    pub best_width: c_int,
    pub unicode: c_int,
    pub line_break: u32,
    pub states: Stack3<u32>,
    pub state: u32,
    pub events: Queue4<yaml_event_t>,
    pub indents: Stack3<c_int>,
    pub tag_directives: Stack3<yaml_tag_directive_t>,
    pub indent: c_int,
    pub flow_level: c_int,
    pub root_context: c_int,
    pub sequence_context: c_int,
    pub mapping_context: c_int,
    pub simple_key_context: c_int,
    pub line: c_int,
    pub column: c_int,
    pub whitespace: c_int,
    pub indention: c_int,
    pub open_ended: c_int,
    pub anchor_data: AnchorData,
    pub tag_data: TagData,
    pub scalar_data: ScalarData,
    pub opened: c_int,
    pub closed: c_int,
    pub anchors: *mut yaml_anchors_t,
    pub last_anchor_id: c_int,
    pub document: *mut yaml_document_t,
}

extern "C" {
    pub fn c_yaml_get_version_string() -> *const c_char;
    pub fn c_yaml_get_version(major: *mut c_int, minor: *mut c_int, patch: *mut c_int);

    pub fn c_yaml_parser_initialize(parser: *mut yaml_parser_t) -> c_int;
    pub fn c_yaml_parser_delete(parser: *mut yaml_parser_t);
    pub fn c_yaml_parser_set_input_string(
        parser: *mut yaml_parser_t,
        input: *const u8,
        size: usize,
    );
    pub fn c_yaml_parser_set_input(
        parser: *mut yaml_parser_t,
        handler: yaml_read_handler_t,
        data: *mut c_void,
    );
    pub fn c_yaml_parser_set_encoding(parser: *mut yaml_parser_t, encoding: u32);
    pub fn c_yaml_parser_scan(parser: *mut yaml_parser_t, token: *mut yaml_token_t) -> c_int;
    pub fn c_yaml_parser_parse(parser: *mut yaml_parser_t, event: *mut yaml_event_t) -> c_int;
    pub fn c_yaml_parser_load(parser: *mut yaml_parser_t, document: *mut yaml_document_t) -> c_int;
    pub fn c_yaml_parser_update_buffer(parser: *mut yaml_parser_t, length: usize) -> c_int;
    pub fn c_yaml_token_delete(token: *mut yaml_token_t);

    pub fn c_yaml_stream_start_event_initialize(event: *mut yaml_event_t, encoding: u32) -> c_int;
    pub fn c_yaml_stream_end_event_initialize(event: *mut yaml_event_t) -> c_int;
    pub fn c_yaml_document_start_event_initialize(
        event: *mut yaml_event_t,
        version_directive: *mut yaml_version_directive_t,
        tag_directives_start: *mut yaml_tag_directive_t,
        tag_directives_end: *mut yaml_tag_directive_t,
        implicit: c_int,
    ) -> c_int;
    pub fn c_yaml_document_end_event_initialize(event: *mut yaml_event_t, implicit: c_int)
        -> c_int;
    pub fn c_yaml_alias_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const yaml_char_t,
    ) -> c_int;
    pub fn c_yaml_scalar_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const yaml_char_t,
        tag: *const yaml_char_t,
        value: *const yaml_char_t,
        length: c_int,
        plain_implicit: c_int,
        quoted_implicit: c_int,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_sequence_start_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const yaml_char_t,
        tag: *const yaml_char_t,
        implicit: c_int,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_sequence_end_event_initialize(event: *mut yaml_event_t) -> c_int;
    pub fn c_yaml_mapping_start_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const yaml_char_t,
        tag: *const yaml_char_t,
        implicit: c_int,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_mapping_end_event_initialize(event: *mut yaml_event_t) -> c_int;
    pub fn c_yaml_event_delete(event: *mut yaml_event_t);

    pub fn c_yaml_document_initialize(
        document: *mut yaml_document_t,
        version_directive: *mut yaml_version_directive_t,
        tag_directives_start: *mut yaml_tag_directive_t,
        tag_directives_end: *mut yaml_tag_directive_t,
        start_implicit: c_int,
        end_implicit: c_int,
    ) -> c_int;
    pub fn c_yaml_document_delete(document: *mut yaml_document_t);
    pub fn c_yaml_document_add_scalar(
        document: *mut yaml_document_t,
        tag: *const yaml_char_t,
        value: *const yaml_char_t,
        length: c_int,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_document_add_sequence(
        document: *mut yaml_document_t,
        tag: *const yaml_char_t,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_document_add_mapping(
        document: *mut yaml_document_t,
        tag: *const yaml_char_t,
        style: u32,
    ) -> c_int;
    pub fn c_yaml_document_append_sequence_item(
        document: *mut yaml_document_t,
        sequence: c_int,
        item: c_int,
    ) -> c_int;
    pub fn c_yaml_document_append_mapping_pair(
        document: *mut yaml_document_t,
        mapping: c_int,
        key: c_int,
        value: c_int,
    ) -> c_int;

    pub fn c_yaml_emitter_initialize(emitter: *mut yaml_emitter_t) -> c_int;
    pub fn c_yaml_emitter_delete(emitter: *mut yaml_emitter_t);
    pub fn c_yaml_emitter_set_output_string(
        emitter: *mut yaml_emitter_t,
        output: *mut u8,
        size: usize,
        size_written: *mut usize,
    );
    pub fn c_yaml_emitter_set_output(
        emitter: *mut yaml_emitter_t,
        handler: yaml_write_handler_t,
        data: *mut c_void,
    );
    pub fn c_yaml_emitter_set_encoding(emitter: *mut yaml_emitter_t, encoding: u32);
    pub fn c_yaml_emitter_set_canonical(emitter: *mut yaml_emitter_t, canonical: c_int);
    pub fn c_yaml_emitter_set_indent(emitter: *mut yaml_emitter_t, indent: c_int);
    pub fn c_yaml_emitter_set_width(emitter: *mut yaml_emitter_t, width: c_int);
    pub fn c_yaml_emitter_set_unicode(emitter: *mut yaml_emitter_t, unicode: c_int);
    pub fn c_yaml_emitter_set_break(emitter: *mut yaml_emitter_t, line_break: u32);
    pub fn c_yaml_emitter_emit(emitter: *mut yaml_emitter_t, event: *mut yaml_event_t) -> c_int;
    pub fn c_yaml_emitter_open(emitter: *mut yaml_emitter_t) -> c_int;
    pub fn c_yaml_emitter_close(emitter: *mut yaml_emitter_t) -> c_int;
    pub fn c_yaml_emitter_dump(
        emitter: *mut yaml_emitter_t,
        document: *mut yaml_document_t,
    ) -> c_int;
    pub fn c_yaml_emitter_flush(emitter: *mut yaml_emitter_t) -> c_int;

    // shim.c
    pub fn oracle_probe_sizeof_token() -> usize;
    pub fn oracle_probe_sizeof_event() -> usize;
    pub fn oracle_probe_sizeof_node() -> usize;
    pub fn oracle_probe_sizeof_document() -> usize;
    pub fn oracle_probe_sizeof_parser() -> usize;
    pub fn oracle_probe_sizeof_emitter() -> usize;
    pub fn oracle_probe_token_start_mark() -> usize;
    pub fn oracle_probe_event_start_mark() -> usize;
    pub fn oracle_probe_node_start_mark() -> usize;
    pub fn oracle_probe_document_version_directive() -> usize;
    pub fn oracle_probe_document_start_implicit() -> usize;
    pub fn oracle_probe_document_start_mark() -> usize;
    pub fn oracle_probe_parser_problem_mark() -> usize;
    pub fn oracle_probe_parser_context_mark() -> usize;
    pub fn oracle_probe_parser_read_handler() -> usize;
    pub fn oracle_probe_parser_input() -> usize;
    pub fn oracle_probe_parser_eof() -> usize;
    pub fn oracle_probe_parser_buffer() -> usize;
    pub fn oracle_probe_parser_unread() -> usize;
    pub fn oracle_probe_parser_raw_buffer() -> usize;
    pub fn oracle_probe_parser_encoding() -> usize;
    pub fn oracle_probe_parser_mark() -> usize;
    pub fn oracle_probe_parser_tokens() -> usize;
    pub fn oracle_probe_parser_indent() -> usize;
    pub fn oracle_probe_parser_states() -> usize;
    pub fn oracle_probe_parser_state() -> usize;
    pub fn oracle_probe_parser_aliases() -> usize;
    pub fn oracle_probe_parser_document() -> usize;
    pub fn oracle_probe_emitter_write_handler() -> usize;
    pub fn oracle_probe_emitter_output() -> usize;
    pub fn oracle_probe_emitter_buffer() -> usize;
    pub fn oracle_probe_emitter_raw_buffer() -> usize;
    pub fn oracle_probe_emitter_encoding() -> usize;
    pub fn oracle_probe_emitter_line_break() -> usize;
    pub fn oracle_probe_emitter_states() -> usize;
    pub fn oracle_probe_emitter_events() -> usize;
    pub fn oracle_probe_emitter_tag_directives() -> usize;
    pub fn oracle_probe_emitter_indent() -> usize;
    pub fn oracle_probe_emitter_anchor_data() -> usize;
    pub fn oracle_probe_emitter_tag_data() -> usize;
    pub fn oracle_probe_emitter_scalar_data() -> usize;
    pub fn oracle_probe_emitter_opened() -> usize;
    pub fn oracle_probe_emitter_anchors() -> usize;
    pub fn oracle_probe_emitter_document() -> usize;
}

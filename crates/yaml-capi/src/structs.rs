//! `#[repr(C)]` mirrors of every struct, union and enum of `include/yaml.h`, with exactly the C layout.
//!
//! C enums are `int`-sized, so every enum-typed field is a `c_int` and the values are the `*_E` constants below.
//! The anonymous nested structs of the header get names here (`Range2`, `Stack3`, `Buf4`, `Queue4` and the
//! per-member structs of the unions); `tests/layout.rs` checks every size and offset against the C compiler.

#![allow(non_camel_case_types)]

use libc::{c_char, c_int, c_void, FILE};

pub type yaml_char_t = u8;

pub type yaml_read_handler_t = unsafe extern "C" fn(
    data: *mut c_void,
    buffer: *mut u8,
    size: usize,
    size_read: *mut usize,
) -> c_int;
pub type yaml_write_handler_t =
    unsafe extern "C" fn(data: *mut c_void, buffer: *mut u8, size: usize) -> c_int;

// ---- enum values (C: yaml_*_e) -------------------------------------------------------------------------------

pub const YAML_NO_ERROR: c_int = 0;
pub const YAML_MEMORY_ERROR: c_int = 1;
pub const YAML_READER_ERROR: c_int = 2;
pub const YAML_SCANNER_ERROR: c_int = 3;
pub const YAML_PARSER_ERROR: c_int = 4;
pub const YAML_COMPOSER_ERROR: c_int = 5;
pub const YAML_WRITER_ERROR: c_int = 6;
pub const YAML_EMITTER_ERROR: c_int = 7;

pub const YAML_NO_TOKEN: c_int = 0;
pub const YAML_STREAM_START_TOKEN: c_int = 1;
pub const YAML_STREAM_END_TOKEN: c_int = 2;
pub const YAML_VERSION_DIRECTIVE_TOKEN: c_int = 3;
pub const YAML_TAG_DIRECTIVE_TOKEN: c_int = 4;
pub const YAML_DOCUMENT_START_TOKEN: c_int = 5;
pub const YAML_DOCUMENT_END_TOKEN: c_int = 6;
pub const YAML_BLOCK_SEQUENCE_START_TOKEN: c_int = 7;
pub const YAML_BLOCK_MAPPING_START_TOKEN: c_int = 8;
pub const YAML_BLOCK_END_TOKEN: c_int = 9;
pub const YAML_FLOW_SEQUENCE_START_TOKEN: c_int = 10;
pub const YAML_FLOW_SEQUENCE_END_TOKEN: c_int = 11;
pub const YAML_FLOW_MAPPING_START_TOKEN: c_int = 12;
pub const YAML_FLOW_MAPPING_END_TOKEN: c_int = 13;
pub const YAML_BLOCK_ENTRY_TOKEN: c_int = 14;
pub const YAML_FLOW_ENTRY_TOKEN: c_int = 15;
pub const YAML_KEY_TOKEN: c_int = 16;
pub const YAML_VALUE_TOKEN: c_int = 17;
pub const YAML_ALIAS_TOKEN: c_int = 18;
pub const YAML_ANCHOR_TOKEN: c_int = 19;
pub const YAML_TAG_TOKEN: c_int = 20;
pub const YAML_SCALAR_TOKEN: c_int = 21;

pub const YAML_NO_EVENT: c_int = 0;
pub const YAML_STREAM_START_EVENT: c_int = 1;
pub const YAML_STREAM_END_EVENT: c_int = 2;
pub const YAML_DOCUMENT_START_EVENT: c_int = 3;
pub const YAML_DOCUMENT_END_EVENT: c_int = 4;
pub const YAML_ALIAS_EVENT: c_int = 5;
pub const YAML_SCALAR_EVENT: c_int = 6;
pub const YAML_SEQUENCE_START_EVENT: c_int = 7;
pub const YAML_SEQUENCE_END_EVENT: c_int = 8;
pub const YAML_MAPPING_START_EVENT: c_int = 9;
pub const YAML_MAPPING_END_EVENT: c_int = 10;

pub const YAML_NO_NODE: c_int = 0;
pub const YAML_SCALAR_NODE: c_int = 1;
pub const YAML_SEQUENCE_NODE: c_int = 2;
pub const YAML_MAPPING_NODE: c_int = 3;

// ---- generic shapes of the anonymous structs -----------------------------------------------------------------

/// `struct { T *start; T *end; }`
#[repr(C)]
pub struct Range2<T> {
    pub start: *mut T,
    pub end: *mut T,
}

/// `struct { T *start; T *end; T *top; }` (the C `STACK_*` macros).
#[repr(C)]
pub struct Stack3<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub top: *mut T,
}

/// `struct { T *start; T *end; T *pointer; T *last; }` (the C `BUFFER_*` macros).
#[repr(C)]
pub struct Buf4<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub pointer: *mut T,
    pub last: *mut T,
}

/// `struct { T *start; T *end; T *head; T *tail; }` (the C `QUEUE_*` macros).
#[repr(C)]
pub struct Queue4<T> {
    pub start: *mut T,
    pub end: *mut T,
    pub head: *mut T,
    pub tail: *mut T,
}

// Manual impls: `derive` would demand `T: Clone`/`Copy`, but only pointers are stored.
macro_rules! ptr_shape_copy {
    ($($name:ident),*) => {$(
        impl<T> Clone for $name<T> {
            fn clone(&self) -> Self {
                *self
            }
        }
        impl<T> Copy for $name<T> {}
    )*};
}
ptr_shape_copy!(Range2, Stack3, Buf4, Queue4);

// ---- marks, directives ----------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct yaml_mark_t {
    pub index: usize,
    pub line: usize,
    pub column: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

// ---- tokens ---------------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenStreamStart {
    pub encoding: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenAlias {
    pub value: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenAnchor {
    pub value: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenTag {
    pub handle: *mut yaml_char_t,
    pub suffix: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenScalar {
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub style: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TokenVersionDirective {
    pub major: c_int,
    pub minor: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union yaml_token_data_t {
    pub stream_start: TokenStreamStart,
    pub alias: TokenAlias,
    pub anchor: TokenAnchor,
    pub tag: TokenTag,
    pub scalar: TokenScalar,
    pub version_directive: TokenVersionDirective,
    pub tag_directive: yaml_tag_directive_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_token_t {
    pub r#type: c_int,
    pub data: yaml_token_data_t,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- events ---------------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventStreamStart {
    pub encoding: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventDocumentStart {
    pub version_directive: *mut yaml_version_directive_t,
    pub tag_directives: Range2<yaml_tag_directive_t>,
    pub implicit: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventDocumentEnd {
    pub implicit: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventAlias {
    pub anchor: *mut yaml_char_t,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventScalar {
    pub anchor: *mut yaml_char_t,
    pub tag: *mut yaml_char_t,
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub plain_implicit: c_int,
    pub quoted_implicit: c_int,
    pub style: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventCollectionStart {
    pub anchor: *mut yaml_char_t,
    pub tag: *mut yaml_char_t,
    pub implicit: c_int,
    pub style: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union yaml_event_data_t {
    pub stream_start: EventStreamStart,
    pub document_start: EventDocumentStart,
    pub document_end: EventDocumentEnd,
    pub alias: EventAlias,
    pub scalar: EventScalar,
    pub sequence_start: EventCollectionStart,
    pub mapping_start: EventCollectionStart,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_event_t {
    pub r#type: c_int,
    pub data: yaml_event_data_t,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- nodes and documents --------------------------------------------------------------------------------------

pub type yaml_node_item_t = c_int;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct yaml_node_pair_t {
    pub key: c_int,
    pub value: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeScalar {
    pub value: *mut yaml_char_t,
    pub length: usize,
    pub style: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeSequence {
    pub items: Stack3<yaml_node_item_t>,
    pub style: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NodeMapping {
    pub pairs: Stack3<yaml_node_pair_t>,
    pub style: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union yaml_node_data_t {
    pub scalar: NodeScalar,
    pub sequence: NodeSequence,
    pub mapping: NodeMapping,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_node_t {
    pub r#type: c_int,
    pub tag: *mut yaml_char_t,
    pub data: yaml_node_data_t,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_document_t {
    pub nodes: Stack3<yaml_node_t>,
    pub version_directive: *mut yaml_version_directive_t,
    pub tag_directives: Range2<yaml_tag_directive_t>,
    pub start_implicit: c_int,
    pub end_implicit: c_int,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

// ---- parser ---------------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputString {
    pub start: *const u8,
    pub end: *const u8,
    pub current: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union ParserInput {
    pub string: InputString,
    pub file: *mut FILE,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_parser_t {
    pub error: c_int,
    pub problem: *const c_char,
    pub problem_offset: usize,
    pub problem_value: c_int,
    pub problem_mark: yaml_mark_t,
    pub context: *const c_char,
    pub context_mark: yaml_mark_t,

    pub read_handler: Option<yaml_read_handler_t>,
    pub read_handler_data: *mut c_void,
    pub input: ParserInput,
    pub eof: c_int,
    pub buffer: Buf4<yaml_char_t>,
    pub unread: usize,
    pub raw_buffer: Buf4<u8>,
    pub encoding: c_int,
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

    pub states: Stack3<c_int>,
    pub state: c_int,
    pub marks: Stack3<yaml_mark_t>,
    pub tag_directives: Stack3<yaml_tag_directive_t>,

    pub aliases: Stack3<yaml_alias_data_t>,
    pub document: *mut yaml_document_t,
}

// ---- emitter --------------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OutputString {
    pub buffer: *mut u8,
    pub size: usize,
    pub size_written: *mut usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union EmitterOutput {
    pub string: OutputString,
    pub file: *mut FILE,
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
    pub style: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_anchors_t {
    pub references: c_int,
    pub anchor: c_int,
    pub serialized: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_emitter_t {
    pub error: c_int,
    pub problem: *const c_char,

    pub write_handler: Option<yaml_write_handler_t>,
    pub write_handler_data: *mut c_void,
    pub output: EmitterOutput,
    pub buffer: Buf4<yaml_char_t>,
    pub raw_buffer: Buf4<u8>,
    pub encoding: c_int,

    pub canonical: c_int,
    pub best_indent: c_int,
    pub best_width: c_int,
    pub unicode: c_int,
    pub line_break: c_int,

    pub states: Stack3<c_int>,
    pub state: c_int,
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

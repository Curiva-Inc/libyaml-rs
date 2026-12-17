//! Public data types: marks, styles, tokens, events, nodes, documents and errors.
//!
//! C: include/yaml.h. The C unions become enums; every C `yaml_char_t *` string that the library owns becomes a
//! `String` (the reader only lets valid UTF-8 through, and the event/document constructors reject anything else).

/// C: `yaml_version_directive_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VersionDirective {
    pub major: i32,
    pub minor: i32,
}

/// C: `yaml_tag_directive_t`.
///
/// `prefix` is a byte string: the C scanner decodes `%XX` escapes of a tag URI into arbitrary bytes (it checks the
/// UTF-8 lead/trail byte shape but not overlong forms, surrogates or values above U+10FFFF), so a tag need not be
/// valid UTF-8. Handles are ASCII.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagDirective {
    pub handle: String,
    pub prefix: Vec<u8>,
}

/// A stream encoding; `Any` means "detect" on input and "UTF-8" on output. C: `yaml_encoding_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    #[default]
    Any = 0,
    Utf8 = 1,
    Utf16Le = 2,
    Utf16Be = 3,
}

/// C: `yaml_break_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Break {
    #[default]
    Any = 0,
    Cr = 1,
    Ln = 2,
    CrLn = 3,
}

/// Which layer reported an [`Error`]: the reader (decoding), the scanner (tokens), the parser (grammar), the
/// composer (aliases and anchors in [`Parser::load`](crate::Parser::load)), the writer (output) or the emitter
/// (event order and values). `Memory` comes without a problem string and only when a size limit of the C library is exceeded (allocation
/// failure is not reported, see `docs/deviations.md`). C: `yaml_error_type_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorType {
    #[default]
    NoError = 0,
    Memory = 1,
    Reader = 2,
    Scanner = 3,
    Parser = 4,
    Composer = 5,
    Writer = 6,
    Emitter = 7,
}

/// A position in the input: `index` and `column` count characters (not bytes), and `index`, `line` and `column`
/// all start at 0. C: `yaml_mark_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub index: usize,
    pub line: usize,
    pub column: usize,
}

/// How a scalar is written: `plain`, `'single'`, `"double"`, `|` literal or `>` folded. `Any` lets the emitter
/// choose. C: `yaml_scalar_style_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScalarStyle {
    #[default]
    Any = 0,
    Plain = 1,
    SingleQuoted = 2,
    DoubleQuoted = 3,
    Literal = 4,
    Folded = 5,
}

/// Block (`- a`) or flow (`[a]`); `Any` lets the emitter choose. C: `yaml_sequence_style_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SequenceStyle {
    #[default]
    Any = 0,
    Block = 1,
    Flow = 2,
}

/// Block (`a: b`) or flow (`{a: b}`); `Any` lets the emitter choose. C: `yaml_mapping_style_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MappingStyle {
    #[default]
    Any = 0,
    Block = 1,
    Flow = 2,
}

/// C: `yaml_token_t.data` together with `type`. `None` is `YAML_NO_TOKEN`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TokenData {
    #[default]
    None,
    StreamStart {
        encoding: Encoding,
    },
    StreamEnd,
    VersionDirective {
        major: i32,
        minor: i32,
    },
    TagDirective {
        handle: String,
        prefix: Vec<u8>,
    },
    DocumentStart,
    DocumentEnd,
    BlockSequenceStart,
    BlockMappingStart,
    BlockEnd,
    FlowSequenceStart,
    FlowSequenceEnd,
    FlowMappingStart,
    FlowMappingEnd,
    BlockEntry,
    FlowEntry,
    Key,
    Value,
    Alias {
        value: String,
    },
    Anchor {
        value: String,
    },
    Tag {
        handle: String,
        suffix: Vec<u8>,
    },
    Scalar {
        value: String,
        style: ScalarStyle,
    },
}

/// A token from [`Parser::scan`](crate::Parser::scan), with the marks where it starts and ends.
/// C: `yaml_token_t`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Token {
    pub data: TokenData,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

/// C: `yaml_event_t.data` together with `type`. `None` is `YAML_NO_EVENT`.
///
/// The `implicit` flags are `bool` here; the C `int` is non-zero for true.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum EventData {
    #[default]
    None,
    StreamStart {
        encoding: Encoding,
    },
    StreamEnd,
    DocumentStart {
        version_directive: Option<VersionDirective>,
        tag_directives: Vec<TagDirective>,
        implicit: bool,
    },
    DocumentEnd {
        implicit: bool,
    },
    Alias {
        anchor: String,
    },
    Scalar {
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        value: String,
        plain_implicit: bool,
        quoted_implicit: bool,
        style: ScalarStyle,
    },
    SequenceStart {
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        implicit: bool,
        style: SequenceStyle,
    },
    SequenceEnd,
    MappingStart {
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        implicit: bool,
        style: MappingStyle,
    },
    MappingEnd,
}

/// An event: what [`Parser::parse`](crate::Parser::parse) returns and [`Emitter::emit`](crate::Emitter::emit)
/// takes. The marks are set by the parser and ignored by the emitter; build events for the emitter with the
/// constructors ([`Event::scalar`], [`Event::mapping_start`], ...). C: `yaml_event_t`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub data: EventData,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

/// Default tags. C: `YAML_*_TAG`.
pub const NULL_TAG: &str = "tag:yaml.org,2002:null";
pub const BOOL_TAG: &str = "tag:yaml.org,2002:bool";
pub const STR_TAG: &str = "tag:yaml.org,2002:str";
pub const INT_TAG: &str = "tag:yaml.org,2002:int";
pub const FLOAT_TAG: &str = "tag:yaml.org,2002:float";
pub const TIMESTAMP_TAG: &str = "tag:yaml.org,2002:timestamp";
pub const SEQ_TAG: &str = "tag:yaml.org,2002:seq";
pub const MAP_TAG: &str = "tag:yaml.org,2002:map";
pub const DEFAULT_SCALAR_TAG: &str = STR_TAG;
pub const DEFAULT_SEQUENCE_TAG: &str = SEQ_TAG;
pub const DEFAULT_MAPPING_TAG: &str = MAP_TAG;

/// A node index inside a [`Document`]: 1-based, as in C (`yaml_node_item_t`). Zero is "no node".
pub type NodeItem = i32;

/// C: `yaml_node_pair_t` (1-based node indices).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodePair {
    pub key: NodeItem,
    pub value: NodeItem,
}

/// C: `yaml_node_t.data` together with `type`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeData {
    Scalar {
        value: String,
        style: ScalarStyle,
    },
    Sequence {
        items: Vec<NodeItem>,
        style: SequenceStyle,
    },
    Mapping {
        pairs: Vec<NodePair>,
        style: MappingStyle,
    },
}

/// One node of a [`Document`]. The tag is always present: the loader fills in the default tag for untagged
/// nodes. C: `yaml_node_t`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// A byte string, like event tags (see [`TagDirective`]).
    pub tag: Vec<u8>,
    pub data: NodeData,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

/// A document as a flat list of nodes: what [`Parser::load`](crate::Parser::load) returns and
/// [`Emitter::dump`](crate::Emitter::dump) takes. Sequences and mappings hold the indices of their children, so a
/// node can be used in several places (that is how aliases are represented).
///
/// C: `yaml_document_t`. `nodes[0]` is the root node; node indices are 1-based (`nodes[i - 1]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub nodes: Vec<Node>,
    pub version_directive: Option<VersionDirective>,
    pub tag_directives: Vec<TagDirective>,
    pub start_implicit: bool,
    pub end_implicit: bool,
    pub start_mark: Mark,
    pub end_mark: Mark,
}

/// What went wrong and where. Returned as the `Err` of every failing call.
///
/// `problem` is the message and `problem_mark` its position (line and column from 0); `context` and `context_mark`,
/// when present, name the construct being read and where it began. Reader errors have no marks: they set
/// `problem_offset` (a byte offset) and `problem_value` (the offending byte or code point, or -1). `Display` prints
/// the kind and the problem only.
///
/// The error state of a parser or emitter: C `error`, `problem`, `problem_offset`, `problem_value`, `problem_mark`,
/// `context`, `context_mark`. An emitter only sets `kind` and `problem`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorType,
    pub problem: Option<&'static str>,
    pub problem_offset: usize,
    pub problem_value: i32,
    pub problem_mark: Mark,
    pub context: Option<&'static str>,
    pub context_mark: Mark,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:?}: {}",
            self.kind,
            self.problem.unwrap_or("(no problem)")
        )
    }
}

impl std::error::Error for Error {}

/// Marker for "the operation failed; the details are in the owner's error state" (C: a function returned 0).
/// Internal functions return `Result<T, Fail>`, the way C returns 0/1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fail;

/// C: `yaml_parser_state_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParserState {
    #[default]
    StreamStart,
    ImplicitDocumentStart,
    DocumentStart,
    DocumentContent,
    DocumentEnd,
    BlockNode,
    BlockNodeOrIndentlessSequence,
    FlowNode,
    BlockSequenceFirstEntry,
    BlockSequenceEntry,
    IndentlessSequenceEntry,
    BlockMappingFirstKey,
    BlockMappingKey,
    BlockMappingValue,
    FlowSequenceFirstEntry,
    FlowSequenceEntry,
    FlowSequenceEntryMappingKey,
    FlowSequenceEntryMappingValue,
    FlowSequenceEntryMappingEnd,
    FlowMappingFirstKey,
    FlowMappingKey,
    FlowMappingValue,
    FlowMappingEmptyValue,
    End,
}

/// C: `yaml_simple_key_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimpleKey {
    pub possible: bool,
    pub required: bool,
    pub token_number: usize,
    pub mark: Mark,
}

/// C: `yaml_alias_data_t` (used by the loader).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AliasData {
    pub anchor: String,
    pub index: i32,
    pub mark: Mark,
}

/// The size of the input raw buffer. C: `INPUT_RAW_BUFFER_SIZE`.
pub const INPUT_RAW_BUFFER_SIZE: usize = 16384;
/// The size of the input buffer. C: `INPUT_BUFFER_SIZE`.
pub const INPUT_BUFFER_SIZE: usize = INPUT_RAW_BUFFER_SIZE * 3;
/// The size of the output buffer. C: `OUTPUT_BUFFER_SIZE`.
pub const OUTPUT_BUFFER_SIZE: usize = 16384;
/// The size of the output raw buffer. C: `OUTPUT_RAW_BUFFER_SIZE`.
pub const OUTPUT_RAW_BUFFER_SIZE: usize = OUTPUT_BUFFER_SIZE * 2 + 2;
/// C: `MAX_FILE_SIZE`.
pub const MAX_FILE_SIZE: usize = usize::MAX / 2;

/// C: `YAML_VERSION_MAJOR/MINOR/PATCH`.
pub const VERSION_MAJOR: i32 = 0;
pub const VERSION_MINOR: i32 = 2;
pub const VERSION_PATCH: i32 = 5;
/// C: `YAML_VERSION_STRING`.
pub const VERSION_STRING: &str = "0.2.5";

//! Object construction, event/document constructors and the `Parser` state. C: src/api.c.

use crate::types::*;
use std::collections::VecDeque;
use std::io::Read;

/// C: `yaml_get_version_string`.
pub fn get_version_string() -> &'static str {
    VERSION_STRING
}

/// C: `yaml_get_version`: (major, minor, patch).
pub fn get_version() -> (i32, i32, i32) {
    (VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH)
}

/// The parser: reader, scanner, parser and loader state in one object, like `yaml_parser_t`.
///
/// Buffers keep the C layout so the reader/scanner behave identically: `buffer` is a fixed
/// `INPUT_BUFFER_SIZE` block (never reallocated, zero-filled at creation), `buf_ptr`/`buf_last` are the offsets of C's
/// `buffer.pointer`/`buffer.last` from `buffer.start`; likewise `raw_buffer`.
pub struct Parser {
    // Error state (C: error, problem, problem_offset, problem_value, problem_mark, context, context_mark).
    pub(crate) err: Error,

    // Reader.
    pub(crate) read_handler: Option<Box<dyn Read>>,
    pub(crate) eof: bool,
    pub(crate) buffer: Vec<u8>,
    pub(crate) buf_ptr: usize,
    pub(crate) buf_last: usize,
    pub(crate) unread: usize,
    pub(crate) raw_buffer: Vec<u8>,
    pub(crate) raw_ptr: usize,
    pub(crate) raw_last: usize,
    pub(crate) encoding: Encoding,
    pub(crate) offset: usize,
    pub(crate) mark: Mark,

    // Scanner.
    pub(crate) stream_start_produced: bool,
    pub(crate) stream_end_produced: bool,
    pub(crate) flow_level: i32,
    pub(crate) tokens: VecDeque<Token>,
    pub(crate) tokens_parsed: usize,
    pub(crate) token_available: bool,
    pub(crate) indents: Vec<i32>,
    pub(crate) indent: i32,
    pub(crate) simple_key_allowed: bool,
    pub(crate) simple_keys: Vec<SimpleKey>,

    // Parser.
    pub(crate) states: Vec<ParserState>,
    pub(crate) state: ParserState,
    pub(crate) marks: Vec<Mark>,
    pub(crate) tag_directives: Vec<TagDirective>,

    // Loader.
    pub(crate) aliases: Vec<AliasData>,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    /// C: `yaml_parser_initialize`.
    pub fn new() -> Parser {
        Parser {
            err: Error::default(),
            read_handler: None,
            eof: false,
            buffer: vec![0; INPUT_BUFFER_SIZE],
            buf_ptr: 0,
            buf_last: 0,
            unread: 0,
            raw_buffer: vec![0; INPUT_RAW_BUFFER_SIZE],
            raw_ptr: 0,
            raw_last: 0,
            encoding: Encoding::Any,
            offset: 0,
            mark: Mark::default(),
            stream_start_produced: false,
            stream_end_produced: false,
            flow_level: 0,
            tokens: VecDeque::new(),
            tokens_parsed: 0,
            token_available: false,
            indents: Vec::new(),
            indent: 0,
            simple_key_allowed: false,
            simple_keys: Vec::new(),
            states: Vec::new(),
            state: ParserState::StreamStart,
            marks: Vec::new(),
            tag_directives: Vec::new(),
            aliases: Vec::new(),
        }
    }

    /// C: `yaml_parser_set_input_string`. The input is copied. The source can be set only once.
    pub fn set_input_string(&mut self, input: &[u8]) {
        self.set_input(std::io::Cursor::new(input.to_vec()));
    }

    /// C: `yaml_parser_set_input_file` / `yaml_parser_set_input`: any reader. A read error is the C handler
    /// returning 0 (`"input error"`); `Ok(0)` is end of input. The source can be set only once.
    pub fn set_input<R: Read + 'static>(&mut self, reader: R) {
        debug_assert!(
            self.read_handler.is_none(),
            "You can set the source only once."
        );
        self.read_handler = Some(Box::new(reader));
    }

    /// C: `yaml_parser_set_encoding`. Must be called before reading, and only once.
    pub fn set_encoding(&mut self, encoding: Encoding) {
        debug_assert!(
            self.encoding == Encoding::Any,
            "Encoding is already set or detected."
        );
        self.encoding = encoding;
    }

    /// The current error state (kind `NoError` while nothing failed). C: the public `error`, `problem`, ... fields.
    pub fn error(&self) -> &Error {
        &self.err
    }

    /// The input position of the reader. C: `parser->mark`.
    pub fn mark(&self) -> Mark {
        self.mark
    }

    /// Copies the C-style error state out as the `Err` value of a failed call.
    pub(crate) fn fail_error(&self) -> Error {
        self.err.clone()
    }
}

impl Token {
    /// C: `yaml_token_delete` is just `drop`.
    pub fn new(data: TokenData, start_mark: Mark, end_mark: Mark) -> Token {
        Token {
            data,
            start_mark,
            end_mark,
        }
    }
}

impl Event {
    fn make(data: EventData) -> Event {
        Event {
            data,
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        }
    }

    /// C: `yaml_stream_start_event_initialize`.
    pub fn stream_start(encoding: Encoding) -> Event {
        Event::make(EventData::StreamStart { encoding })
    }

    /// C: `yaml_stream_end_event_initialize`.
    pub fn stream_end() -> Event {
        Event::make(EventData::StreamEnd)
    }

    /// C: `yaml_document_start_event_initialize`.
    pub fn document_start(
        version_directive: Option<VersionDirective>,
        tag_directives: &[TagDirective],
        implicit: bool,
    ) -> Event {
        Event::make(EventData::DocumentStart {
            version_directive,
            tag_directives: tag_directives.to_vec(),
            implicit,
        })
    }

    /// C: `yaml_document_end_event_initialize`.
    pub fn document_end(implicit: bool) -> Event {
        Event::make(EventData::DocumentEnd { implicit })
    }

    /// C: `yaml_alias_event_initialize`.
    pub fn alias(anchor: &str) -> Event {
        Event::make(EventData::Alias {
            anchor: anchor.to_string(),
        })
    }

    /// C: `yaml_scalar_event_initialize`.
    pub fn scalar(
        anchor: Option<&str>,
        tag: Option<&str>,
        value: &str,
        plain_implicit: bool,
        quoted_implicit: bool,
        style: ScalarStyle,
    ) -> Event {
        Event::make(EventData::Scalar {
            anchor: anchor.map(str::to_string),
            tag: tag.map(|t| t.as_bytes().to_vec()),
            value: value.to_string(),
            plain_implicit,
            quoted_implicit,
            style,
        })
    }

    /// C: `yaml_sequence_start_event_initialize`.
    pub fn sequence_start(
        anchor: Option<&str>,
        tag: Option<&str>,
        implicit: bool,
        style: SequenceStyle,
    ) -> Event {
        Event::make(EventData::SequenceStart {
            anchor: anchor.map(str::to_string),
            tag: tag.map(|t| t.as_bytes().to_vec()),
            implicit,
            style,
        })
    }

    /// C: `yaml_sequence_end_event_initialize`.
    pub fn sequence_end() -> Event {
        Event::make(EventData::SequenceEnd)
    }

    /// C: `yaml_mapping_start_event_initialize`.
    pub fn mapping_start(
        anchor: Option<&str>,
        tag: Option<&str>,
        implicit: bool,
        style: MappingStyle,
    ) -> Event {
        Event::make(EventData::MappingStart {
            anchor: anchor.map(str::to_string),
            tag: tag.map(|t| t.as_bytes().to_vec()),
            implicit,
            style,
        })
    }

    /// C: `yaml_mapping_end_event_initialize`.
    pub fn mapping_end() -> Event {
        Event::make(EventData::MappingEnd)
    }
}

impl Document {
    /// C: `yaml_document_initialize`. (The C function can only fail on out-of-memory or invalid UTF-8; `&str`
    /// arguments are already valid.)
    pub fn new(
        version_directive: Option<VersionDirective>,
        tag_directives: &[TagDirective],
        start_implicit: bool,
        end_implicit: bool,
    ) -> Document {
        Document {
            nodes: Vec::new(),
            version_directive,
            tag_directives: tag_directives.to_vec(),
            start_implicit,
            end_implicit,
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        }
    }

    /// C: `yaml_document_get_node`. `index` is 1-based.
    pub fn get_node(&self, index: NodeItem) -> Option<&Node> {
        if index > 0 && (index as usize) <= self.nodes.len() {
            Some(&self.nodes[index as usize - 1])
        } else {
            None
        }
    }

    /// C: `yaml_document_get_root_node`.
    pub fn get_root_node(&self) -> Option<&Node> {
        self.nodes.first()
    }

    /// C: `yaml_document_add_scalar`. Returns the new node's 1-based index.
    pub fn add_scalar(&mut self, tag: Option<&str>, value: &str, style: ScalarStyle) -> NodeItem {
        self.push_node(Node {
            tag: tag.unwrap_or(DEFAULT_SCALAR_TAG).as_bytes().to_vec(),
            data: NodeData::Scalar {
                value: value.to_string(),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        })
    }

    /// C: `yaml_document_add_sequence`.
    pub fn add_sequence(&mut self, tag: Option<&str>, style: SequenceStyle) -> NodeItem {
        self.push_node(Node {
            tag: tag.unwrap_or(DEFAULT_SEQUENCE_TAG).as_bytes().to_vec(),
            data: NodeData::Sequence {
                items: Vec::new(),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        })
    }

    /// C: `yaml_document_add_mapping`.
    pub fn add_mapping(&mut self, tag: Option<&str>, style: MappingStyle) -> NodeItem {
        self.push_node(Node {
            tag: tag.unwrap_or(DEFAULT_MAPPING_TAG).as_bytes().to_vec(),
            data: NodeData::Mapping {
                pairs: Vec::new(),
                style,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        })
    }

    fn push_node(&mut self, node: Node) -> NodeItem {
        self.nodes.push(node);
        self.nodes.len() as NodeItem
    }

    /// C: `yaml_document_append_sequence_item`. The C function asserts a valid sequence and item id; here an
    /// invalid argument returns `false` without changing the document.
    pub fn append_sequence_item(&mut self, sequence: NodeItem, item: NodeItem) -> bool {
        let n = self.nodes.len() as NodeItem;
        if !(item > 0 && item <= n && sequence > 0 && sequence <= n) {
            return false;
        }
        match &mut self.nodes[sequence as usize - 1].data {
            NodeData::Sequence { items, .. } => {
                items.push(item);
                true
            }
            _ => false,
        }
    }

    /// C: `yaml_document_append_mapping_pair`. Invalid ids return `false` (the C asserts).
    pub fn append_mapping_pair(
        &mut self,
        mapping: NodeItem,
        key: NodeItem,
        value: NodeItem,
    ) -> bool {
        let n = self.nodes.len() as NodeItem;
        if !(key > 0 && key <= n && value > 0 && value <= n && mapping > 0 && mapping <= n) {
            return false;
        }
        match &mut self.nodes[mapping as usize - 1].data {
            NodeData::Mapping { pairs, .. } => {
                pairs.push(NodePair { key, value });
                true
            }
            _ => false,
        }
    }
}

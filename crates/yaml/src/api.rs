//! Object construction, event/document constructors and the `Parser` state. C: src/api.c.

use crate::types::*;
use std::collections::VecDeque;
use std::io::Read;

/// The version of the ported C library, `"0.2.5"` (not the version of this crate). C: `yaml_get_version_string`.
pub fn get_version_string() -> &'static str {
    VERSION_STRING
}

/// C: `yaml_get_version`: (major, minor, patch).
pub fn get_version() -> (i32, i32, i32) {
    (VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH)
}

/// The parser: reader, scanner, parser and loader state in one object, like `yaml_parser_t`.
///
/// Create one with [`Parser::new`], give it the input once ([`Parser::set_input_string`] or [`Parser::set_input`]),
/// then call one of [`Parser::scan`] (tokens), [`Parser::parse`] (events) or [`Parser::load`] (documents) until it
/// reports the end of the stream. A parser reads one stream; make a new one for the next input.
///
/// ```
/// use yaml::{NodeData, Parser};
///
/// let mut parser = Parser::new();
/// parser.set_input_string(b"--- one\n--- two\n");
/// let mut roots = Vec::new();
/// while let Some(document) = parser.load()? {
///     if let NodeData::Scalar { value, .. } = &document.get_root_node().unwrap().data {
///         roots.push(value.clone());
///     }
/// }
/// assert_eq!(roots, ["one", "two"]);
/// # Ok::<(), yaml::Error>(())
/// ```
///
/// After a failure the error also stays in [`Parser::error`], and further calls return "nothing" (an empty token
/// or event) instead of repeating it.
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
    /// A parser with no input yet. C: `yaml_parser_initialize`.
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

    /// Reads from a byte string: UTF-8, or UTF-16 with a byte order mark (see [`Parser::set_encoding`]). The input
    /// is copied. The source can be set only once. C: `yaml_parser_set_input_string`.
    pub fn set_input_string(&mut self, input: &[u8]) {
        self.set_input(std::io::Cursor::new(input.to_vec()));
    }

    /// Reads from any [`Read`], for example a `File`; the parser does its own buffering.
    /// C: `yaml_parser_set_input_file` / `yaml_parser_set_input`. A read error is the C handler
    /// returning 0 (a reader [`Error`] with the problem `"input error"`); `Ok(0)` is end of input. The source can
    /// be set only once.
    ///
    /// ```
    /// let mut parser = yaml::Parser::new();
    /// parser.set_input(std::io::Cursor::new(b"[1, 2]".to_vec()));
    /// let document = parser.load()?.unwrap();
    /// assert_eq!(document.nodes.len(), 3);
    /// # Ok::<(), yaml::Error>(())
    /// ```
    pub fn set_input<R: Read + 'static>(&mut self, reader: R) {
        debug_assert!(
            self.read_handler.is_none(),
            "You can set the source only once."
        );
        self.read_handler = Some(Box::new(reader));
    }

    /// Fixes the input encoding instead of detecting it. Without this call a byte order mark selects UTF-8,
    /// UTF-16LE or UTF-16BE and input without one is UTF-8, so the call is needed only for UTF-16 without a mark.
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

    /// The first event of every stream. With [`Encoding::Any`] the emitter writes UTF-8 unless
    /// [`Emitter::set_encoding`](crate::Emitter::set_encoding) chose otherwise.
    /// C: `yaml_stream_start_event_initialize`.
    pub fn stream_start(encoding: Encoding) -> Event {
        Event::make(EventData::StreamStart { encoding })
    }

    /// The last event of every stream; the emitter flushes its output when it gets this.
    /// C: `yaml_stream_end_event_initialize`.
    pub fn stream_end() -> Event {
        Event::make(EventData::StreamEnd)
    }

    /// Starts a document. `version_directive` writes `%YAML`, `tag_directives` write `%TAG` lines and define the
    /// handles used to shorten tags; `implicit` leaves out the `---` line where YAML allows it.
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

    /// Ends a document; `implicit` leaves out the `...` line. C: `yaml_document_end_event_initialize`.
    pub fn document_end(implicit: bool) -> Event {
        Event::make(EventData::DocumentEnd { implicit })
    }

    /// A reference (`*anchor`) to an earlier node that carried this anchor. C: `yaml_alias_event_initialize`.
    pub fn alias(anchor: &str) -> Event {
        Event::make(EventData::Alias {
            anchor: anchor.to_string(),
        })
    }

    /// A scalar node. C: `yaml_scalar_event_initialize`.
    ///
    /// The emitter writes the tag unless the matching implicit flag allows leaving it out: `plain_implicit` when
    /// the scalar is written plain, `quoted_implicit` when it is written in any other style. For ordinary untagged
    /// text pass `None, true, true`; with no tag and both flags false the emitter refuses the event. `style` is a
    /// request: the emitter falls back to a quoted style when the text cannot be written as asked.
    ///
    /// ```
    /// use yaml::{Emitter, Encoding, Event, ScalarStyle};
    ///
    /// let mut emitter = Emitter::new();
    /// emitter.set_output_string(usize::MAX);
    /// emitter.emit(Event::stream_start(Encoding::Utf8))?;
    /// emitter.emit(Event::document_start(None, &[], true))?;
    /// emitter.emit(Event::scalar(None, None, "needs: quotes", true, true, ScalarStyle::Any))?;
    /// emitter.emit(Event::document_end(true))?;
    /// emitter.emit(Event::stream_end())?;
    /// assert_eq!(emitter.output_string(), b"'needs: quotes'\n");
    /// # Ok::<(), yaml::Error>(())
    /// ```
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

    /// Starts a sequence; its items follow until [`Event::sequence_end`]. `implicit` allows leaving the tag out.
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

    /// Starts a mapping; keys and values follow alternately until [`Event::mapping_end`]. `implicit` allows
    /// leaving the tag out. C: `yaml_mapping_start_event_initialize`.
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
    /// An empty document to fill with the `add_*` and `append_*` methods and hand to
    /// [`Emitter::dump`](crate::Emitter::dump). The first node added is the root.
    ///
    /// ```
    /// use yaml::{Document, Emitter, MappingStyle, ScalarStyle};
    ///
    /// let mut document = Document::new(None, &[], true, true);
    /// let root = document.add_mapping(None, MappingStyle::Block);
    /// let key = document.add_scalar(None, "answer", ScalarStyle::Plain);
    /// let value = document.add_scalar(None, "42", ScalarStyle::Plain);
    /// assert!(document.append_mapping_pair(root, key, value));
    ///
    /// let mut emitter = Emitter::new();
    /// emitter.set_output_string(usize::MAX);
    /// emitter.dump(document)?;
    /// emitter.close()?;
    /// assert_eq!(emitter.output_string(), b"answer: 42\n");
    /// # Ok::<(), yaml::Error>(())
    /// ```
    ///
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

    /// The root node (index 1), or `None` for a document without nodes. C: `yaml_document_get_root_node`.
    pub fn get_root_node(&self) -> Option<&Node> {
        self.nodes.first()
    }

    /// Adds a scalar node and returns its 1-based index. `None` as the tag means [`DEFAULT_SCALAR_TAG`]
    /// (`!!str`), which the dumper does not write out. C: `yaml_document_add_scalar`.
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

    /// Adds an empty sequence node and returns its 1-based index; fill it with
    /// [`Document::append_sequence_item`]. C: `yaml_document_add_sequence`.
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

    /// Adds an empty mapping node and returns its 1-based index; fill it with
    /// [`Document::append_mapping_pair`]. C: `yaml_document_add_mapping`.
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

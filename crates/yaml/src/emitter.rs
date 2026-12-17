//! Emitter. C: src/emitter.c (plus the `yaml_emitter_*` constructors and setters of src/api.c).
//!
//! The emitter is byte oriented like the C: scalar values, anchors and handles are processed as UTF-8 byte slices
//! with the `IS_*` look-ahead macros of `yaml_private.h`; a read past the end of a slice sees a NUL, as the C sees
//! the NUL terminator of the library-owned copy.

use crate::types::*;
use crate::writer::flush_check;
use std::collections::VecDeque;
use std::io::Write;

/// C: `yaml_emitter_state_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EmitterState {
    #[default]
    StreamStart,
    FirstDocumentStart,
    DocumentStart,
    DocumentContent,
    DocumentEnd,
    FlowSequenceFirstItem,
    FlowSequenceItem,
    FlowMappingFirstKey,
    FlowMappingKey,
    FlowMappingSimpleValue,
    FlowMappingValue,
    BlockSequenceFirstItem,
    BlockSequenceItem,
    BlockMappingFirstKey,
    BlockMappingKey,
    BlockMappingSimpleValue,
    BlockMappingValue,
    End,
}

/// Where the flushed bytes go (the C write handler and its data).
pub(crate) enum Output {
    None,
    /// `yaml_emitter_set_output_string` with a buffer of `limit` bytes; the bytes are in `Emitter::out`.
    String {
        limit: usize,
    },
    Writer(Box<dyn Write>),
}

/// C: `emitter->anchor_data`.
#[derive(Default)]
struct AnchorData {
    anchor: Option<Vec<u8>>,
    alias: bool,
}

/// C: `emitter->tag_data`.
#[derive(Default)]
struct TagData {
    handle: Option<Vec<u8>>,
    suffix: Option<Vec<u8>>,
}

/// C: `emitter->scalar_data` (the value itself is read from the event).
#[derive(Default)]
struct ScalarData {
    length: usize,
    multiline: bool,
    flow_plain_allowed: bool,
    block_plain_allowed: bool,
    single_quoted_allowed: bool,
    block_allowed: bool,
    style: ScalarStyle,
}

/// The emitter, like `yaml_emitter_t`: turns events or documents into YAML text.
///
/// Create one with [`Emitter::new`], choose the output once ([`Emitter::set_output_string`] or
/// [`Emitter::set_output`]), set any layout options, then either send events with [`Emitter::emit`] or documents
/// with [`Emitter::dump`] (followed by [`Emitter::close`]).
///
/// ```
/// use yaml::{Emitter, Parser, EventData};
///
/// // Reformat: parse events and emit them with another layout.
/// let mut parser = Parser::new();
/// parser.set_input_string(b"{a: [1, 2], b: x}");
/// let mut emitter = Emitter::new();
/// emitter.set_output_string(usize::MAX);
/// emitter.set_canonical(true);
/// loop {
///     let event = parser.parse()?;
///     if event.data == EventData::None {
///         break;
///     }
///     emitter.emit(event)?;
/// }
/// let text = String::from_utf8_lossy(emitter.output_string());
/// assert!(text.starts_with("---\n{\n  ? ! \"a\"\n  : [\n"));
/// # Ok::<(), yaml::Error>(())
/// ```
///
/// A failed call returns the [`Error`] (kind and problem; an emitter has no marks) and leaves it in
/// [`Emitter::error`].
pub struct Emitter {
    pub(crate) err: Error,

    pub(crate) output: Output,
    /// Bytes accepted by a string output.
    pub(crate) out: Vec<u8>,
    /// C: `buffer`; the length is `buffer.pointer - buffer.start`.
    pub(crate) buf: Vec<u8>,
    /// C: `raw_buffer`; the length is `raw_buffer.last - raw_buffer.start`.
    pub(crate) raw_buf: Vec<u8>,
    pub(crate) encoding: Encoding,

    canonical: bool,
    best_indent: i32,
    best_width: i32,
    unicode: bool,
    line_break: Break,

    states: Vec<EmitterState>,
    state: EmitterState,
    events: VecDeque<Event>,
    indents: Vec<i32>,
    /// C: `tag_directives`: (handle, prefix), both cut at the first NUL like a C string.
    tag_directives: Vec<(Vec<u8>, Vec<u8>)>,
    indent: i32,
    flow_level: i32,

    root_context: bool,
    sequence_context: bool,
    mapping_context: bool,
    simple_key_context: bool,

    line: i32,
    column: i32,
    whitespace: bool,
    indention: bool,
    open_ended: i32,

    anchor_data: AnchorData,
    tag_data: TagData,
    scalar_data: ScalarData,

    pub(crate) opened: bool,
    pub(crate) closed: bool,
}

impl Default for Emitter {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Byte helpers: the macros of yaml_private.h on a byte slice with NUL look-ahead.
// ---------------------------------------------------------------------------------------------------------------

/// C: `strlen` + pointer: the part of a byte string before the first NUL.
pub(crate) fn cstr(b: &[u8]) -> &[u8] {
    match b.iter().position(|&c| c == 0) {
        Some(n) => &b[..n],
        None => b,
    }
}

#[inline]
fn at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

/// C: `IS_ALPHA_AT` on a single byte.
#[inline]
fn is_alpha_byte(c: u8) -> bool {
    c.is_ascii_digit() || c.is_ascii_uppercase() || c.is_ascii_lowercase() || c == b'_' || c == b'-'
}

/// C: `WIDTH_AT`.
#[inline]
fn width_at(s: &[u8], i: usize) -> usize {
    let c = at(s, i);
    if c & 0x80 == 0x00 {
        1
    } else if c & 0xE0 == 0xC0 {
        2
    } else if c & 0xF0 == 0xE0 {
        3
    } else if c & 0xF8 == 0xF0 {
        4
    } else {
        0
    }
}

/// Step width of a character: C `WIDTH`, but at least 1 so that a byte string that is not UTF-8 cannot make a loop
/// spin forever (the C would hang; strings reaching these loops are always valid UTF-8).
#[inline]
fn step_at(s: &[u8], i: usize) -> usize {
    width_at(s, i).max(1)
}

/// C: `IS_PRINTABLE_AT`.
fn is_printable_at(s: &[u8], i: usize) -> bool {
    let c = at(s, i);
    c == 0x0A
        || (0x20..=0x7E).contains(&c)
        || (c == 0xC2 && at(s, i + 1) >= 0xA0)
        || (c > 0xC2 && c < 0xED)
        || (c == 0xED && at(s, i + 1) < 0xA0)
        || c == 0xEE
        || (c == 0xEF
            && !(at(s, i + 1) == 0xBB && at(s, i + 2) == 0xBF)
            && !(at(s, i + 1) == 0xBF && (at(s, i + 2) == 0xBE || at(s, i + 2) == 0xBF)))
}

/// C: `IS_BOM_AT`.
fn is_bom_at(s: &[u8], i: usize) -> bool {
    at(s, i) == 0xEF && at(s, i + 1) == 0xBB && at(s, i + 2) == 0xBF
}

/// C: `IS_BREAK_AT`.
fn is_break_at(s: &[u8], i: usize) -> bool {
    let c = at(s, i);
    c == b'\r'
        || c == b'\n'
        || (c == 0xC2 && at(s, i + 1) == 0x85)
        || (c == 0xE2 && at(s, i + 1) == 0x80 && at(s, i + 2) == 0xA8)
        || (c == 0xE2 && at(s, i + 1) == 0x80 && at(s, i + 2) == 0xA9)
}

#[inline]
fn is_space_at(s: &[u8], i: usize) -> bool {
    at(s, i) == b' '
}

/// C: `IS_BLANK_AT`.
#[inline]
fn is_blank_at(s: &[u8], i: usize) -> bool {
    at(s, i) == b' ' || at(s, i) == b'\t'
}

/// C: `IS_BLANKZ_AT`.
#[inline]
fn is_blankz_at(s: &[u8], i: usize) -> bool {
    is_blank_at(s, i) || is_break_at(s, i) || at(s, i) == 0
}

fn is_alpha_str(s: &[u8]) -> bool {
    s.iter().all(|&c| is_alpha_byte(c))
}

impl Emitter {
    /// An emitter with no output yet and the default layout: indent 2, width 80, non-ASCII characters escaped,
    /// `\n` line breaks. C: `yaml_emitter_initialize`.
    pub fn new() -> Emitter {
        Emitter {
            err: Error::default(),
            output: Output::None,
            out: Vec::new(),
            buf: Vec::with_capacity(OUTPUT_BUFFER_SIZE),
            raw_buf: Vec::with_capacity(OUTPUT_RAW_BUFFER_SIZE),
            encoding: Encoding::Any,
            canonical: false,
            best_indent: 0,
            best_width: 0,
            unicode: false,
            line_break: Break::Any,
            states: Vec::new(),
            state: EmitterState::StreamStart,
            events: VecDeque::new(),
            indents: Vec::new(),
            tag_directives: Vec::new(),
            indent: 0,
            flow_level: 0,
            root_context: false,
            sequence_context: false,
            mapping_context: false,
            simple_key_context: false,
            line: 0,
            column: 0,
            whitespace: false,
            indention: false,
            open_ended: 0,
            anchor_data: AnchorData::default(),
            tag_data: TagData::default(),
            scalar_data: ScalarData::default(),
            opened: false,
            closed: false,
        }
    }

    /// Collects the output in memory; pass `usize::MAX` for no size limit.
    ///
    /// C: `yaml_emitter_set_output_string`, with the buffer owned by the emitter: at most `limit` bytes are
    /// accepted; a write that does not fit copies what fits and fails with the writer error `"write error"`
    /// (see `yaml_string_write_handler`). Read the bytes with [`Emitter::output_string`].
    pub fn set_output_string(&mut self, limit: usize) {
        debug_assert!(
            matches!(self.output, Output::None),
            "You can set the output only once."
        );
        self.output = Output::String { limit };
        self.out.clear();
    }

    /// Writes to any [`Write`], for example a `File` or `stdout()`, in chunks of up to [`OUTPUT_BUFFER_SIZE`]
    /// bytes. C: `yaml_emitter_set_output_file` / `yaml_emitter_set_output`. A failed write is the C handler
    /// returning 0 (a writer [`Error`] with the problem `"write error"`).
    pub fn set_output<W: Write + 'static>(&mut self, writer: W) {
        debug_assert!(
            matches!(self.output, Output::None),
            "You can set the output only once."
        );
        self.output = Output::Writer(Box::new(writer));
    }

    /// The bytes written so far to a string output (C: the caller's buffer up to `*size_written`).
    pub fn output_string(&self) -> &[u8] {
        &self.out
    }

    /// Chooses UTF-8 (no byte order mark) or UTF-16LE/BE (with one). When this is not called the encoding of the
    /// STREAM-START event is used, and UTF-8 if that is [`Encoding::Any`]. Call it at most once.
    /// C: `yaml_emitter_set_encoding`.
    pub fn set_encoding(&mut self, encoding: Encoding) {
        debug_assert!(
            self.encoding == Encoding::Any,
            "You can set encoding only once."
        );
        self.encoding = encoding;
    }

    /// Canonical form: every node on its own line, flow collections, double-quoted scalars, explicit tags and
    /// document markers. C: `yaml_emitter_set_canonical`.
    pub fn set_canonical(&mut self, canonical: bool) {
        self.canonical = canonical;
    }

    /// Indentation step, 2 to 9; any other value means 2. C: `yaml_emitter_set_indent`.
    pub fn set_indent(&mut self, indent: i32) {
        self.best_indent = if 1 < indent && indent < 10 { indent } else { 2 };
    }

    /// Preferred line width (default 80): longer scalars and flow collections are broken at spaces where the
    /// style allows it. A negative value means no limit; a value of at most twice the indent means 80.
    /// C: `yaml_emitter_set_width`.
    pub fn set_width(&mut self, width: i32) {
        self.best_width = if width >= 0 { width } else { -1 };
    }

    /// `true` writes printable non-ASCII characters as they are; `false` (the default) writes them as `\x`, `\u`
    /// and `\U` escapes in double-quoted scalars. Characters above U+FFFF are always escaped.
    /// C: `yaml_emitter_set_unicode`.
    pub fn set_unicode(&mut self, unicode: bool) {
        self.unicode = unicode;
    }

    /// Line break to write: `\n` ([`Break::Ln`], the default), `\r` or `\r\n`. C: `yaml_emitter_set_break`.
    pub fn set_break(&mut self, line_break: Break) {
        self.line_break = line_break;
    }

    /// The current error state. C: the public `error` and `problem` fields.
    pub fn error(&self) -> &Error {
        &self.err
    }

    /// Sends one event. The order must be that of [`Parser::parse`](crate::Parser::parse): STREAM-START, then
    /// documents, then STREAM-END; an event out of place is an emitter error such as `"expected DOCUMENT-START or
    /// STREAM-END"`. Build events with the [`Event`] constructors or pass on events from a parser.
    ///
    /// The emitter keeps a few events back to choose the layout, so output appears with a delay; STREAM-END
    /// flushes everything. C: `yaml_emitter_emit`.
    ///
    /// ```
    /// use yaml::{Emitter, Encoding, Event, ScalarStyle, SequenceStyle};
    ///
    /// let item = |text| Event::scalar(None, None, text, true, true, ScalarStyle::Any);
    /// let mut emitter = Emitter::new();
    /// emitter.set_output_string(usize::MAX);
    /// for event in [
    ///     Event::stream_start(Encoding::Utf8),
    ///     Event::document_start(None, &[], true),
    ///     Event::sequence_start(None, None, true, SequenceStyle::Block),
    ///     item("one"),
    ///     item("two"),
    ///     Event::sequence_end(),
    ///     Event::document_end(true),
    ///     Event::stream_end(),
    /// ] {
    ///     emitter.emit(event)?;
    /// }
    /// assert_eq!(emitter.output_string(), b"- one\n- two\n");
    /// # Ok::<(), yaml::Error>(())
    /// ```
    pub fn emit(&mut self, event: Event) -> Result<(), Error> {
        self.emit_event(event).map_err(|_| self.err.clone())
    }

    // C: src/emitter.c:287
    pub(crate) fn emit_event(&mut self, event: Event) -> Result<(), Fail> {
        self.events.push_back(event);

        while !self.need_more_events() {
            // The head stays in the queue until the state machine has accepted it (the C passes a pointer to it
            // and the look-ahead checks read the queue); a clone is what the Rust borrow rules need.
            let head = match self.events.front() {
                Some(e) => e.clone(),
                None => break,
            };
            self.analyze_event(&head)?;
            self.state_machine(&head)?;
            self.events.pop_front();
        }

        Ok(())
    }

    /// C: `yaml_emitter_set_emitter_error`.
    fn set_emitter_error(&mut self, problem: &'static str) -> Fail {
        self.err.kind = ErrorType::Emitter;
        self.err.problem = Some(problem);
        Fail
    }

    // C: src/emitter.c:323
    fn need_more_events(&self) -> bool {
        let head = match self.events.front() {
            Some(e) => e,
            None => return true,
        };

        let accumulate = match head.data {
            EventData::DocumentStart { .. } => 1,
            EventData::SequenceStart { .. } => 2,
            EventData::MappingStart { .. } => 3,
            _ => return false,
        };

        if self.events.len() > accumulate {
            return false;
        }

        let mut level: i32 = 0;
        for event in &self.events {
            match event.data {
                EventData::StreamStart { .. }
                | EventData::DocumentStart { .. }
                | EventData::SequenceStart { .. }
                | EventData::MappingStart { .. } => level += 1,
                EventData::StreamEnd
                | EventData::DocumentEnd { .. }
                | EventData::SequenceEnd
                | EventData::MappingEnd => level -= 1,
                _ => {}
            }
            if level == 0 {
                return false;
            }
        }

        true
    }

    // C: src/emitter.c:366
    fn append_tag_directive(
        &mut self,
        handle: &[u8],
        prefix: &[u8],
        allow_duplicates: bool,
    ) -> Result<(), Fail> {
        let handle = cstr(handle);
        for (h, _) in &self.tag_directives {
            if h.as_slice() == handle {
                if allow_duplicates {
                    return Ok(());
                }
                return Err(self.set_emitter_error("duplicate %TAG directive"));
            }
        }
        self.tag_directives
            .push((handle.to_vec(), cstr(prefix).to_vec()));
        Ok(())
    }

    // C: src/emitter.c:402
    fn increase_indent(&mut self, flow: bool, indentless: bool) -> Result<(), Fail> {
        self.indents.push(self.indent);

        if self.indent < 0 {
            self.indent = if flow { self.best_indent } else { 0 };
        } else if !indentless {
            self.indent = self.indent.wrapping_add(self.best_indent);
        }

        Ok(())
    }

    /// C `POP(emitter, emitter->states)`. An empty stack is undefined behaviour in the C; here it yields `End`.
    fn pop_state(&mut self) -> EmitterState {
        self.states.pop().unwrap_or(EmitterState::End)
    }

    /// C `POP(emitter, emitter->indents)`. An empty stack is undefined behaviour in the C; here it yields 0.
    fn pop_indent(&mut self) -> i32 {
        self.indents.pop().unwrap_or(0)
    }

    // C: src/emitter.c:421
    fn state_machine(&mut self, event: &Event) -> Result<(), Fail> {
        match self.state {
            EmitterState::StreamStart => self.emit_stream_start(event),
            EmitterState::FirstDocumentStart => self.emit_document_start(event, true),
            EmitterState::DocumentStart => self.emit_document_start(event, false),
            EmitterState::DocumentContent => self.emit_document_content(event),
            EmitterState::DocumentEnd => self.emit_document_end(event),
            EmitterState::FlowSequenceFirstItem => self.emit_flow_sequence_item(event, true),
            EmitterState::FlowSequenceItem => self.emit_flow_sequence_item(event, false),
            EmitterState::FlowMappingFirstKey => self.emit_flow_mapping_key(event, true),
            EmitterState::FlowMappingKey => self.emit_flow_mapping_key(event, false),
            EmitterState::FlowMappingSimpleValue => self.emit_flow_mapping_value(event, true),
            EmitterState::FlowMappingValue => self.emit_flow_mapping_value(event, false),
            EmitterState::BlockSequenceFirstItem => self.emit_block_sequence_item(event, true),
            EmitterState::BlockSequenceItem => self.emit_block_sequence_item(event, false),
            EmitterState::BlockMappingFirstKey => self.emit_block_mapping_key(event, true),
            EmitterState::BlockMappingKey => self.emit_block_mapping_key(event, false),
            EmitterState::BlockMappingSimpleValue => self.emit_block_mapping_value(event, true),
            EmitterState::BlockMappingValue => self.emit_block_mapping_value(event, false),
            EmitterState::End => Err(self.set_emitter_error("expected nothing after STREAM-END")),
        }
    }

    // C: src/emitter.c:493
    fn emit_stream_start(&mut self, event: &Event) -> Result<(), Fail> {
        self.open_ended = 0;
        if let EventData::StreamStart { encoding } = &event.data {
            if self.encoding == Encoding::Any {
                self.encoding = *encoding;
            }

            if self.encoding == Encoding::Any {
                self.encoding = Encoding::Utf8;
            }

            if self.best_indent < 2 || self.best_indent > 9 {
                self.best_indent = 2;
            }

            if self.best_width >= 0 && self.best_width <= self.best_indent.wrapping_mul(2) {
                self.best_width = 80;
            }

            if self.best_width < 0 {
                self.best_width = i32::MAX;
            }

            if self.line_break == Break::Any {
                self.line_break = Break::Ln;
            }

            self.indent = -1;

            self.line = 0;
            self.column = 0;
            self.whitespace = true;
            self.indention = true;

            if self.encoding != Encoding::Utf8 {
                self.write_bom()?;
            }

            self.state = EmitterState::FirstDocumentStart;

            return Ok(());
        }

        Err(self.set_emitter_error("expected STREAM-START"))
    }

    // C: src/emitter.c:545
    fn emit_document_start(&mut self, event: &Event, first: bool) -> Result<(), Fail> {
        match &event.data {
            EventData::DocumentStart {
                version_directive,
                tag_directives,
                implicit,
            } => {
                let default_tag_directives: [(&[u8], &[u8]); 2] =
                    [(b"!", b"!"), (b"!!", b"tag:yaml.org,2002:")];

                if let Some(vd) = version_directive {
                    self.analyze_version_directive(*vd)?;
                }

                for td in tag_directives {
                    self.analyze_tag_directive(td.handle.as_bytes(), &td.prefix)?;
                    self.append_tag_directive(td.handle.as_bytes(), &td.prefix, false)?;
                }

                for (handle, prefix) in default_tag_directives {
                    self.append_tag_directive(handle, prefix, true)?;
                }

                let mut implicit = *implicit;
                if !first || self.canonical {
                    implicit = false;
                }

                if (version_directive.is_some() || !tag_directives.is_empty())
                    && self.open_ended != 0
                {
                    self.write_indicator(b"...", true, false, false)?;
                    self.write_indent()?;
                }
                self.open_ended = 0;

                if let Some(vd) = version_directive {
                    implicit = false;
                    self.write_indicator(b"%YAML", true, false, false)?;
                    if vd.minor == 1 {
                        self.write_indicator(b"1.1", true, false, false)?;
                    } else {
                        self.write_indicator(b"1.2", true, false, false)?;
                    }
                    self.write_indent()?;
                }

                if !tag_directives.is_empty() {
                    implicit = false;
                    for td in tag_directives {
                        self.write_indicator(b"%TAG", true, false, false)?;
                        self.write_tag_handle(cstr(td.handle.as_bytes()))?;
                        self.write_tag_content(cstr(&td.prefix), true)?;
                        self.write_indent()?;
                    }
                }

                if self.check_empty_document() {
                    implicit = false;
                }

                if !implicit {
                    self.write_indent()?;
                    self.write_indicator(b"---", true, false, false)?;
                    if self.canonical {
                        self.write_indent()?;
                    }
                }

                self.state = EmitterState::DocumentContent;

                self.open_ended = 0;
                Ok(())
            }
            EventData::StreamEnd => {
                // This can happen if a block scalar with trailing empty lines is at the end of the stream.
                if self.open_ended == 2 {
                    self.write_indicator(b"...", true, false, false)?;
                    self.open_ended = 0;
                    self.write_indent()?;
                }
                self.flush_buffer()?;

                self.state = EmitterState::End;

                Ok(())
            }
            _ => Err(self.set_emitter_error("expected DOCUMENT-START or STREAM-END")),
        }
    }

    // C: src/emitter.c:690
    fn emit_document_content(&mut self, event: &Event) -> Result<(), Fail> {
        self.states.push(EmitterState::DocumentEnd);

        self.emit_node(event, true, false, false, false)
    }

    // C: src/emitter.c:703
    fn emit_document_end(&mut self, event: &Event) -> Result<(), Fail> {
        if let EventData::DocumentEnd { implicit } = &event.data {
            self.write_indent()?;
            if !*implicit {
                self.write_indicator(b"...", true, false, false)?;
                self.open_ended = 0;
                self.write_indent()?;
            } else if self.open_ended == 0 {
                self.open_ended = 1;
            }
            self.flush_buffer()?;

            self.state = EmitterState::DocumentStart;

            self.tag_directives.clear();

            return Ok(());
        }

        Err(self.set_emitter_error("expected DOCUMENT-END"))
    }

    // C: src/emitter.c:743
    fn emit_flow_sequence_item(&mut self, event: &Event, first: bool) -> Result<(), Fail> {
        if first {
            self.write_indicator(b"[", true, true, false)?;
            self.increase_indent(true, false)?;
            self.flow_level = self.flow_level.wrapping_add(1);
        }

        if matches!(event.data, EventData::SequenceEnd) {
            self.flow_level = self.flow_level.wrapping_sub(1);
            self.indent = self.pop_indent();
            if self.canonical && !first {
                self.write_indicator(b",", false, false, false)?;
                self.write_indent()?;
            }
            self.write_indicator(b"]", false, false, false)?;
            self.state = self.pop_state();

            return Ok(());
        }

        if !first {
            self.write_indicator(b",", false, false, false)?;
        }

        if self.canonical || self.column > self.best_width {
            self.write_indent()?;
        }
        self.states.push(EmitterState::FlowSequenceItem);

        self.emit_node(event, false, true, false, false)
    }

    // C: src/emitter.c:795
    fn emit_flow_mapping_key(&mut self, event: &Event, first: bool) -> Result<(), Fail> {
        if first {
            self.write_indicator(b"{", true, true, false)?;
            self.increase_indent(true, false)?;
            self.flow_level = self.flow_level.wrapping_add(1);
        }

        if matches!(event.data, EventData::MappingEnd) {
            self.flow_level = self.flow_level.wrapping_sub(1);
            self.indent = self.pop_indent();
            if self.canonical && !first {
                self.write_indicator(b",", false, false, false)?;
                self.write_indent()?;
            }
            self.write_indicator(b"}", false, false, false)?;
            self.state = self.pop_state();

            return Ok(());
        }

        if !first {
            self.write_indicator(b",", false, false, false)?;
        }
        if self.canonical || self.column > self.best_width {
            self.write_indent()?;
        }

        if !self.canonical && self.check_simple_key(event) {
            self.states.push(EmitterState::FlowMappingSimpleValue);

            self.emit_node(event, false, false, true, true)
        } else {
            self.write_indicator(b"?", true, false, false)?;
            self.states.push(EmitterState::FlowMappingValue);

            self.emit_node(event, false, false, true, false)
        }
    }

    // C: src/emitter.c:856
    fn emit_flow_mapping_value(&mut self, event: &Event, simple: bool) -> Result<(), Fail> {
        if simple {
            self.write_indicator(b":", false, false, false)?;
        } else {
            if self.canonical || self.column > self.best_width {
                self.write_indent()?;
            }
            self.write_indicator(b":", true, false, false)?;
        }
        self.states.push(EmitterState::FlowMappingKey);
        self.emit_node(event, false, false, true, false)
    }

    // C: src/emitter.c:880
    fn emit_block_sequence_item(&mut self, event: &Event, first: bool) -> Result<(), Fail> {
        if first {
            let indentless = self.mapping_context && !self.indention;
            self.increase_indent(false, indentless)?;
        }

        if matches!(event.data, EventData::SequenceEnd) {
            self.indent = self.pop_indent();
            self.state = self.pop_state();

            return Ok(());
        }

        self.write_indent()?;
        self.write_indicator(b"-", true, false, true)?;
        self.states.push(EmitterState::BlockSequenceItem);

        self.emit_node(event, false, true, false, false)
    }

    // C: src/emitter.c:910
    fn emit_block_mapping_key(&mut self, event: &Event, first: bool) -> Result<(), Fail> {
        if first {
            self.increase_indent(false, false)?;
        }

        if matches!(event.data, EventData::MappingEnd) {
            self.indent = self.pop_indent();
            self.state = self.pop_state();

            return Ok(());
        }

        self.write_indent()?;

        if self.check_simple_key(event) {
            self.states.push(EmitterState::BlockMappingSimpleValue);

            self.emit_node(event, false, false, true, true)
        } else {
            self.write_indicator(b"?", true, false, true)?;
            self.states.push(EmitterState::BlockMappingValue);

            self.emit_node(event, false, false, true, false)
        }
    }

    // C: src/emitter.c:949
    fn emit_block_mapping_value(&mut self, event: &Event, simple: bool) -> Result<(), Fail> {
        if simple {
            self.write_indicator(b":", false, false, false)?;
        } else {
            self.write_indent()?;
            self.write_indicator(b":", true, false, true)?;
        }
        self.states.push(EmitterState::BlockMappingKey);

        self.emit_node(event, false, false, true, false)
    }

    // C: src/emitter.c:972
    fn emit_node(
        &mut self,
        event: &Event,
        root: bool,
        sequence: bool,
        mapping: bool,
        simple_key: bool,
    ) -> Result<(), Fail> {
        self.root_context = root;
        self.sequence_context = sequence;
        self.mapping_context = mapping;
        self.simple_key_context = simple_key;

        match &event.data {
            EventData::Alias { .. } => self.emit_alias(event),
            EventData::Scalar { .. } => self.emit_scalar(event),
            EventData::SequenceStart { .. } => self.emit_sequence_start(event),
            EventData::MappingStart { .. } => self.emit_mapping_start(event),
            _ => {
                Err(self
                    .set_emitter_error("expected SCALAR, SEQUENCE-START, MAPPING-START, or ALIAS"))
            }
        }
    }

    // C: src/emitter.c:1003
    fn emit_alias(&mut self, _event: &Event) -> Result<(), Fail> {
        self.process_anchor()?;
        if self.simple_key_context {
            self.put(b' ')?;
        }
        self.state = self.pop_state();

        Ok(())
    }

    // C: src/emitter.c:1019
    fn emit_scalar(&mut self, event: &Event) -> Result<(), Fail> {
        self.select_scalar_style(event)?;
        self.process_anchor()?;
        self.process_tag()?;
        self.increase_indent(true, false)?;
        if let EventData::Scalar { value, .. } = &event.data {
            self.process_scalar(value.as_bytes())?;
        }
        self.indent = self.pop_indent();
        self.state = self.pop_state();

        Ok(())
    }

    // C: src/emitter.c:1041
    fn emit_sequence_start(&mut self, event: &Event) -> Result<(), Fail> {
        self.process_anchor()?;
        self.process_tag()?;

        let flow_style = matches!(
            event.data,
            EventData::SequenceStart {
                style: SequenceStyle::Flow,
                ..
            }
        );
        if self.flow_level != 0 || self.canonical || flow_style || self.check_empty_sequence() {
            self.state = EmitterState::FlowSequenceFirstItem;
        } else {
            self.state = EmitterState::BlockSequenceFirstItem;
        }

        Ok(())
    }

    // C: src/emitter.c:1065
    fn emit_mapping_start(&mut self, event: &Event) -> Result<(), Fail> {
        self.process_anchor()?;
        self.process_tag()?;

        let flow_style = matches!(
            event.data,
            EventData::MappingStart {
                style: MappingStyle::Flow,
                ..
            }
        );
        if self.flow_level != 0 || self.canonical || flow_style || self.check_empty_mapping() {
            self.state = EmitterState::FlowMappingFirstKey;
        } else {
            self.state = EmitterState::BlockMappingFirstKey;
        }

        Ok(())
    }

    // C: src/emitter.c:1089
    fn check_empty_document(&self) -> bool {
        false
    }

    // C: src/emitter.c:1099
    fn check_empty_sequence(&self) -> bool {
        if self.events.len() < 2 {
            return false;
        }

        matches!(self.events[0].data, EventData::SequenceStart { .. })
            && matches!(self.events[1].data, EventData::SequenceEnd)
    }

    // C: src/emitter.c:1112
    fn check_empty_mapping(&self) -> bool {
        if self.events.len() < 2 {
            return false;
        }

        matches!(self.events[0].data, EventData::MappingStart { .. })
            && matches!(self.events[1].data, EventData::MappingEnd)
    }

    // C: src/emitter.c:1125
    fn check_simple_key(&self, event: &Event) -> bool {
        let mut length: usize = 0;
        let anchor_length = self.anchor_data.anchor.as_ref().map_or(0, |a| a.len());
        let handle_length = self.tag_data.handle.as_ref().map_or(0, |h| h.len());
        let suffix_length = self.tag_data.suffix.as_ref().map_or(0, |s| s.len());

        match &event.data {
            EventData::Alias { .. } => {
                length += anchor_length;
            }
            EventData::Scalar { .. } => {
                if self.scalar_data.multiline {
                    return false;
                }
                length += anchor_length + handle_length + suffix_length + self.scalar_data.length;
            }
            EventData::SequenceStart { .. } => {
                if !self.check_empty_sequence() {
                    return false;
                }
                length += anchor_length + handle_length + suffix_length;
            }
            EventData::MappingStart { .. } => {
                if !self.check_empty_mapping() {
                    return false;
                }
                length += anchor_length + handle_length + suffix_length;
            }
            _ => return false,
        }

        length <= 128
    }

    // C: src/emitter.c:1177
    fn select_scalar_style(&mut self, event: &Event) -> Result<(), Fail> {
        let (plain_implicit, quoted_implicit, mut style) = match &event.data {
            EventData::Scalar {
                plain_implicit,
                quoted_implicit,
                style,
                ..
            } => (*plain_implicit, *quoted_implicit, *style),
            _ => (false, false, ScalarStyle::Any),
        };
        let no_tag = self.tag_data.handle.is_none() && self.tag_data.suffix.is_none();

        if no_tag && !plain_implicit && !quoted_implicit {
            return Err(self.set_emitter_error("neither tag nor implicit flags are specified"));
        }

        if style == ScalarStyle::Any {
            style = ScalarStyle::Plain;
        }

        if self.canonical {
            style = ScalarStyle::DoubleQuoted;
        }

        if self.simple_key_context && self.scalar_data.multiline {
            style = ScalarStyle::DoubleQuoted;
        }

        if style == ScalarStyle::Plain {
            if (self.flow_level != 0 && !self.scalar_data.flow_plain_allowed)
                || (self.flow_level == 0 && !self.scalar_data.block_plain_allowed)
            {
                style = ScalarStyle::SingleQuoted;
            }
            if self.scalar_data.length == 0 && (self.flow_level != 0 || self.simple_key_context) {
                style = ScalarStyle::SingleQuoted;
            }
            if no_tag && !plain_implicit {
                style = ScalarStyle::SingleQuoted;
            }
        }

        if style == ScalarStyle::SingleQuoted && !self.scalar_data.single_quoted_allowed {
            style = ScalarStyle::DoubleQuoted;
        }

        if (style == ScalarStyle::Literal || style == ScalarStyle::Folded)
            && (!self.scalar_data.block_allowed || self.flow_level != 0 || self.simple_key_context)
        {
            style = ScalarStyle::DoubleQuoted;
        }

        if no_tag && !quoted_implicit && style != ScalarStyle::Plain {
            self.tag_data.handle = Some(b"!".to_vec());
        }

        self.scalar_data.style = style;

        Ok(())
    }

    // C: src/emitter.c:1257
    fn process_anchor(&mut self) -> Result<(), Fail> {
        let anchor = match &self.anchor_data.anchor {
            Some(a) => a.clone(),
            None => return Ok(()),
        };

        let indicator: &[u8] = if self.anchor_data.alias { b"*" } else { b"&" };
        self.write_indicator(indicator, true, false, false)?;

        self.write_anchor(&anchor)
    }

    // C: src/emitter.c:1275
    fn process_tag(&mut self) -> Result<(), Fail> {
        if self.tag_data.handle.is_none() && self.tag_data.suffix.is_none() {
            return Ok(());
        }

        let handle = self.tag_data.handle.clone();
        let suffix = self.tag_data.suffix.clone();

        if let Some(handle) = handle {
            self.write_tag_handle(&handle)?;
            if let Some(suffix) = suffix {
                self.write_tag_content(&suffix, false)?;
            }
        } else {
            self.write_indicator(b"!<", true, false, false)?;
            self.write_tag_content(suffix.as_deref().unwrap_or(&[]), false)?;
            self.write_indicator(b">", false, false, false)?;
        }

        Ok(())
    }

    // C: src/emitter.c:1311
    fn process_scalar(&mut self, value: &[u8]) -> Result<(), Fail> {
        let allow_breaks = !self.simple_key_context;
        match self.scalar_data.style {
            ScalarStyle::Plain => self.write_plain_scalar(value, allow_breaks),
            ScalarStyle::SingleQuoted => self.write_single_quoted_scalar(value, allow_breaks),
            ScalarStyle::DoubleQuoted => self.write_double_quoted_scalar(value, allow_breaks),
            ScalarStyle::Literal => self.write_literal_scalar(value),
            ScalarStyle::Folded => self.write_folded_scalar(value),
            // The C asserts "impossible" here; select_scalar_style never leaves the style at Any.
            ScalarStyle::Any => Err(Fail),
        }
    }

    // C: src/emitter.c:1346
    fn analyze_version_directive(&mut self, vd: VersionDirective) -> Result<(), Fail> {
        if vd.major != 1 || (vd.minor != 1 && vd.minor != 2) {
            return Err(self.set_emitter_error("incompatible %YAML directive"));
        }

        Ok(())
    }

    // C: src/emitter.c:1364
    fn analyze_tag_directive(&mut self, handle: &[u8], prefix: &[u8]) -> Result<(), Fail> {
        let handle = cstr(handle);
        let prefix = cstr(prefix);

        if handle.is_empty() {
            return Err(self.set_emitter_error("tag handle must not be empty"));
        }

        if handle[0] != b'!' {
            return Err(self.set_emitter_error("tag handle must start with '!'"));
        }

        if handle[handle.len() - 1] != b'!' {
            return Err(self.set_emitter_error("tag handle must end with '!'"));
        }

        // The C walks `handle.pointer` from 1 while `pointer < end - 1`, checking IS_ALPHA (ASCII only, so one byte
        // per step).
        let mut p = 1;
        while p + 1 < handle.len() {
            if !is_alpha_byte(handle[p]) {
                return Err(self
                    .set_emitter_error("tag handle must contain alphanumerical characters only"));
            }
            p += 1;
        }

        if prefix.is_empty() {
            return Err(self.set_emitter_error("tag prefix must not be empty"));
        }

        Ok(())
    }

    // C: src/emitter.c:1421
    fn analyze_anchor(&mut self, anchor: &[u8], alias: bool) -> Result<(), Fail> {
        let anchor = cstr(anchor);

        if anchor.is_empty() {
            return Err(self.set_emitter_error(if alias {
                "alias value must not be empty"
            } else {
                "anchor value must not be empty"
            }));
        }

        if !is_alpha_str(anchor) {
            return Err(self.set_emitter_error(if alias {
                "alias value must contain alphanumerical characters only"
            } else {
                "anchor value must contain alphanumerical characters only"
            }));
        }

        self.anchor_data.anchor = Some(anchor.to_vec());
        self.anchor_data.alias = alias;

        Ok(())
    }

    // C: src/emitter.c:1455
    fn analyze_tag(&mut self, tag: &[u8]) -> Result<(), Fail> {
        let tag = cstr(tag);

        if tag.is_empty() {
            return Err(self.set_emitter_error("tag value must not be empty"));
        }

        for (handle, prefix) in &self.tag_directives {
            let prefix_length = prefix.len();
            if prefix_length < tag.len() && tag[..prefix_length] == prefix[..] {
                self.tag_data.handle = Some(handle.clone());
                self.tag_data.suffix = Some(tag[prefix_length..].to_vec());
                return Ok(());
            }
        }

        self.tag_data.suffix = Some(tag.to_vec());

        Ok(())
    }

    // C: src/emitter.c:1493
    fn analyze_scalar(&mut self, s: &[u8]) -> Result<(), Fail> {
        let length = s.len();

        let mut block_indicators = false;
        let mut flow_indicators = false;
        let mut line_breaks = false;
        let mut special_characters = false;

        let mut leading_space = false;
        let mut leading_break = false;
        let mut trailing_space = false;
        let mut trailing_break = false;
        let mut break_space = false;
        let mut space_break = false;

        let mut previous_space = false;
        let mut previous_break = false;

        self.scalar_data.length = length;

        if length == 0 {
            self.scalar_data.multiline = false;
            self.scalar_data.flow_plain_allowed = false;
            self.scalar_data.block_plain_allowed = true;
            self.scalar_data.single_quoted_allowed = true;
            self.scalar_data.block_allowed = false;

            return Ok(());
        }

        if (at(s, 0) == b'-' && at(s, 1) == b'-' && at(s, 2) == b'-')
            || (at(s, 0) == b'.' && at(s, 1) == b'.' && at(s, 2) == b'.')
        {
            block_indicators = true;
            flow_indicators = true;
        }

        let mut preceded_by_whitespace = true;
        let mut followed_by_whitespace = is_blankz_at(s, step_at(s, 0));

        let mut p = 0;
        while p < length {
            let c = at(s, p);
            if p == 0 {
                if matches!(
                    c,
                    b'#' | b','
                        | b'['
                        | b']'
                        | b'{'
                        | b'}'
                        | b'&'
                        | b'*'
                        | b'!'
                        | b'|'
                        | b'>'
                        | b'\''
                        | b'"'
                        | b'%'
                        | b'@'
                        | b'`'
                ) {
                    flow_indicators = true;
                    block_indicators = true;
                }

                if c == b'?' || c == b':' {
                    flow_indicators = true;
                    if followed_by_whitespace {
                        block_indicators = true;
                    }
                }

                if c == b'-' && followed_by_whitespace {
                    flow_indicators = true;
                    block_indicators = true;
                }
            } else {
                if matches!(c, b',' | b'?' | b'[' | b']' | b'{' | b'}') {
                    flow_indicators = true;
                }

                if c == b':' {
                    flow_indicators = true;
                    if followed_by_whitespace {
                        block_indicators = true;
                    }
                }

                if c == b'#' && preceded_by_whitespace {
                    flow_indicators = true;
                    block_indicators = true;
                }
            }

            if !is_printable_at(s, p) || (c > 0x7F && !self.unicode) {
                special_characters = true;
            }

            if is_break_at(s, p) {
                line_breaks = true;
            }

            let w = step_at(s, p);
            if is_space_at(s, p) {
                if p == 0 {
                    leading_space = true;
                }
                if p + w == length {
                    trailing_space = true;
                }
                if previous_break {
                    break_space = true;
                }
                previous_space = true;
                previous_break = false;
            } else if is_break_at(s, p) {
                if p == 0 {
                    leading_break = true;
                }
                if p + w == length {
                    trailing_break = true;
                }
                if previous_space {
                    space_break = true;
                }
                previous_space = false;
                previous_break = true;
            } else {
                previous_space = false;
                previous_break = false;
            }

            preceded_by_whitespace = is_blankz_at(s, p);
            p += w;
            if p != length {
                followed_by_whitespace = is_blankz_at(s, p + step_at(s, p));
            }
        }

        self.scalar_data.multiline = line_breaks;

        self.scalar_data.flow_plain_allowed = true;
        self.scalar_data.block_plain_allowed = true;
        self.scalar_data.single_quoted_allowed = true;
        self.scalar_data.block_allowed = true;

        if leading_space || leading_break || trailing_space || trailing_break {
            self.scalar_data.flow_plain_allowed = false;
            self.scalar_data.block_plain_allowed = false;
        }

        if trailing_space {
            self.scalar_data.block_allowed = false;
        }

        if break_space {
            self.scalar_data.flow_plain_allowed = false;
            self.scalar_data.block_plain_allowed = false;
            self.scalar_data.single_quoted_allowed = false;
        }

        if space_break || special_characters {
            self.scalar_data.flow_plain_allowed = false;
            self.scalar_data.block_plain_allowed = false;
            self.scalar_data.single_quoted_allowed = false;
            self.scalar_data.block_allowed = false;
        }

        if line_breaks {
            self.scalar_data.flow_plain_allowed = false;
            self.scalar_data.block_plain_allowed = false;
        }

        if flow_indicators {
            self.scalar_data.flow_plain_allowed = false;
        }

        if block_indicators {
            self.scalar_data.block_plain_allowed = false;
        }

        Ok(())
    }

    // C: src/emitter.c:1778
    fn analyze_event(&mut self, event: &Event) -> Result<(), Fail> {
        self.anchor_data.anchor = None;
        self.tag_data.handle = None;
        self.tag_data.suffix = None;
        self.scalar_data.length = 0;

        match &event.data {
            EventData::Alias { anchor } => {
                self.analyze_anchor(anchor.as_bytes(), true)?;
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                quoted_implicit,
                ..
            } => {
                if let Some(anchor) = anchor {
                    self.analyze_anchor(anchor.as_bytes(), false)?;
                }
                if let Some(tag) = tag {
                    if self.canonical || (!*plain_implicit && !*quoted_implicit) {
                        self.analyze_tag(tag)?;
                    }
                }
                self.analyze_scalar(value.as_bytes())?;
            }
            EventData::SequenceStart {
                anchor,
                tag,
                implicit,
                ..
            } => {
                if let Some(anchor) = anchor {
                    self.analyze_anchor(anchor.as_bytes(), false)?;
                }
                if let Some(tag) = tag {
                    if self.canonical || !*implicit {
                        self.analyze_tag(tag)?;
                    }
                }
            }
            EventData::MappingStart {
                anchor,
                tag,
                implicit,
                ..
            } => {
                if let Some(anchor) = anchor {
                    self.analyze_anchor(anchor.as_bytes(), false)?;
                }
                if let Some(tag) = tag {
                    if self.canonical || !*implicit {
                        self.analyze_tag(tag)?;
                    }
                }
            }
            _ => {}
        }

        Ok(())
    }

    // -----------------------------------------------------------------------------------------------------------
    // Output macros (C: PUT, PUT_BREAK, WRITE, WRITE_BREAK).
    // -----------------------------------------------------------------------------------------------------------

    /// C: `PUT`.
    fn put(&mut self, value: u8) -> Result<(), Fail> {
        flush_check!(self);
        self.buf.push(value);
        self.column = self.column.wrapping_add(1);
        Ok(())
    }

    /// C: `PUT_BREAK`.
    fn put_break(&mut self) -> Result<(), Fail> {
        flush_check!(self);
        match self.line_break {
            Break::Cr => self.buf.push(b'\r'),
            Break::Ln => self.buf.push(b'\n'),
            Break::CrLn => {
                self.buf.push(b'\r');
                self.buf.push(b'\n');
            }
            Break::Any => {}
        }
        self.column = 0;
        self.line = self.line.wrapping_add(1);
        Ok(())
    }

    /// C: `COPY(emitter->buffer, string)`: copy the character at `*pos` and advance. (DEVIATION: a byte that is not
    /// a UTF-8 lead byte is copied as one byte; the C would not advance and spin forever.)
    fn copy_char(&mut self, s: &[u8], pos: &mut usize) {
        let w = step_at(s, *pos);
        let end = (*pos + w).min(s.len());
        self.buf.extend_from_slice(&s[*pos..end]);
        *pos += w;
    }

    /// C: `WRITE`.
    fn write_char(&mut self, s: &[u8], pos: &mut usize) -> Result<(), Fail> {
        flush_check!(self);
        self.copy_char(s, pos);
        self.column = self.column.wrapping_add(1);
        Ok(())
    }

    /// C: `WRITE_BREAK`.
    fn write_break(&mut self, s: &[u8], pos: &mut usize) -> Result<(), Fail> {
        flush_check!(self);
        if at(s, *pos) == b'\n' {
            self.put_break()?;
            *pos += 1;
        } else {
            self.copy_char(s, pos);
            self.column = 0;
            self.line = self.line.wrapping_add(1);
        }
        Ok(())
    }

    // C: src/emitter.c:1782
    fn write_bom(&mut self) -> Result<(), Fail> {
        flush_check!(self);

        self.buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]);

        Ok(())
    }

    // C: src/emitter.c:1792
    fn write_indent(&mut self) -> Result<(), Fail> {
        let indent = if self.indent >= 0 { self.indent } else { 0 };

        if !self.indention || self.column > indent || (self.column == indent && !self.whitespace) {
            self.put_break()?;
        }

        while self.column < indent {
            self.put(b' ')?;
        }

        self.whitespace = true;
        self.indention = true;

        Ok(())
    }

    // C: src/emitter.c:1808
    fn write_indicator(
        &mut self,
        indicator: &[u8],
        need_whitespace: bool,
        is_whitespace: bool,
        is_indention: bool,
    ) -> Result<(), Fail> {
        if need_whitespace && !self.whitespace {
            self.put(b' ')?;
        }

        let mut p = 0;
        while p != indicator.len() {
            self.write_char(indicator, &mut p)?;
        }

        self.whitespace = is_whitespace;
        self.indention = self.indention && is_indention;

        Ok(())
    }

    // C: src/emitter.c:1832
    fn write_anchor(&mut self, value: &[u8]) -> Result<(), Fail> {
        let mut p = 0;
        while p != value.len() {
            self.write_char(value, &mut p)?;
        }

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:1848
    fn write_tag_handle(&mut self, value: &[u8]) -> Result<(), Fail> {
        if !self.whitespace {
            self.put(b' ')?;
        }

        let mut p = 0;
        while p != value.len() {
            self.write_char(value, &mut p)?;
        }

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:1868
    fn write_tag_content(&mut self, value: &[u8], need_whitespace: bool) -> Result<(), Fail> {
        if need_whitespace && !self.whitespace {
            self.put(b' ')?;
        }

        let mut p = 0;
        while p != value.len() {
            let c = value[p];
            if is_alpha_byte(c)
                || matches!(
                    c,
                    b';' | b'/'
                        | b'?'
                        | b':'
                        | b'@'
                        | b'&'
                        | b'='
                        | b'+'
                        | b'$'
                        | b','
                        | b'_'
                        | b'.'
                        | b'~'
                        | b'*'
                        | b'\''
                        | b'('
                        | b')'
                        | b'['
                        | b']'
                )
            {
                self.write_char(value, &mut p)?;
            } else {
                // DEVIATION: a byte that is not a UTF-8 lead byte has width 0 in the C, which then never advances
                // (endless loop); a truncated character is cut at the end of the string (the C reads on past it).
                let width = step_at(value, p);
                let end = (p + width).min(value.len());
                while p < end {
                    let v = value[p] as u32;
                    p += 1;
                    self.put(b'%')?;
                    self.put(
                        ((v >> 4)
                            + if (v >> 4) < 10 {
                                b'0' as u32
                            } else {
                                b'A' as u32 - 10
                            }) as u8,
                    )?;
                    self.put(
                        ((v & 0x0F)
                            + if (v & 0x0F) < 10 {
                                b'0' as u32
                            } else {
                                b'A' as u32 - 10
                            }) as u8,
                    )?;
                }
            }
        }

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:1917
    fn write_plain_scalar(&mut self, s: &[u8], allow_breaks: bool) -> Result<(), Fail> {
        let length = s.len();
        let mut spaces = false;
        let mut breaks = false;

        // Avoid trailing spaces for empty values in block mode; see the C comment.
        if !self.whitespace && (length != 0 || self.flow_level != 0) {
            self.put(b' ')?;
        }

        let mut p = 0;
        while p != length {
            if is_space_at(s, p) {
                if allow_breaks
                    && !spaces
                    && self.column > self.best_width
                    && !is_space_at(s, p + 1)
                {
                    self.write_indent()?;
                    p += step_at(s, p);
                } else {
                    self.write_char(s, &mut p)?;
                }
                spaces = true;
            } else if is_break_at(s, p) {
                if !breaks && at(s, p) == b'\n' {
                    self.put_break()?;
                }
                self.write_break(s, &mut p)?;
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent()?;
                }
                self.write_char(s, &mut p)?;
                self.indention = false;
                spaces = false;
                breaks = false;
            }
        }

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:1987
    fn write_single_quoted_scalar(&mut self, s: &[u8], allow_breaks: bool) -> Result<(), Fail> {
        let length = s.len();
        let mut spaces = false;
        let mut breaks = false;

        self.write_indicator(b"'", true, false, false)?;

        let mut p = 0;
        while p != length {
            if is_space_at(s, p) {
                if allow_breaks
                    && !spaces
                    && self.column > self.best_width
                    && p != 0
                    && p != length - 1
                    && !is_space_at(s, p + 1)
                {
                    self.write_indent()?;
                    p += step_at(s, p);
                } else {
                    self.write_char(s, &mut p)?;
                }
                spaces = true;
            } else if is_break_at(s, p) {
                if !breaks && at(s, p) == b'\n' {
                    self.put_break()?;
                }
                self.write_break(s, &mut p)?;
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent()?;
                }
                if at(s, p) == b'\'' {
                    self.put(b'\'')?;
                }
                self.write_char(s, &mut p)?;
                self.indention = false;
                spaces = false;
                breaks = false;
            }
        }

        if breaks {
            self.write_indent()?;
        }

        self.write_indicator(b"'", false, false, false)?;

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:2060
    fn write_double_quoted_scalar(&mut self, s: &[u8], allow_breaks: bool) -> Result<(), Fail> {
        let length = s.len();
        let mut spaces = false;

        self.write_indicator(b"\"", true, false, false)?;

        let mut p = 0;
        while p != length {
            let c = at(s, p);
            if !is_printable_at(s, p)
                || (!self.unicode && c > 0x7F)
                || is_bom_at(s, p)
                || is_break_at(s, p)
                || c == b'"'
                || c == b'\\'
            {
                let octet = c;
                let mut width: u32 = if octet & 0x80 == 0x00 {
                    1
                } else if octet & 0xE0 == 0xC0 {
                    2
                } else if octet & 0xF0 == 0xE0 {
                    3
                } else if octet & 0xF8 == 0xF0 {
                    4
                } else {
                    0
                };
                let mut value: u32 = if octet & 0x80 == 0x00 {
                    (octet & 0x7F) as u32
                } else if octet & 0xE0 == 0xC0 {
                    (octet & 0x1F) as u32
                } else if octet & 0xF0 == 0xE0 {
                    (octet & 0x0F) as u32
                } else if octet & 0xF8 == 0xF0 {
                    (octet & 0x07) as u32
                } else {
                    0
                };
                for k in 1..width as usize {
                    value = (value << 6).wrapping_add((at(s, p + k) & 0x3F) as u32);
                }
                p += (width as usize).max(1);

                self.put(b'\\')?;

                match value {
                    0x00 => self.put(b'0')?,
                    0x07 => self.put(b'a')?,
                    0x08 => self.put(b'b')?,
                    0x09 => self.put(b't')?,
                    0x0A => self.put(b'n')?,
                    0x0B => self.put(b'v')?,
                    0x0C => self.put(b'f')?,
                    0x0D => self.put(b'r')?,
                    0x1B => self.put(b'e')?,
                    0x22 => self.put(b'"')?,
                    0x5C => self.put(b'\\')?,
                    0x85 => self.put(b'N')?,
                    0xA0 => self.put(b'_')?,
                    0x2028 => self.put(b'L')?,
                    0x2029 => self.put(b'P')?,
                    _ => {
                        if value <= 0xFF {
                            self.put(b'x')?;
                            width = 2;
                        } else if value <= 0xFFFF {
                            self.put(b'u')?;
                            width = 4;
                        } else {
                            self.put(b'U')?;
                            width = 8;
                        }
                        let mut k = (width as i32 - 1) * 4;
                        while k >= 0 {
                            let digit = (value >> k) & 0x0F;
                            self.put(
                                (digit
                                    + if digit < 10 {
                                        b'0' as u32
                                    } else {
                                        b'A' as u32 - 10
                                    }) as u8,
                            )?;
                            k -= 4;
                        }
                    }
                }
                spaces = false;
            } else if is_space_at(s, p) {
                if allow_breaks
                    && !spaces
                    && self.column > self.best_width
                    && p != 0
                    && p != length - 1
                {
                    self.write_indent()?;
                    if is_space_at(s, p + 1) {
                        self.put(b'\\')?;
                    }
                    p += step_at(s, p);
                } else {
                    self.write_char(s, &mut p)?;
                }
                spaces = true;
            } else {
                self.write_char(s, &mut p)?;
                spaces = false;
            }
        }

        self.write_indicator(b"\"", false, false, false)?;

        self.whitespace = false;
        self.indention = false;

        Ok(())
    }

    // C: src/emitter.c:2243
    fn write_block_scalar_hints(&mut self, s: &[u8]) -> Result<(), Fail> {
        let mut chomp_hint: Option<&[u8]> = None;

        if is_space_at(s, 0) || is_break_at(s, 0) {
            let indent_hint = [b'0'.wrapping_add(self.best_indent as u8)];
            self.write_indicator(&indent_hint, false, false, false)?;
        }

        self.open_ended = 0;

        let mut p = s.len();
        if p == 0 {
            chomp_hint = Some(b"-");
        } else {
            loop {
                p -= 1;
                if p == 0 || (s[p] & 0xC0) != 0x80 {
                    break;
                }
            }
            if !is_break_at(s, p) {
                chomp_hint = Some(b"-");
            } else if p == 0 {
                chomp_hint = Some(b"+");
                self.open_ended = 2;
            } else {
                loop {
                    p -= 1;
                    if p == 0 || (s[p] & 0xC0) != 0x80 {
                        break;
                    }
                }
                if is_break_at(s, p) {
                    chomp_hint = Some(b"+");
                    self.open_ended = 2;
                }
            }
        }

        if let Some(hint) = chomp_hint {
            self.write_indicator(hint, false, false, false)?;
        }

        Ok(())
    }

    // C: src/emitter.c:2310
    fn write_literal_scalar(&mut self, s: &[u8]) -> Result<(), Fail> {
        let length = s.len();
        let mut breaks = true;

        self.write_indicator(b"|", true, false, false)?;
        self.write_block_scalar_hints(s)?;
        self.put_break()?;
        self.indention = true;
        self.whitespace = true;

        let mut p = 0;
        while p != length {
            if is_break_at(s, p) {
                self.write_break(s, &mut p)?;
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent()?;
                }
                self.write_char(s, &mut p)?;
                self.indention = false;
                breaks = false;
            }
        }

        Ok(())
    }

    // C: src/emitter.c:2346
    fn write_folded_scalar(&mut self, s: &[u8]) -> Result<(), Fail> {
        let length = s.len();
        let mut breaks = true;
        let mut leading_spaces = true;

        self.write_indicator(b">", true, false, false)?;
        self.write_block_scalar_hints(s)?;
        self.put_break()?;
        self.indention = true;
        self.whitespace = true;

        let mut p = 0;
        while p != length {
            if is_break_at(s, p) {
                if !breaks && !leading_spaces && at(s, p) == b'\n' {
                    let mut k = 0;
                    while is_break_at(s, p + k) {
                        k += width_at(s, p + k);
                    }
                    if !is_blankz_at(s, p + k) {
                        self.put_break()?;
                    }
                }
                self.write_break(s, &mut p)?;
                self.indention = true;
                breaks = true;
            } else {
                if breaks {
                    self.write_indent()?;
                    leading_spaces = is_blank_at(s, p);
                }
                if !breaks
                    && is_space_at(s, p)
                    && !is_space_at(s, p + 1)
                    && self.column > self.best_width
                {
                    self.write_indent()?;
                    p += step_at(s, p);
                } else {
                    self.write_char(s, &mut p)?;
                }
                self.indention = false;
                breaks = false;
            }
        }

        Ok(())
    }
}

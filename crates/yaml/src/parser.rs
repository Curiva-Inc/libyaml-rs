//! Event parser. C: src/parser.c.

use crate::api::Parser;
use crate::types::*;

/// The type of a token, for the `token->type` comparisons of the C.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tt {
    None,
    StreamStart,
    StreamEnd,
    VersionDirective,
    TagDirective,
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
    Alias,
    Anchor,
    Tag,
    Scalar,
}

fn token_type(data: &TokenData) -> Tt {
    match data {
        TokenData::None => Tt::None,
        TokenData::StreamStart { .. } => Tt::StreamStart,
        TokenData::StreamEnd => Tt::StreamEnd,
        TokenData::VersionDirective { .. } => Tt::VersionDirective,
        TokenData::TagDirective { .. } => Tt::TagDirective,
        TokenData::DocumentStart => Tt::DocumentStart,
        TokenData::DocumentEnd => Tt::DocumentEnd,
        TokenData::BlockSequenceStart => Tt::BlockSequenceStart,
        TokenData::BlockMappingStart => Tt::BlockMappingStart,
        TokenData::BlockEnd => Tt::BlockEnd,
        TokenData::FlowSequenceStart => Tt::FlowSequenceStart,
        TokenData::FlowSequenceEnd => Tt::FlowSequenceEnd,
        TokenData::FlowMappingStart => Tt::FlowMappingStart,
        TokenData::FlowMappingEnd => Tt::FlowMappingEnd,
        TokenData::BlockEntry => Tt::BlockEntry,
        TokenData::FlowEntry => Tt::FlowEntry,
        TokenData::Key => Tt::Key,
        TokenData::Value => Tt::Value,
        TokenData::Alias { .. } => Tt::Alias,
        TokenData::Anchor { .. } => Tt::Anchor,
        TokenData::Tag { .. } => Tt::Tag,
        TokenData::Scalar { .. } => Tt::Scalar,
    }
}

/// The bytes of `s` up to the first NUL: what a C string consumer (`strlen`, `strcmp`) sees.
fn cstr(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(n) => &s[..n],
        None => s,
    }
}

/// What a peeked token looks like to the state machine: its type and marks.
type Peek = (Tt, Mark, Mark);

fn event(data: EventData, start_mark: Mark, end_mark: Mark) -> Event {
    Event {
        data,
        start_mark,
        end_mark,
    }
}

impl Parser {
    /// C: `PEEK_TOKEN`: the type and marks of the head token, fetching more tokens if needed.
    fn peek_token(&mut self) -> Result<Peek, Fail> {
        if !self.token_available {
            self.fetch_more_tokens()?;
        }
        match self.tokens.front() {
            Some(t) => Ok((token_type(&t.data), t.start_mark, t.end_mark)),
            None => Err(Fail),
        }
    }

    /// C: `SKIP_TOKEN`. Returns the skipped token (the C leaves its strings to the event that takes them over).
    fn skip_token(&mut self) -> Token {
        self.token_available = false;
        self.tokens_parsed += 1;
        let token = self.tokens.pop_front().unwrap_or_default();
        self.stream_end_produced = matches!(token.data, TokenData::StreamEnd);
        token
    }

    fn pop_state(&mut self) -> ParserState {
        self.states.pop().unwrap_or_default()
    }

    fn pop_mark(&mut self) -> Mark {
        self.marks.pop().unwrap_or_default()
    }

    /// Reads the next event. A stream is `StreamStart`, then for each document `DocumentStart`, one node and
    /// `DocumentEnd`, then `StreamEnd`; a node is a `Scalar`, an `Alias`, or a `SequenceStart`/`MappingStart` with
    /// its child nodes up to the matching end event. Tag handles are resolved to full tags here; aliases are not
    /// checked against anchors (the loader does that).
    ///
    /// C: `yaml_parser_parse` (src/parser.c:93). Returns an event with `EventData::None` once the stream has
    /// ended or after an error, as the C function returns 1 with a zeroed event. Do not mix with
    /// [`Parser::scan`] or [`Parser::load`] on the same parser.
    ///
    /// ```
    /// use yaml::{EventData, Parser};
    ///
    /// let mut parser = Parser::new();
    /// parser.set_input_string(b"key: value");
    /// let mut names = Vec::new();
    /// loop {
    ///     let event = parser.parse()?;
    ///     names.push(match event.data {
    ///         EventData::None => break,
    ///         EventData::Scalar { value, .. } => value,
    ///         EventData::MappingStart { .. } => "{".to_string(),
    ///         EventData::MappingEnd => "}".to_string(),
    ///         _ => continue,
    ///     });
    /// }
    /// assert_eq!(names, ["{", "key", "value", "}"]);
    /// # Ok::<(), yaml::Error>(())
    /// ```
    pub fn parse(&mut self) -> Result<Event, Error> {
        if self.stream_end_produced
            || self.err.kind != ErrorType::NoError
            || self.state == ParserState::End
        {
            return Ok(Event::default());
        }
        match self.state_machine() {
            Ok(e) => Ok(e),
            Err(Fail) => Err(self.fail_error()),
        }
    }

    /// C: `yaml_parser_set_parser_error`.
    fn set_parser_error(&mut self, problem: &'static str, problem_mark: Mark) -> Fail {
        self.err.kind = ErrorType::Parser;
        self.err.problem = Some(problem);
        self.err.problem_mark = problem_mark;
        Fail
    }

    /// C: `yaml_parser_set_parser_error_context`.
    fn set_parser_error_context(
        &mut self,
        context: &'static str,
        context_mark: Mark,
        problem: &'static str,
        problem_mark: Mark,
    ) -> Fail {
        self.err.kind = ErrorType::Parser;
        self.err.context = Some(context);
        self.err.context_mark = context_mark;
        self.err.problem = Some(problem);
        self.err.problem_mark = problem_mark;
        Fail
    }

    /// C: `yaml_parser_state_machine` (src/parser.c:148).
    fn state_machine(&mut self) -> Result<Event, Fail> {
        match self.state {
            ParserState::StreamStart => self.parse_stream_start(),
            ParserState::ImplicitDocumentStart => self.parse_document_start(true),
            ParserState::DocumentStart => self.parse_document_start(false),
            ParserState::DocumentContent => self.parse_document_content(),
            ParserState::DocumentEnd => self.parse_document_end(),
            ParserState::BlockNode => self.parse_node(true, false),
            ParserState::BlockNodeOrIndentlessSequence => self.parse_node(true, true),
            ParserState::FlowNode => self.parse_node(false, false),
            ParserState::BlockSequenceFirstEntry => self.parse_block_sequence_entry(true),
            ParserState::BlockSequenceEntry => self.parse_block_sequence_entry(false),
            ParserState::IndentlessSequenceEntry => self.parse_indentless_sequence_entry(),
            ParserState::BlockMappingFirstKey => self.parse_block_mapping_key(true),
            ParserState::BlockMappingKey => self.parse_block_mapping_key(false),
            ParserState::BlockMappingValue => self.parse_block_mapping_value(),
            ParserState::FlowSequenceFirstEntry => self.parse_flow_sequence_entry(true),
            ParserState::FlowSequenceEntry => self.parse_flow_sequence_entry(false),
            ParserState::FlowSequenceEntryMappingKey => {
                self.parse_flow_sequence_entry_mapping_key()
            }
            ParserState::FlowSequenceEntryMappingValue => {
                self.parse_flow_sequence_entry_mapping_value()
            }
            ParserState::FlowSequenceEntryMappingEnd => {
                self.parse_flow_sequence_entry_mapping_end()
            }
            ParserState::FlowMappingFirstKey => self.parse_flow_mapping_key(true),
            ParserState::FlowMappingKey => self.parse_flow_mapping_key(false),
            ParserState::FlowMappingValue => self.parse_flow_mapping_value(false),
            ParserState::FlowMappingEmptyValue => self.parse_flow_mapping_value(true),
            // C: `default: assert(1); return 0` (YAML_PARSE_END_STATE is filtered out by yaml_parser_parse).
            ParserState::End => Err(Fail),
        }
    }

    /// C: `yaml_parser_parse_stream_start` (src/parser.c:240).
    fn parse_stream_start(&mut self) -> Result<Event, Fail> {
        let (tt, start, _) = self.peek_token()?;
        if tt != Tt::StreamStart {
            return Err(self.set_parser_error("did not find expected <stream-start>", start));
        }
        self.state = ParserState::ImplicitDocumentStart;
        let token = self.skip_token();
        let encoding = match token.data {
            TokenData::StreamStart { encoding } => encoding,
            _ => Encoding::Any,
        };
        Ok(event(EventData::StreamStart { encoding }, start, start))
    }

    /// C: `yaml_parser_parse_document_start` (src/parser.c:269).
    fn parse_document_start(&mut self, implicit: bool) -> Result<Event, Fail> {
        let (mut tt, mut start, mut end) = self.peek_token()?;

        // Parse extra document end indicators.
        if !implicit {
            while tt == Tt::DocumentEnd {
                self.skip_token();
                (tt, start, end) = self.peek_token()?;
            }
        }

        if implicit
            && tt != Tt::VersionDirective
            && tt != Tt::TagDirective
            && tt != Tt::DocumentStart
            && tt != Tt::StreamEnd
        {
            // Parse an implicit document.
            self.process_directives()?;
            self.states.push(ParserState::DocumentEnd);
            self.state = ParserState::BlockNode;
            Ok(event(
                EventData::DocumentStart {
                    version_directive: None,
                    tag_directives: Vec::new(),
                    implicit: true,
                },
                start,
                start,
            ))
        } else if tt != Tt::StreamEnd {
            // Parse an explicit document.
            let start_mark = start;
            let (version_directive, tag_directives) = self.process_directives()?;
            let (tt, start, end) = self.peek_token()?;
            if tt != Tt::DocumentStart {
                return Err(self.set_parser_error("did not find expected <document start>", start));
            }
            self.states.push(ParserState::DocumentEnd);
            self.state = ParserState::DocumentContent;
            let end_mark = end;
            self.skip_token();
            Ok(event(
                EventData::DocumentStart {
                    version_directive,
                    tag_directives,
                    implicit: false,
                },
                start_mark,
                end_mark,
            ))
        } else {
            // Parse the stream end.
            self.state = ParserState::End;
            self.skip_token();
            Ok(event(EventData::StreamEnd, start, end))
        }
    }

    /// C: `yaml_parser_parse_document_content` (src/parser.c:360).
    fn parse_document_content(&mut self) -> Result<Event, Fail> {
        let (tt, start, _) = self.peek_token()?;
        if matches!(
            tt,
            Tt::VersionDirective
                | Tt::TagDirective
                | Tt::DocumentStart
                | Tt::DocumentEnd
                | Tt::StreamEnd
        ) {
            self.state = self.pop_state();
            Ok(self.process_empty_scalar(start))
        } else {
            self.parse_node(true, false)
        }
    }

    /// C: `yaml_parser_parse_document_end` (src/parser.c:386).
    fn parse_document_end(&mut self) -> Result<Event, Fail> {
        let (tt, start, end) = self.peek_token()?;
        let start_mark = start;
        let mut end_mark = start;
        let mut implicit = true;
        if tt == Tt::DocumentEnd {
            end_mark = end;
            self.skip_token();
            implicit = false;
        }
        self.tag_directives.clear();
        self.state = ParserState::DocumentStart;
        Ok(event(
            EventData::DocumentEnd { implicit },
            start_mark,
            end_mark,
        ))
    }

    /// C: `yaml_parser_parse_node` (src/parser.c:420). Block context allows block collections;
    /// `indentless_sequence` allows an indentless sequence.
    fn parse_node(&mut self, block: bool, indentless_sequence: bool) -> Result<Event, Fail> {
        let (mut tt, mut tstart, mut tend) = self.peek_token()?;

        if tt == Tt::Alias {
            self.state = self.pop_state();
            let token = self.skip_token();
            let anchor = match token.data {
                TokenData::Alias { value } => value,
                _ => String::new(),
            };
            return Ok(event(
                EventData::Alias { anchor },
                token.start_mark,
                token.end_mark,
            ));
        }

        let mut start_mark = tstart;
        let mut end_mark = tstart;
        let mut tag_mark = Mark::default();
        let mut anchor: Option<String> = None;
        let mut tag_handle: Option<String> = None;
        let mut tag_suffix: Vec<u8> = Vec::new();

        if tt == Tt::Anchor {
            let token = self.skip_token();
            if let TokenData::Anchor { value } = token.data {
                anchor = Some(value);
            }
            start_mark = token.start_mark;
            end_mark = token.end_mark;
            (tt, tstart, tend) = self.peek_token()?;
            if tt == Tt::Tag {
                let token = self.skip_token();
                if let TokenData::Tag { handle, suffix } = token.data {
                    tag_handle = Some(handle);
                    tag_suffix = suffix;
                }
                tag_mark = token.start_mark;
                end_mark = token.end_mark;
                (tt, tstart, tend) = self.peek_token()?;
            }
        } else if tt == Tt::Tag {
            let token = self.skip_token();
            if let TokenData::Tag { handle, suffix } = token.data {
                tag_handle = Some(handle);
                tag_suffix = suffix;
            }
            start_mark = token.start_mark;
            tag_mark = token.start_mark;
            end_mark = token.end_mark;
            (tt, tstart, tend) = self.peek_token()?;
            if tt == Tt::Anchor {
                let token = self.skip_token();
                if let TokenData::Anchor { value } = token.data {
                    anchor = Some(value);
                }
                end_mark = token.end_mark;
                (tt, tstart, tend) = self.peek_token()?;
            }
        }

        // Resolve the tag.
        let mut tag: Option<Vec<u8>> = None;
        if let Some(handle) = tag_handle {
            if handle.is_empty() {
                tag = Some(cstr(&tag_suffix).to_vec());
            } else {
                for directive in &self.tag_directives {
                    if cstr(directive.handle.as_bytes()) == cstr(handle.as_bytes()) {
                        let prefix = cstr(&directive.prefix);
                        let suffix = cstr(&tag_suffix);
                        let mut t = Vec::with_capacity(prefix.len() + suffix.len());
                        t.extend_from_slice(prefix);
                        t.extend_from_slice(suffix);
                        tag = Some(t);
                        break;
                    }
                }
                if tag.is_none() {
                    return Err(self.set_parser_error_context(
                        "while parsing a node",
                        start_mark,
                        "found undefined tag handle",
                        tag_mark,
                    ));
                }
            }
        }

        let implicit = match &tag {
            None => true,
            Some(t) => cstr(t).is_empty(),
        };

        if indentless_sequence && tt == Tt::BlockEntry {
            end_mark = tend;
            self.state = ParserState::IndentlessSequenceEntry;
            return Ok(event(
                EventData::SequenceStart {
                    anchor,
                    tag,
                    implicit,
                    style: SequenceStyle::Block,
                },
                start_mark,
                end_mark,
            ));
        }
        match tt {
            Tt::Scalar => {
                end_mark = tend;
                let token = self.skip_token_after_state_pop();
                let (value, style) = match token.data {
                    TokenData::Scalar { value, style } => (value, style),
                    _ => (String::new(), ScalarStyle::Any),
                };
                let mut plain_implicit = false;
                let mut quoted_implicit = false;
                if (style == ScalarStyle::Plain && tag.is_none())
                    || matches!(&tag, Some(t) if cstr(t) == b"!")
                {
                    plain_implicit = true;
                } else if tag.is_none() {
                    quoted_implicit = true;
                }
                Ok(event(
                    EventData::Scalar {
                        anchor,
                        tag,
                        value,
                        plain_implicit,
                        quoted_implicit,
                        style,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            Tt::FlowSequenceStart => {
                end_mark = tend;
                self.state = ParserState::FlowSequenceFirstEntry;
                Ok(event(
                    EventData::SequenceStart {
                        anchor,
                        tag,
                        implicit,
                        style: SequenceStyle::Flow,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            Tt::FlowMappingStart => {
                end_mark = tend;
                self.state = ParserState::FlowMappingFirstKey;
                Ok(event(
                    EventData::MappingStart {
                        anchor,
                        tag,
                        implicit,
                        style: MappingStyle::Flow,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            Tt::BlockSequenceStart if block => {
                end_mark = tend;
                self.state = ParserState::BlockSequenceFirstEntry;
                Ok(event(
                    EventData::SequenceStart {
                        anchor,
                        tag,
                        implicit,
                        style: SequenceStyle::Block,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            Tt::BlockMappingStart if block => {
                end_mark = tend;
                self.state = ParserState::BlockMappingFirstKey;
                Ok(event(
                    EventData::MappingStart {
                        anchor,
                        tag,
                        implicit,
                        style: MappingStyle::Block,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            _ if anchor.is_some() || tag.is_some() => {
                // Parse an empty scalar.
                self.state = self.pop_state();
                Ok(event(
                    EventData::Scalar {
                        anchor,
                        tag,
                        value: String::new(),
                        plain_implicit: implicit,
                        quoted_implicit: false,
                        style: ScalarStyle::Plain,
                    },
                    start_mark,
                    end_mark,
                ))
            }
            _ => Err(self.set_parser_error_context(
                if block {
                    "while parsing a block node"
                } else {
                    "while parsing a flow node"
                },
                start_mark,
                "did not find expected node content",
                tstart,
            )),
        }
    }

    /// The scalar branch of `parse_node` does `parser->state = POP(states)` and then skips the token.
    fn skip_token_after_state_pop(&mut self) -> Token {
        self.state = self.pop_state();
        self.skip_token()
    }

    /// C: `yaml_parser_parse_block_sequence_entry` (src/parser.c:716).
    fn parse_block_sequence_entry(&mut self, first: bool) -> Result<Event, Fail> {
        if first {
            let (_, start, _) = self.peek_token()?;
            self.marks.push(start);
            self.skip_token();
        }

        let (tt, start, end) = self.peek_token()?;
        if tt == Tt::BlockEntry {
            let mark = end;
            self.skip_token();
            let (tt, _, _) = self.peek_token()?;
            if tt != Tt::BlockEntry && tt != Tt::BlockEnd {
                self.states.push(ParserState::BlockSequenceEntry);
                self.parse_node(true, false)
            } else {
                self.state = ParserState::BlockSequenceEntry;
                Ok(self.process_empty_scalar(mark))
            }
        } else if tt == Tt::BlockEnd {
            self.state = self.pop_state();
            self.pop_mark();
            self.skip_token();
            Ok(event(EventData::SequenceEnd, start, end))
        } else {
            let context_mark = self.pop_mark();
            Err(self.set_parser_error_context(
                "while parsing a block collection",
                context_mark,
                "did not find expected '-' indicator",
                start,
            ))
        }
    }

    /// C: `yaml_parser_parse_indentless_sequence_entry` (src/parser.c:784).
    fn parse_indentless_sequence_entry(&mut self) -> Result<Event, Fail> {
        let (tt, start, end) = self.peek_token()?;
        if tt == Tt::BlockEntry {
            let mark = end;
            self.skip_token();
            let (tt, _, _) = self.peek_token()?;
            if tt != Tt::BlockEntry && tt != Tt::Key && tt != Tt::Value && tt != Tt::BlockEnd {
                self.states.push(ParserState::IndentlessSequenceEntry);
                self.parse_node(true, false)
            } else {
                self.state = ParserState::IndentlessSequenceEntry;
                Ok(self.process_empty_scalar(mark))
            }
        } else {
            self.state = self.pop_state();
            Ok(event(EventData::SequenceEnd, start, start))
        }
    }

    /// C: `yaml_parser_parse_block_mapping_key` (src/parser.c:830).
    fn parse_block_mapping_key(&mut self, first: bool) -> Result<Event, Fail> {
        if first {
            let (_, start, _) = self.peek_token()?;
            self.marks.push(start);
            self.skip_token();
        }

        let (tt, start, end) = self.peek_token()?;
        if tt == Tt::Key {
            let mark = end;
            self.skip_token();
            let (tt, _, _) = self.peek_token()?;
            if tt != Tt::Key && tt != Tt::Value && tt != Tt::BlockEnd {
                self.states.push(ParserState::BlockMappingValue);
                self.parse_node(true, true)
            } else {
                self.state = ParserState::BlockMappingValue;
                Ok(self.process_empty_scalar(mark))
            }
        } else if tt == Tt::BlockEnd {
            self.state = self.pop_state();
            self.pop_mark();
            self.skip_token();
            Ok(event(EventData::MappingEnd, start, end))
        } else {
            let context_mark = self.pop_mark();
            Err(self.set_parser_error_context(
                "while parsing a block mapping",
                context_mark,
                "did not find expected key",
                start,
            ))
        }
    }

    /// C: `yaml_parser_parse_block_mapping_value` (src/parser.c:895).
    fn parse_block_mapping_value(&mut self) -> Result<Event, Fail> {
        let (tt, start, end) = self.peek_token()?;
        if tt == Tt::Value {
            let mark = end;
            self.skip_token();
            let (tt, _, _) = self.peek_token()?;
            if tt != Tt::Key && tt != Tt::Value && tt != Tt::BlockEnd {
                self.states.push(ParserState::BlockMappingKey);
                self.parse_node(true, true)
            } else {
                self.state = ParserState::BlockMappingKey;
                Ok(self.process_empty_scalar(mark))
            }
        } else {
            self.state = ParserState::BlockMappingKey;
            Ok(self.process_empty_scalar(start))
        }
    }

    /// C: `yaml_parser_parse_flow_sequence_entry` (src/parser.c:944).
    fn parse_flow_sequence_entry(&mut self, first: bool) -> Result<Event, Fail> {
        if first {
            let (_, start, _) = self.peek_token()?;
            self.marks.push(start);
            self.skip_token();
        }

        let (mut tt, mut start, mut end) = self.peek_token()?;
        if tt != Tt::FlowSequenceEnd {
            if !first {
                if tt == Tt::FlowEntry {
                    self.skip_token();
                    (tt, start, end) = self.peek_token()?;
                } else {
                    let context_mark = self.pop_mark();
                    return Err(self.set_parser_error_context(
                        "while parsing a flow sequence",
                        context_mark,
                        "did not find expected ',' or ']'",
                        start,
                    ));
                }
            }

            if tt == Tt::Key {
                self.state = ParserState::FlowSequenceEntryMappingKey;
                self.skip_token();
                return Ok(event(
                    EventData::MappingStart {
                        anchor: None,
                        tag: None,
                        implicit: true,
                        style: MappingStyle::Flow,
                    },
                    start,
                    end,
                ));
            } else if tt != Tt::FlowSequenceEnd {
                self.states.push(ParserState::FlowSequenceEntry);
                return self.parse_node(false, false);
            }
        }

        self.state = self.pop_state();
        self.pop_mark();
        self.skip_token();
        Ok(event(EventData::SequenceEnd, start, end))
    }

    /// C: `yaml_parser_parse_flow_sequence_entry_mapping_key` (src/parser.c:1012).
    fn parse_flow_sequence_entry_mapping_key(&mut self) -> Result<Event, Fail> {
        let (tt, _, end) = self.peek_token()?;
        if tt != Tt::Value && tt != Tt::FlowEntry && tt != Tt::FlowSequenceEnd {
            self.states.push(ParserState::FlowSequenceEntryMappingValue);
            self.parse_node(false, false)
        } else {
            let mark = end;
            self.skip_token();
            self.state = ParserState::FlowSequenceEntryMappingValue;
            Ok(self.process_empty_scalar(mark))
        }
    }

    /// C: `yaml_parser_parse_flow_sequence_entry_mapping_value` (src/parser.c:1038).
    fn parse_flow_sequence_entry_mapping_value(&mut self) -> Result<Event, Fail> {
        let (mut tt, mut start, _) = self.peek_token()?;
        if tt == Tt::Value {
            self.skip_token();
            (tt, start, _) = self.peek_token()?;
            if tt != Tt::FlowEntry && tt != Tt::FlowSequenceEnd {
                self.states.push(ParserState::FlowSequenceEntryMappingEnd);
                return self.parse_node(false, false);
            }
        }
        self.state = ParserState::FlowSequenceEntryMappingEnd;
        Ok(self.process_empty_scalar(start))
    }

    /// C: `yaml_parser_parse_flow_sequence_entry_mapping_end` (src/parser.c:1068).
    fn parse_flow_sequence_entry_mapping_end(&mut self) -> Result<Event, Fail> {
        let (_, start, _) = self.peek_token()?;
        self.state = ParserState::FlowSequenceEntry;
        Ok(event(EventData::MappingEnd, start, start))
    }

    /// C: `yaml_parser_parse_flow_mapping_key` (src/parser.c:1090).
    fn parse_flow_mapping_key(&mut self, first: bool) -> Result<Event, Fail> {
        if first {
            let (_, start, _) = self.peek_token()?;
            self.marks.push(start);
            self.skip_token();
        }

        let (mut tt, mut start, mut end) = self.peek_token()?;
        if tt != Tt::FlowMappingEnd {
            if !first {
                if tt == Tt::FlowEntry {
                    self.skip_token();
                    (tt, start, end) = self.peek_token()?;
                } else {
                    let context_mark = self.pop_mark();
                    return Err(self.set_parser_error_context(
                        "while parsing a flow mapping",
                        context_mark,
                        "did not find expected ',' or '}'",
                        start,
                    ));
                }
            }

            if tt == Tt::Key {
                self.skip_token();
                let (tt, start, _) = self.peek_token()?;
                if tt != Tt::Value && tt != Tt::FlowEntry && tt != Tt::FlowMappingEnd {
                    self.states.push(ParserState::FlowMappingValue);
                    return self.parse_node(false, false);
                } else {
                    self.state = ParserState::FlowMappingValue;
                    return Ok(self.process_empty_scalar(start));
                }
            } else if tt != Tt::FlowMappingEnd {
                self.states.push(ParserState::FlowMappingEmptyValue);
                return self.parse_node(false, false);
            }
        }

        self.state = self.pop_state();
        self.pop_mark();
        self.skip_token();
        Ok(event(EventData::MappingEnd, start, end))
    }

    /// C: `yaml_parser_parse_flow_mapping_value` (src/parser.c:1171).
    fn parse_flow_mapping_value(&mut self, empty: bool) -> Result<Event, Fail> {
        let (mut tt, mut start, _) = self.peek_token()?;
        if empty {
            self.state = ParserState::FlowMappingKey;
            return Ok(self.process_empty_scalar(start));
        }
        if tt == Tt::Value {
            self.skip_token();
            (tt, start, _) = self.peek_token()?;
            if tt != Tt::FlowEntry && tt != Tt::FlowMappingEnd {
                self.states.push(ParserState::FlowMappingKey);
                return self.parse_node(false, false);
            }
        }
        self.state = ParserState::FlowMappingKey;
        Ok(self.process_empty_scalar(start))
    }

    /// C: `yaml_parser_process_empty_scalar` (src/parser.c:1213).
    fn process_empty_scalar(&mut self, mark: Mark) -> Event {
        event(
            EventData::Scalar {
                anchor: None,
                tag: None,
                value: String::new(),
                plain_implicit: true,
                quoted_implicit: false,
                style: ScalarStyle::Plain,
            },
            mark,
            mark,
        )
    }

    /// C: `yaml_parser_process_directives` (src/parser.c:1236). Returns the version directive and the
    /// non-default tag directives of the document.
    fn process_directives(
        &mut self,
    ) -> Result<(Option<VersionDirective>, Vec<TagDirective>), Fail> {
        let mut version_directive: Option<VersionDirective> = None;
        let mut tag_directives: Vec<TagDirective> = Vec::new();

        let (mut tt, mut start, _) = self.peek_token()?;
        while tt == Tt::VersionDirective || tt == Tt::TagDirective {
            let token = self.tokens.front().cloned().unwrap_or_default();
            if tt == Tt::VersionDirective {
                let (major, minor) = match token.data {
                    TokenData::VersionDirective { major, minor } => (major, minor),
                    _ => (0, 0),
                };
                if version_directive.is_some() {
                    return Err(self.set_parser_error("found duplicate %YAML directive", start));
                }
                if major != 1 || (minor != 1 && minor != 2) {
                    return Err(self.set_parser_error("found incompatible YAML document", start));
                }
                version_directive = Some(VersionDirective { major, minor });
            } else {
                let (handle, prefix) = match token.data {
                    TokenData::TagDirective { handle, prefix } => (handle, prefix),
                    _ => (String::new(), Vec::new()),
                };
                let value = TagDirective { handle, prefix };
                self.append_tag_directive(&value, false, start)?;
                tag_directives.push(value);
            }
            self.skip_token();
            (tt, start, _) = self.peek_token()?;
        }

        let defaults = [
            TagDirective {
                handle: "!".to_string(),
                prefix: b"!".to_vec(),
            },
            TagDirective {
                handle: "!!".to_string(),
                prefix: b"tag:yaml.org,2002:".to_vec(),
            },
        ];
        for d in &defaults {
            self.append_tag_directive(d, true, start)?;
        }

        Ok((version_directive, tag_directives))
    }

    /// C: `yaml_parser_append_tag_directive` (src/parser.c:1352).
    fn append_tag_directive(
        &mut self,
        value: &TagDirective,
        allow_duplicates: bool,
        mark: Mark,
    ) -> Result<(), Fail> {
        for td in &self.tag_directives {
            if cstr(value.handle.as_bytes()) == cstr(td.handle.as_bytes()) {
                if allow_duplicates {
                    return Ok(());
                }
                return Err(self.set_parser_error("found duplicate %TAG directive", mark));
            }
        }
        self.tag_directives.push(value.clone());
        Ok(())
    }
}

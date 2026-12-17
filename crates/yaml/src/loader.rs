//! Document loader. C: src/loader.c.

use crate::api::Parser;
use crate::types::*;

/// C: `INT_MAX - 1`, the `STACK_LIMIT` of the document stacks.
const STACK_LIMIT: usize = (i32::MAX - 1) as usize;

/// The bytes of `s` up to the first NUL: what a C string consumer (`strcmp`) sees.
fn cstr(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(n) => &s[..n],
        None => s,
    }
}

impl Parser {
    /// Loads the next document of the stream as a tree of nodes. Call it until it returns `Ok(None)`.
    ///
    /// Aliases are resolved: an alias becomes a second reference to the anchored node's index, so a document can
    /// share nodes and even contain cycles (`&a [*a]`). An alias without an anchor and an anchor defined twice
    /// are composer errors. Untagged nodes get [`DEFAULT_SCALAR_TAG`], [`DEFAULT_SEQUENCE_TAG`] or
    /// [`DEFAULT_MAPPING_TAG`]; scalar values stay text.
    ///
    /// C: `yaml_parser_load` (src/loader.c:60). `Ok(None)` is the C "empty document" returned once the stream
    /// has ended. Do not mix with [`Parser::scan`] or [`Parser::parse`] on the same parser.
    ///
    /// ```
    /// use yaml::{NodeData, Parser};
    ///
    /// let mut parser = Parser::new();
    /// parser.set_input_string(b"first: &a [x]\nsecond: *a\n");
    /// let document = parser.load()?.unwrap();
    /// let NodeData::Mapping { pairs, .. } = &document.get_root_node().unwrap().data else { panic!() };
    /// assert_eq!(pairs[0].value, pairs[1].value); // one shared sequence node
    /// assert!(parser.load()?.is_none());
    /// # Ok::<(), yaml::Error>(())
    /// ```
    pub fn load(&mut self) -> Result<Option<Document>, Error> {
        let result = self.load_inner();
        // C: `yaml_parser_delete_aliases` on both the success and the error path.
        self.aliases.clear();
        match result {
            Ok(doc) => Ok(doc),
            Err(Fail) => Err(self.fail_error()),
        }
    }

    fn load_inner(&mut self) -> Result<Option<Document>, Fail> {
        // Parse the stream start if it was not produced yet.
        if !self.stream_start_produced {
            self.parse_for_load()?;
        }

        // Nothing is left after the stream end.
        if self.stream_end_produced {
            return Ok(None);
        }

        // Parse the next event.
        let event = self.parse_for_load()?;
        if matches!(event.data, EventData::StreamEnd) {
            return Ok(None);
        }

        // Load the document.
        let mut document = Document::default();
        self.aliases.clear();
        self.load_document(&mut document, event)?;
        Ok(Some(document))
    }

    /// `yaml_parser_parse` for the loader: `Err` carries the parser's error state.
    fn parse_for_load(&mut self) -> Result<Event, Fail> {
        self.parse().map_err(|_| Fail)
    }

    /// C: `yaml_parser_set_composer_error` (src/loader.c:117).
    fn set_composer_error(&mut self, problem: &'static str, problem_mark: Mark) -> Fail {
        self.err.kind = ErrorType::Composer;
        self.err.problem = Some(problem);
        self.err.problem_mark = problem_mark;
        Fail
    }

    /// C: `yaml_parser_set_composer_error_context` (src/loader.c:130).
    fn set_composer_error_context(
        &mut self,
        context: &'static str,
        context_mark: Mark,
        problem: &'static str,
        problem_mark: Mark,
    ) -> Fail {
        self.err.kind = ErrorType::Composer;
        self.err.context = Some(context);
        self.err.context_mark = context_mark;
        self.err.problem = Some(problem);
        self.err.problem_mark = problem_mark;
        Fail
    }

    /// C: `yaml_parser_load_document` (src/loader.c:168).
    fn load_document(&mut self, document: &mut Document, event: Event) -> Result<(), Fail> {
        // C: `assert(event->type == YAML_DOCUMENT_START_EVENT)`. With the assert compiled out the C reads a
        // zeroed event, the next `yaml_parser_parse` yields no event and `load_nodes` fails (`assert(0); return 0`)
        // leaving the previous error state: the same `Err` here.
        let EventData::DocumentStart {
            version_directive,
            tag_directives,
            implicit,
        } = event.data
        else {
            return Err(Fail);
        };
        document.version_directive = version_directive;
        document.tag_directives = tag_directives;
        document.start_implicit = implicit;
        document.start_mark = event.start_mark;

        // The stack of open collections (node indices).
        let mut ctx: Vec<NodeItem> = Vec::new();
        self.load_nodes(document, &mut ctx)
    }

    /// C: `yaml_parser_load_nodes` (src/loader.c:195).
    fn load_nodes(&mut self, document: &mut Document, ctx: &mut Vec<NodeItem>) -> Result<(), Fail> {
        loop {
            let event = self.parse_for_load()?;
            let Event {
                data,
                start_mark,
                end_mark,
            } = event;
            match data {
                EventData::Alias { anchor } => {
                    self.load_alias(document, ctx, anchor, start_mark)?
                }
                EventData::Scalar {
                    anchor,
                    tag,
                    value,
                    style,
                    ..
                } => self.load_scalar(
                    document, ctx, anchor, tag, value, style, start_mark, end_mark,
                )?,
                EventData::SequenceStart {
                    anchor, tag, style, ..
                } => self.load_sequence(document, ctx, anchor, tag, style, start_mark, end_mark)?,
                EventData::SequenceEnd => Self::load_collection_end(document, ctx, end_mark)?,
                EventData::MappingStart {
                    anchor, tag, style, ..
                } => self.load_mapping(document, ctx, anchor, tag, style, start_mark, end_mark)?,
                EventData::MappingEnd => Self::load_collection_end(document, ctx, end_mark)?,
                EventData::DocumentEnd { implicit } => {
                    document.end_implicit = implicit;
                    document.end_mark = end_mark;
                    return Ok(());
                }
                // C: `default: assert(0); return 0;`
                _ => return Err(Fail),
            }
        }
    }

    /// C: `yaml_parser_register_anchor` (src/loader.c:250).
    fn register_anchor(
        &mut self,
        document: &Document,
        index: NodeItem,
        anchor: Option<String>,
    ) -> Result<(), Fail> {
        let Some(anchor) = anchor else {
            return Ok(());
        };
        let mark = document.nodes[index as usize - 1].start_mark;
        for alias_data in &self.aliases {
            if cstr(alias_data.anchor.as_bytes()) == cstr(anchor.as_bytes()) {
                let first_mark = alias_data.mark;
                return Err(self.set_composer_error_context(
                    "found duplicate anchor; first occurrence",
                    first_mark,
                    "second occurrence",
                    mark,
                ));
            }
        }
        self.aliases.push(AliasData {
            anchor,
            index,
            mark,
        });
        Ok(())
    }

    /// C: `yaml_parser_load_node_add` (src/loader.c:283).
    fn load_node_add(
        &mut self,
        document: &mut Document,
        ctx: &[NodeItem],
        index: NodeItem,
    ) -> Result<(), Fail> {
        let Some(&parent_index) = ctx.last() else {
            return Ok(());
        };
        let parent = &mut document.nodes[parent_index as usize - 1];
        match &mut parent.data {
            NodeData::Sequence { items, .. } => {
                if items.len() >= STACK_LIMIT {
                    self.err.kind = ErrorType::Memory;
                    return Err(Fail);
                }
                items.push(index);
            }
            NodeData::Mapping { pairs, .. } => {
                if let Some(p) = pairs.last_mut() {
                    if p.key != 0 && p.value == 0 {
                        p.value = index;
                        return Ok(());
                    }
                }
                if pairs.len() >= STACK_LIMIT {
                    self.err.kind = ErrorType::Memory;
                    return Err(Fail);
                }
                pairs.push(NodePair {
                    key: index,
                    value: 0,
                });
            }
            // C: `assert(0); return 0;`
            NodeData::Scalar { .. } => return Err(Fail),
        }
        Ok(())
    }

    /// C: `yaml_parser_load_alias` (src/loader.c:331).
    fn load_alias(
        &mut self,
        document: &mut Document,
        ctx: &[NodeItem],
        anchor: String,
        start_mark: Mark,
    ) -> Result<(), Fail> {
        let found = self
            .aliases
            .iter()
            .find(|a| cstr(a.anchor.as_bytes()) == cstr(anchor.as_bytes()))
            .map(|a| a.index);
        match found {
            Some(index) => self.load_node_add(document, ctx, index),
            None => Err(self.set_composer_error("found undefined alias", start_mark)),
        }
    }

    /// The `tag = !tag || strcmp(tag, "!") == 0 ? default : tag` step of the three `load_*` functions.
    fn node_tag(tag: Option<Vec<u8>>, default: &str) -> Vec<u8> {
        match tag {
            Some(t) if cstr(&t) != b"!" => t,
            _ => default.as_bytes().to_vec(),
        }
    }

    /// C: `yaml_parser_load_scalar` (src/loader.c:358).
    #[allow(clippy::too_many_arguments)]
    fn load_scalar(
        &mut self,
        document: &mut Document,
        ctx: &[NodeItem],
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        value: String,
        style: ScalarStyle,
        start_mark: Mark,
        end_mark: Mark,
    ) -> Result<(), Fail> {
        if document.nodes.len() >= STACK_LIMIT {
            self.err.kind = ErrorType::Memory;
            return Err(Fail);
        }
        let tag = Self::node_tag(tag, DEFAULT_SCALAR_TAG);
        document.nodes.push(Node {
            tag,
            data: NodeData::Scalar { value, style },
            start_mark,
            end_mark,
        });
        let index = document.nodes.len() as NodeItem;
        self.register_anchor(document, index, anchor)?;
        self.load_node_add(document, ctx, index)
    }

    /// C: `yaml_parser_load_sequence` (src/loader.c:395).
    #[allow(clippy::too_many_arguments)]
    fn load_sequence(
        &mut self,
        document: &mut Document,
        ctx: &mut Vec<NodeItem>,
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        style: SequenceStyle,
        start_mark: Mark,
        end_mark: Mark,
    ) -> Result<(), Fail> {
        if document.nodes.len() >= STACK_LIMIT {
            self.err.kind = ErrorType::Memory;
            return Err(Fail);
        }
        let tag = Self::node_tag(tag, DEFAULT_SEQUENCE_TAG);
        document.nodes.push(Node {
            tag,
            data: NodeData::Sequence {
                items: Vec::new(),
                style,
            },
            start_mark,
            end_mark,
        });
        let index = document.nodes.len() as NodeItem;
        self.register_anchor(document, index, anchor)?;
        self.load_node_add(document, ctx, index)?;
        if ctx.len() >= STACK_LIMIT {
            self.err.kind = ErrorType::Memory;
            return Err(Fail);
        }
        ctx.push(index);
        Ok(())
    }

    /// C: `yaml_parser_load_mapping` (src/loader.c:458).
    #[allow(clippy::too_many_arguments)]
    fn load_mapping(
        &mut self,
        document: &mut Document,
        ctx: &mut Vec<NodeItem>,
        anchor: Option<String>,
        tag: Option<Vec<u8>>,
        style: MappingStyle,
        start_mark: Mark,
        end_mark: Mark,
    ) -> Result<(), Fail> {
        if document.nodes.len() >= STACK_LIMIT {
            self.err.kind = ErrorType::Memory;
            return Err(Fail);
        }
        let tag = Self::node_tag(tag, DEFAULT_MAPPING_TAG);
        document.nodes.push(Node {
            tag,
            data: NodeData::Mapping {
                pairs: Vec::new(),
                style,
            },
            start_mark,
            end_mark,
        });
        let index = document.nodes.len() as NodeItem;
        self.register_anchor(document, index, anchor)?;
        self.load_node_add(document, ctx, index)?;
        if ctx.len() >= STACK_LIMIT {
            self.err.kind = ErrorType::Memory;
            return Err(Fail);
        }
        ctx.push(index);
        Ok(())
    }

    /// C: `yaml_parser_load_sequence_end` / `yaml_parser_load_mapping_end` (src/loader.c:432, 495).
    fn load_collection_end(
        document: &mut Document,
        ctx: &mut Vec<NodeItem>,
        end_mark: Mark,
    ) -> Result<(), Fail> {
        // C: `assert(((*ctx).top - (*ctx).start) > 0)`.
        let index = ctx.pop().ok_or(Fail)?;
        document.nodes[index as usize - 1].end_mark = end_mark;
        Ok(())
    }
}

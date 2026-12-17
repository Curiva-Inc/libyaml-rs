//! Document dumper. C: src/dumper.c.
//!
//! DEVIATION: the C `yaml_emitter_anchor_node` and `yaml_emitter_dump_node` recurse once per nesting level and
//! overflow the C stack on deep documents. Here both walk the document with an explicit stack, in the same order,
//! so the emitted events are identical and depth is limited only by memory.

use crate::emitter::{cstr, Emitter};
use crate::types::*;

/// C: `yaml_anchors_t`.
#[derive(Clone, Copy, Default)]
struct Anchor {
    references: i32,
    anchor: i32,
    serialized: bool,
}

/// The children of a node in the order the C visits them: sequence items, or key, value, key, value, ...
fn child_at(node: &Node, pos: usize) -> Option<NodeItem> {
    match &node.data {
        NodeData::Scalar { .. } => None,
        NodeData::Sequence { items, .. } => items.get(pos).copied(),
        NodeData::Mapping { pairs, .. } => pairs.get(pos / 2).map(|p| {
            if pos.is_multiple_of(2) {
                p.key
            } else {
                p.value
            }
        }),
    }
}

impl Emitter {
    /// Starts the stream for [`Emitter::dump`]. Optional: `dump` calls it when needed. C: `yaml_emitter_open`.
    pub fn open(&mut self) -> Result<(), Error> {
        self.open_inner().map_err(|_| self.err.clone())
    }

    // C: src/dumper.c:58
    fn open_inner(&mut self) -> Result<(), Fail> {
        // The C asserts `!opened`; without the assert a second open just emits another STREAM-START (an error).
        self.emit_event(Event::stream_start(Encoding::Any))?;

        self.opened = true;

        Ok(())
    }

    /// Ends the stream after the last [`Emitter::dump`] and flushes the output. C: `yaml_emitter_close`.
    pub fn close(&mut self) -> Result<(), Error> {
        self.close_inner().map_err(|_| self.err.clone())
    }

    // C: src/dumper.c:80
    fn close_inner(&mut self) -> Result<(), Fail> {
        // The C asserts `opened`; without it STREAM-END is emitted and the state machine reports the error.
        if self.closed {
            return Ok(());
        }

        self.emit_event(Event::stream_end())?;

        self.closed = true;

        Ok(())
    }

    /// Writes one document. Call it once per document, then [`Emitter::close`]. A node that is referenced more
    /// than once is written with a generated anchor (`&id001`) the first time and as an alias afterwards. Nodes
    /// keep the styles stored in them, where the content allows.
    ///
    /// C: `yaml_emitter_dump`. Consumes the document, on failure too (as C deletes it). A document without nodes
    /// closes the stream, as in C.
    ///
    /// ```
    /// use yaml::{Emitter, Parser};
    ///
    /// let mut parser = Parser::new();
    /// parser.set_input_string(b"a: &x [1, 2]\nb: *x\n");
    /// let mut emitter = Emitter::new();
    /// emitter.set_output_string(usize::MAX);
    /// while let Some(document) = parser.load()? {
    ///     emitter.dump(document)?;
    /// }
    /// emitter.close()?;
    /// assert_eq!(emitter.output_string(), b"a: &id001 [1, 2]\nb: *id001\n");
    /// # Ok::<(), yaml::Error>(())
    /// ```
    pub fn dump(&mut self, document: Document) -> Result<(), Error> {
        self.dump_inner(&document).map_err(|_| self.err.clone())
    }

    // C: src/dumper.c:100
    fn dump_inner(&mut self, document: &Document) -> Result<(), Fail> {
        if !self.opened {
            self.open_inner()?;
        }

        if document.nodes.is_empty() {
            self.close_inner()?;
            return Ok(());
        }

        let mut anchors = vec![Anchor::default(); document.nodes.len()];

        self.emit_event(Event {
            data: EventData::DocumentStart {
                version_directive: document.version_directive,
                tag_directives: document.tag_directives.clone(),
                implicit: document.start_implicit,
            },
            start_mark: Mark::default(),
            end_mark: Mark::default(),
        })?;

        self.anchor_node(document, &mut anchors)?;
        self.dump_node(document, &mut anchors)?;

        self.emit_event(Event::document_end(document.end_implicit))?;

        Ok(())
    }

    /// Check a node index of a user-built document. The C trusts it (out of range is undefined behaviour).
    fn check_index(&mut self, document: &Document, index: NodeItem) -> Result<usize, Fail> {
        if index > 0 && (index as usize) <= document.nodes.len() {
            Ok(index as usize - 1)
        } else {
            self.err.kind = ErrorType::Emitter;
            self.err.problem = Some("document node index out of range");
            Err(Fail)
        }
    }

    // C: src/dumper.c:197 (`yaml_emitter_anchor_node` starting at node 1, iterative)
    fn anchor_node(&mut self, document: &Document, anchors: &mut [Anchor]) -> Result<(), Fail> {
        let mut last_anchor_id: i32 = 0;
        // (node index, position of the next child to visit)
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut pending: Option<NodeItem> = Some(1);

        loop {
            if let Some(index) = pending.take() {
                let i = self.check_index(document, index)?;
                anchors[i].references = anchors[i].references.wrapping_add(1);

                if anchors[i].references == 1 {
                    if !matches!(document.nodes[i].data, NodeData::Scalar { .. }) {
                        stack.push((i, 0));
                    }
                } else if anchors[i].references == 2 {
                    last_anchor_id += 1;
                    anchors[i].anchor = last_anchor_id;
                }
            }

            let Some(top) = stack.last_mut() else {
                break;
            };
            match child_at(&document.nodes[top.0], top.1) {
                Some(child) => {
                    top.1 += 1;
                    pending = Some(child);
                }
                None => {
                    stack.pop();
                }
            }
        }

        Ok(())
    }

    // C: src/dumper.c:252 (`yaml_emitter_dump_node` starting at node 1, iterative)
    fn dump_node(&mut self, document: &Document, anchors: &mut [Anchor]) -> Result<(), Fail> {
        // (node index, position of the next child to dump); the node is a sequence or a mapping
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut pending: Option<NodeItem> = Some(1);

        loop {
            if let Some(index) = pending.take() {
                let i = self.check_index(document, index)?;
                let node = &document.nodes[i];
                let anchor_id = anchors[i].anchor;
                // C: yaml_emitter_generate_anchor, "id%03d"
                let anchor = if anchor_id != 0 {
                    Some(format!("id{:03}", anchor_id))
                } else {
                    None
                };

                if anchors[i].serialized {
                    // C: yaml_emitter_dump_alias (the anchor is always set here: a node is referenced twice)
                    self.emit_event(Event {
                        data: EventData::Alias {
                            anchor: anchor.unwrap_or_default(),
                        },
                        start_mark: Mark::default(),
                        end_mark: Mark::default(),
                    })?;
                } else {
                    anchors[i].serialized = true;

                    let tag_is = |default: &str| cstr(&node.tag) == default.as_bytes();
                    match &node.data {
                        NodeData::Scalar { value, style } => {
                            // C: yaml_emitter_dump_scalar
                            let implicit = tag_is(DEFAULT_SCALAR_TAG);
                            self.emit_event(Event {
                                data: EventData::Scalar {
                                    anchor,
                                    tag: Some(node.tag.clone()),
                                    value: value.clone(),
                                    plain_implicit: implicit,
                                    quoted_implicit: implicit,
                                    style: *style,
                                },
                                start_mark: Mark::default(),
                                end_mark: Mark::default(),
                            })?;
                        }
                        NodeData::Sequence { style, .. } => {
                            // C: yaml_emitter_dump_sequence
                            let implicit = tag_is(DEFAULT_SEQUENCE_TAG);
                            self.emit_event(Event {
                                data: EventData::SequenceStart {
                                    anchor,
                                    tag: Some(node.tag.clone()),
                                    implicit,
                                    style: *style,
                                },
                                start_mark: Mark::default(),
                                end_mark: Mark::default(),
                            })?;
                            stack.push((i, 0));
                        }
                        NodeData::Mapping { style, .. } => {
                            // C: yaml_emitter_dump_mapping
                            let implicit = tag_is(DEFAULT_MAPPING_TAG);
                            self.emit_event(Event {
                                data: EventData::MappingStart {
                                    anchor,
                                    tag: Some(node.tag.clone()),
                                    implicit,
                                    style: *style,
                                },
                                start_mark: Mark::default(),
                                end_mark: Mark::default(),
                            })?;
                            stack.push((i, 0));
                        }
                    }
                }
            }

            let Some(top) = stack.last_mut() else {
                break;
            };
            let node = &document.nodes[top.0];
            match child_at(node, top.1) {
                Some(child) => {
                    top.1 += 1;
                    pending = Some(child);
                }
                None => {
                    let data = match node.data {
                        NodeData::Sequence { .. } => EventData::SequenceEnd,
                        _ => EventData::MappingEnd,
                    };
                    stack.pop();
                    self.emit_event(Event {
                        data,
                        start_mark: Mark::default(),
                        end_mark: Mark::default(),
                    })?;
                }
            }
        }

        Ok(())
    }
}

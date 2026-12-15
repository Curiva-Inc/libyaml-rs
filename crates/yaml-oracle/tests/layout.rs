use std::mem::{offset_of, size_of};
use yaml_oracle::ffi::*;

macro_rules! check {
    ($probe:ident, $rust:expr) => {
        assert_eq!(unsafe { $probe() }, $rust, stringify!($probe));
    };
}

#[test]
fn mirrors_match_c_layout() {
    check!(oracle_probe_sizeof_token, size_of::<yaml_token_t>());
    check!(oracle_probe_sizeof_event, size_of::<yaml_event_t>());
    check!(oracle_probe_sizeof_node, size_of::<yaml_node_t>());
    check!(oracle_probe_sizeof_document, size_of::<yaml_document_t>());
    check!(oracle_probe_sizeof_parser, size_of::<yaml_parser_t>());
    check!(oracle_probe_sizeof_emitter, size_of::<yaml_emitter_t>());
    check!(
        oracle_probe_token_start_mark,
        offset_of!(yaml_token_t, start_mark)
    );
    check!(
        oracle_probe_event_start_mark,
        offset_of!(yaml_event_t, start_mark)
    );
    check!(
        oracle_probe_node_start_mark,
        offset_of!(yaml_node_t, start_mark)
    );
    check!(
        oracle_probe_document_version_directive,
        offset_of!(yaml_document_t, version_directive)
    );
    check!(
        oracle_probe_document_start_implicit,
        offset_of!(yaml_document_t, start_implicit)
    );
    check!(
        oracle_probe_document_start_mark,
        offset_of!(yaml_document_t, start_mark)
    );
    check!(
        oracle_probe_parser_problem_mark,
        offset_of!(yaml_parser_t, problem_mark)
    );
    check!(
        oracle_probe_parser_context_mark,
        offset_of!(yaml_parser_t, context_mark)
    );
    check!(
        oracle_probe_parser_read_handler,
        offset_of!(yaml_parser_t, read_handler)
    );
    check!(oracle_probe_parser_input, offset_of!(yaml_parser_t, input));
    check!(oracle_probe_parser_eof, offset_of!(yaml_parser_t, eof));
    check!(
        oracle_probe_parser_buffer,
        offset_of!(yaml_parser_t, buffer)
    );
    check!(
        oracle_probe_parser_unread,
        offset_of!(yaml_parser_t, unread)
    );
    check!(
        oracle_probe_parser_raw_buffer,
        offset_of!(yaml_parser_t, raw_buffer)
    );
    check!(
        oracle_probe_parser_encoding,
        offset_of!(yaml_parser_t, encoding)
    );
    check!(oracle_probe_parser_mark, offset_of!(yaml_parser_t, mark));
    check!(
        oracle_probe_parser_tokens,
        offset_of!(yaml_parser_t, tokens)
    );
    check!(
        oracle_probe_parser_indent,
        offset_of!(yaml_parser_t, indent)
    );
    check!(
        oracle_probe_parser_states,
        offset_of!(yaml_parser_t, states)
    );
    check!(oracle_probe_parser_state, offset_of!(yaml_parser_t, state));
    check!(
        oracle_probe_parser_aliases,
        offset_of!(yaml_parser_t, aliases)
    );
    check!(
        oracle_probe_parser_document,
        offset_of!(yaml_parser_t, document)
    );
    check!(
        oracle_probe_emitter_write_handler,
        offset_of!(yaml_emitter_t, write_handler)
    );
    check!(
        oracle_probe_emitter_output,
        offset_of!(yaml_emitter_t, output)
    );
    check!(
        oracle_probe_emitter_buffer,
        offset_of!(yaml_emitter_t, buffer)
    );
    check!(
        oracle_probe_emitter_raw_buffer,
        offset_of!(yaml_emitter_t, raw_buffer)
    );
    check!(
        oracle_probe_emitter_encoding,
        offset_of!(yaml_emitter_t, encoding)
    );
    check!(
        oracle_probe_emitter_line_break,
        offset_of!(yaml_emitter_t, line_break)
    );
    check!(
        oracle_probe_emitter_states,
        offset_of!(yaml_emitter_t, states)
    );
    check!(
        oracle_probe_emitter_events,
        offset_of!(yaml_emitter_t, events)
    );
    check!(
        oracle_probe_emitter_tag_directives,
        offset_of!(yaml_emitter_t, tag_directives)
    );
    check!(
        oracle_probe_emitter_indent,
        offset_of!(yaml_emitter_t, indent)
    );
    check!(
        oracle_probe_emitter_anchor_data,
        offset_of!(yaml_emitter_t, anchor_data)
    );
    check!(
        oracle_probe_emitter_tag_data,
        offset_of!(yaml_emitter_t, tag_data)
    );
    check!(
        oracle_probe_emitter_scalar_data,
        offset_of!(yaml_emitter_t, scalar_data)
    );
    check!(
        oracle_probe_emitter_opened,
        offset_of!(yaml_emitter_t, opened)
    );
    check!(
        oracle_probe_emitter_anchors,
        offset_of!(yaml_emitter_t, anchors)
    );
    check!(
        oracle_probe_emitter_document,
        offset_of!(yaml_emitter_t, document)
    );
}

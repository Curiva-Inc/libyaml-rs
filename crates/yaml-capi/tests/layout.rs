//! Every struct/union of yaml.h: `sizeof` and `offsetof` of each member must equal the C compiler's.

mod common;

use libc::c_int;
use std::mem::{align_of, offset_of, size_of};
use yaml_rs::*;

struct Row {
    name: String,
    value: usize,
}

fn rows() -> Vec<Row> {
    let mut v = Vec::new();
    macro_rules! size {
        ($t:ty, $c:literal) => {
            v.push(Row {
                name: format!("sizeof({})", $c),
                value: size_of::<$t>(),
            });
            v.push(Row {
                name: format!("alignof({})", $c),
                value: align_of::<$t>(),
            });
        };
    }
    macro_rules! off {
        ($t:ty, $c:literal, $($f:tt)+) => {
            v.push(Row {
                name: format!("offsetof({}, {})", $c, stringify!($($f)+).replace("r#", "").replace(' ', "")),
                value: offset_of!($t, $($f)+),
            });
        };
    }
    size!(yaml_mark_t, "yaml_mark_t");
    off!(yaml_mark_t, "yaml_mark_t", index);
    off!(yaml_mark_t, "yaml_mark_t", line);
    off!(yaml_mark_t, "yaml_mark_t", column);
    size!(yaml_version_directive_t, "yaml_version_directive_t");
    off!(yaml_version_directive_t, "yaml_version_directive_t", major);
    off!(yaml_version_directive_t, "yaml_version_directive_t", minor);
    size!(yaml_tag_directive_t, "yaml_tag_directive_t");
    off!(yaml_tag_directive_t, "yaml_tag_directive_t", handle);
    off!(yaml_tag_directive_t, "yaml_tag_directive_t", prefix);

    size!(yaml_token_t, "yaml_token_t");
    off!(yaml_token_t, "yaml_token_t", r#type);
    off!(yaml_token_t, "yaml_token_t", data);
    off!(yaml_token_t, "yaml_token_t", data.stream_start.encoding);
    off!(yaml_token_t, "yaml_token_t", data.alias.value);
    off!(yaml_token_t, "yaml_token_t", data.anchor.value);
    off!(yaml_token_t, "yaml_token_t", data.tag.handle);
    off!(yaml_token_t, "yaml_token_t", data.tag.suffix);
    off!(yaml_token_t, "yaml_token_t", data.scalar.value);
    off!(yaml_token_t, "yaml_token_t", data.scalar.length);
    off!(yaml_token_t, "yaml_token_t", data.scalar.style);
    off!(yaml_token_t, "yaml_token_t", data.version_directive.major);
    off!(yaml_token_t, "yaml_token_t", data.version_directive.minor);
    off!(yaml_token_t, "yaml_token_t", data.tag_directive.handle);
    off!(yaml_token_t, "yaml_token_t", data.tag_directive.prefix);
    off!(yaml_token_t, "yaml_token_t", start_mark);
    off!(yaml_token_t, "yaml_token_t", end_mark);

    size!(yaml_event_t, "yaml_event_t");
    off!(yaml_event_t, "yaml_event_t", r#type);
    off!(yaml_event_t, "yaml_event_t", data);
    off!(yaml_event_t, "yaml_event_t", data.stream_start.encoding);
    off!(
        yaml_event_t,
        "yaml_event_t",
        data.document_start.version_directive
    );
    off!(
        yaml_event_t,
        "yaml_event_t",
        data.document_start.tag_directives.start
    );
    off!(
        yaml_event_t,
        "yaml_event_t",
        data.document_start.tag_directives.end
    );
    off!(yaml_event_t, "yaml_event_t", data.document_start.implicit);
    off!(yaml_event_t, "yaml_event_t", data.document_end.implicit);
    off!(yaml_event_t, "yaml_event_t", data.alias.anchor);
    off!(yaml_event_t, "yaml_event_t", data.scalar.anchor);
    off!(yaml_event_t, "yaml_event_t", data.scalar.tag);
    off!(yaml_event_t, "yaml_event_t", data.scalar.value);
    off!(yaml_event_t, "yaml_event_t", data.scalar.length);
    off!(yaml_event_t, "yaml_event_t", data.scalar.plain_implicit);
    off!(yaml_event_t, "yaml_event_t", data.scalar.quoted_implicit);
    off!(yaml_event_t, "yaml_event_t", data.scalar.style);
    off!(yaml_event_t, "yaml_event_t", data.sequence_start.anchor);
    off!(yaml_event_t, "yaml_event_t", data.sequence_start.tag);
    off!(yaml_event_t, "yaml_event_t", data.sequence_start.implicit);
    off!(yaml_event_t, "yaml_event_t", data.sequence_start.style);
    off!(yaml_event_t, "yaml_event_t", data.mapping_start.anchor);
    off!(yaml_event_t, "yaml_event_t", data.mapping_start.tag);
    off!(yaml_event_t, "yaml_event_t", data.mapping_start.implicit);
    off!(yaml_event_t, "yaml_event_t", data.mapping_start.style);
    off!(yaml_event_t, "yaml_event_t", start_mark);
    off!(yaml_event_t, "yaml_event_t", end_mark);

    size!(yaml_node_pair_t, "yaml_node_pair_t");
    off!(yaml_node_pair_t, "yaml_node_pair_t", key);
    off!(yaml_node_pair_t, "yaml_node_pair_t", value);
    size!(yaml_node_t, "yaml_node_t");
    off!(yaml_node_t, "yaml_node_t", r#type);
    off!(yaml_node_t, "yaml_node_t", tag);
    off!(yaml_node_t, "yaml_node_t", data);
    off!(yaml_node_t, "yaml_node_t", data.scalar.value);
    off!(yaml_node_t, "yaml_node_t", data.scalar.length);
    off!(yaml_node_t, "yaml_node_t", data.scalar.style);
    off!(yaml_node_t, "yaml_node_t", data.sequence.items.start);
    off!(yaml_node_t, "yaml_node_t", data.sequence.items.end);
    off!(yaml_node_t, "yaml_node_t", data.sequence.items.top);
    off!(yaml_node_t, "yaml_node_t", data.sequence.style);
    off!(yaml_node_t, "yaml_node_t", data.mapping.pairs.start);
    off!(yaml_node_t, "yaml_node_t", data.mapping.pairs.end);
    off!(yaml_node_t, "yaml_node_t", data.mapping.pairs.top);
    off!(yaml_node_t, "yaml_node_t", data.mapping.style);
    off!(yaml_node_t, "yaml_node_t", start_mark);
    off!(yaml_node_t, "yaml_node_t", end_mark);

    size!(yaml_document_t, "yaml_document_t");
    off!(yaml_document_t, "yaml_document_t", nodes.start);
    off!(yaml_document_t, "yaml_document_t", nodes.end);
    off!(yaml_document_t, "yaml_document_t", nodes.top);
    off!(yaml_document_t, "yaml_document_t", version_directive);
    off!(yaml_document_t, "yaml_document_t", tag_directives.start);
    off!(yaml_document_t, "yaml_document_t", tag_directives.end);
    off!(yaml_document_t, "yaml_document_t", start_implicit);
    off!(yaml_document_t, "yaml_document_t", end_implicit);
    off!(yaml_document_t, "yaml_document_t", start_mark);
    off!(yaml_document_t, "yaml_document_t", end_mark);

    size!(yaml_simple_key_t, "yaml_simple_key_t");
    off!(yaml_simple_key_t, "yaml_simple_key_t", possible);
    off!(yaml_simple_key_t, "yaml_simple_key_t", required);
    off!(yaml_simple_key_t, "yaml_simple_key_t", token_number);
    off!(yaml_simple_key_t, "yaml_simple_key_t", mark);
    size!(yaml_alias_data_t, "yaml_alias_data_t");
    off!(yaml_alias_data_t, "yaml_alias_data_t", anchor);
    off!(yaml_alias_data_t, "yaml_alias_data_t", index);
    off!(yaml_alias_data_t, "yaml_alias_data_t", mark);

    size!(yaml_parser_t, "yaml_parser_t");
    macro_rules! p {
        ($($f:tt)+) => { off!(yaml_parser_t, "yaml_parser_t", $($f)+) };
    }
    p!(error);
    p!(problem);
    p!(problem_offset);
    p!(problem_value);
    p!(problem_mark);
    p!(context);
    p!(context_mark);
    p!(read_handler);
    p!(read_handler_data);
    p!(input);
    p!(input.string.start);
    p!(input.string.end);
    p!(input.string.current);
    p!(input.file);
    p!(eof);
    p!(buffer.start);
    p!(buffer.end);
    p!(buffer.pointer);
    p!(buffer.last);
    p!(unread);
    p!(raw_buffer.start);
    p!(raw_buffer.end);
    p!(raw_buffer.pointer);
    p!(raw_buffer.last);
    p!(encoding);
    p!(offset);
    p!(mark);
    p!(stream_start_produced);
    p!(stream_end_produced);
    p!(flow_level);
    p!(tokens.start);
    p!(tokens.end);
    p!(tokens.head);
    p!(tokens.tail);
    p!(tokens_parsed);
    p!(token_available);
    p!(indents.start);
    p!(indents.end);
    p!(indents.top);
    p!(indent);
    p!(simple_key_allowed);
    p!(simple_keys.start);
    p!(simple_keys.end);
    p!(simple_keys.top);
    p!(states.start);
    p!(states.end);
    p!(states.top);
    p!(state);
    p!(marks.start);
    p!(marks.end);
    p!(marks.top);
    p!(tag_directives.start);
    p!(tag_directives.end);
    p!(tag_directives.top);
    p!(aliases.start);
    p!(aliases.end);
    p!(aliases.top);
    p!(document);

    size!(yaml_anchors_t, "yaml_anchors_t");
    off!(yaml_anchors_t, "yaml_anchors_t", references);
    off!(yaml_anchors_t, "yaml_anchors_t", anchor);
    off!(yaml_anchors_t, "yaml_anchors_t", serialized);

    size!(yaml_emitter_t, "yaml_emitter_t");
    macro_rules! e {
        ($($f:tt)+) => { off!(yaml_emitter_t, "yaml_emitter_t", $($f)+) };
    }
    e!(error);
    e!(problem);
    e!(write_handler);
    e!(write_handler_data);
    e!(output);
    e!(output.string.buffer);
    e!(output.string.size);
    e!(output.string.size_written);
    e!(output.file);
    e!(buffer.start);
    e!(buffer.end);
    e!(buffer.pointer);
    e!(buffer.last);
    e!(raw_buffer.start);
    e!(raw_buffer.end);
    e!(raw_buffer.pointer);
    e!(raw_buffer.last);
    e!(encoding);
    e!(canonical);
    e!(best_indent);
    e!(best_width);
    e!(unicode);
    e!(line_break);
    e!(states.start);
    e!(states.end);
    e!(states.top);
    e!(state);
    e!(events.start);
    e!(events.end);
    e!(events.head);
    e!(events.tail);
    e!(indents.start);
    e!(indents.end);
    e!(indents.top);
    e!(tag_directives.start);
    e!(tag_directives.end);
    e!(tag_directives.top);
    e!(indent);
    e!(flow_level);
    e!(root_context);
    e!(sequence_context);
    e!(mapping_context);
    e!(simple_key_context);
    e!(line);
    e!(column);
    e!(whitespace);
    e!(indention);
    e!(open_ended);
    e!(anchor_data.anchor);
    e!(anchor_data.anchor_length);
    e!(anchor_data.alias);
    e!(tag_data.handle);
    e!(tag_data.handle_length);
    e!(tag_data.suffix);
    e!(tag_data.suffix_length);
    e!(scalar_data.value);
    e!(scalar_data.length);
    e!(scalar_data.multiline);
    e!(scalar_data.flow_plain_allowed);
    e!(scalar_data.block_plain_allowed);
    e!(scalar_data.single_quoted_allowed);
    e!(scalar_data.block_allowed);
    e!(scalar_data.style);
    e!(opened);
    e!(closed);
    e!(anchors);
    e!(last_anchor_id);
    e!(document);

    // Enums are int-sized.
    v.push(Row {
        name: "sizeof(yaml_encoding_t)".into(),
        value: size_of::<c_int>(),
    });
    v
}

#[test]
fn struct_layouts_match_the_c_compiler() {
    let rows = rows();
    let dir = common::scratch_dir("layout");
    let mut src = String::from(
        "#include <stdio.h>\n#include <stddef.h>\n#include <yaml.h>\nint main(void) {\n",
    );
    for r in &rows {
        src.push_str(&format!(
            "    printf(\"%s=%zu\\n\", \"{}\", (size_t)({}));\n",
            r.name, r.name
        ));
    }
    src.push_str("    return 0;\n}\n");
    // alignof needs _Alignof; map it.
    let src = src.replace("alignof(", "_Alignof(");
    let c_file = dir.join("layout.c");
    std::fs::write(&c_file, src).unwrap();
    let exe = common::compile_c(&c_file, &dir, &[]);
    let (ok, out, err) = common::run(&exe, &[]);
    assert!(ok, "layout program failed: {err}");
    let mut c_values = std::collections::HashMap::new();
    for line in out.lines() {
        let (k, v) = line.split_once('=').unwrap();
        c_values.insert(
            k.replace("_Alignof(", "alignof("),
            v.parse::<usize>().unwrap(),
        );
    }
    let mut bad = Vec::new();
    for r in &rows {
        let key = r.name.clone();
        let got = c_values
            .get(&key.replace("alignof(", "_Alignof("))
            .or_else(|| c_values.get(&key));
        match got {
            Some(&c) if c == r.value => {}
            other => bad.push(format!("{}: rust {} vs C {:?}", r.name, r.value, other)),
        }
    }
    assert!(bad.is_empty(), "layout mismatches:\n{}", bad.join("\n"));
    eprintln!(
        "checked {} sizes/offsets against the C compiler",
        rows.len()
    );
}

/* Constructs events, emits them into a string, with several emitter settings. */
#include "common.h"

static int emit_all(yaml_emitter_t *em)
{
    yaml_event_t ev;
    yaml_tag_directive_t td = {(yaml_char_t *)"!e!", (yaml_char_t *)"tag:e.com,2000:"};
    int ok = 1;
    ok = ok && yaml_stream_start_event_initialize(&ev, YAML_UTF8_ENCODING) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_document_start_event_initialize(&ev, NULL, &td, &td + 1, 0) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_mapping_start_event_initialize(&ev, NULL, NULL, 1, YAML_BLOCK_MAPPING_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"key", -1, 1, 1, YAML_PLAIN_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_sequence_start_event_initialize(&ev, (yaml_char_t *)"anc", NULL, 1, YAML_BLOCK_SEQUENCE_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, (yaml_char_t *)"!e!thing", (yaml_char_t *)"tagged", -1, 0, 0, YAML_ANY_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"multi\nline text", -1, 1, 1, YAML_LITERAL_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"caf\xc3\xa9 \xe2\x82\xac", -1, 1, 1, YAML_DOUBLE_QUOTED_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_alias_event_initialize(&ev, (yaml_char_t *)"anc") && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_sequence_end_event_initialize(&ev) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"flow", -1, 1, 1, YAML_PLAIN_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_sequence_start_event_initialize(&ev, NULL, NULL, 1, YAML_FLOW_SEQUENCE_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"x", 1, 1, 1, YAML_SINGLE_QUOTED_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"y", 1, 1, 1, YAML_PLAIN_SCALAR_STYLE) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_sequence_end_event_initialize(&ev) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_mapping_end_event_initialize(&ev) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_document_end_event_initialize(&ev, 1) && yaml_emitter_emit(em, &ev);
    ok = ok && yaml_stream_end_event_initialize(&ev) && yaml_emitter_emit(em, &ev);
    return ok;
}

int main(void)
{
    int variant;
    for (variant = 0; variant < 4; variant++) {
        yaml_emitter_t em;
        unsigned char out[8192];
        size_t written = 0;
        int ok;
        yaml_emitter_initialize(&em);
        yaml_emitter_set_output_string(&em, out, sizeof(out), &written);
        if (variant == 1) yaml_emitter_set_canonical(&em, 1);
        if (variant == 2) { yaml_emitter_set_indent(&em, 4); yaml_emitter_set_width(&em, 20); yaml_emitter_set_unicode(&em, 1); }
        if (variant == 3) { yaml_emitter_set_break(&em, YAML_CRLN_BREAK); yaml_emitter_set_width(&em, -1); }
        ok = emit_all(&em);
        printf("=== variant %d ok=%d error=%d problem=%s written=%zu\n", variant, ok, em.error,
               em.problem ? em.problem : "(null)", written);
        print_escaped(out, written);
        putchar('\n');
        yaml_emitter_delete(&em);
    }
    return 0;
}

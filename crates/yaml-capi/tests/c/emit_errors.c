/* Emitter error paths: wrong event order, invalid anchors, and the constructors' validation. */
#include "common.h"

int main(void)
{
    yaml_emitter_t em;
    yaml_event_t ev;
    unsigned char out[256];
    size_t written;
    int r;

    yaml_emitter_initialize(&em);
    yaml_emitter_set_output_string(&em, out, sizeof(out), &written);
    yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"x", 1, 1, 1, YAML_PLAIN_SCALAR_STYLE);
    r = yaml_emitter_emit(&em, &ev);
    printf("scalar first: r=%d error=%d problem=%s; event type after emit=%d\n", r, em.error,
           em.problem ? em.problem : "(null)", ev.type);
    yaml_emitter_delete(&em);

    yaml_emitter_initialize(&em);
    yaml_emitter_set_output_string(&em, out, sizeof(out), &written);
    yaml_stream_start_event_initialize(&ev, YAML_UTF8_ENCODING);
    printf("stream start: %d\n", yaml_emitter_emit(&em, &ev));
    yaml_document_start_event_initialize(&ev, NULL, NULL, NULL, 1);
    printf("doc start: %d\n", yaml_emitter_emit(&em, &ev));
    yaml_alias_event_initialize(&ev, (yaml_char_t *)"a b");
    r = yaml_emitter_emit(&em, &ev);
    printf("alias with space: r=%d error=%d problem=%s\n", r, em.error, em.problem ? em.problem : "(null)");
    yaml_emitter_delete(&em);

    /* constructor validation */
    printf("anchor invalid utf8: %d\n", yaml_alias_event_initialize(&ev, (yaml_char_t *)"\xff"));
    printf("scalar invalid utf8 value: %d\n",
           yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"\xc3\x28", 2, 1, 1, 0));
    printf("scalar truncated utf8: %d\n",
           yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"\xe2\x82", 2, 1, 1, 0));
    printf("scalar bad tag: %d\n",
           yaml_scalar_event_initialize(&ev, NULL, (yaml_char_t *)"\xc0\x80", (yaml_char_t *)"v", 1, 1, 1, 0));
    printf("seq bad anchor: %d\n", yaml_sequence_start_event_initialize(&ev, (yaml_char_t *)"\x80", NULL, 1, 0));
    printf("map bad tag: %d\n", yaml_mapping_start_event_initialize(&ev, NULL, (yaml_char_t *)"\xf8\x88\x80\x80\x80", 1, 0));
    {
        yaml_tag_directive_t bad = {(yaml_char_t *)"!x!", (yaml_char_t *)"\xff"};
        printf("doc start bad tag directive: %d\n", yaml_document_start_event_initialize(&ev, NULL, &bad, &bad + 1, 1));
    }
    /* length -1 means strlen */
    yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"hello", -1, 1, 1, 0);
    printf("strlen length: %zu\n", ev.data.scalar.length);
    yaml_event_delete(&ev);
    printf("after delete: type=%d value=%p\n", ev.type, (void *)ev.data.scalar.value);
    return 0;
}

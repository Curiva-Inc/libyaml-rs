/* yaml_string_write_handler semantics when the output buffer is too small. */
#include "common.h"

int main(void)
{
    size_t sizes[] = {0, 1, 5, 9, 10, 11, 64};
    size_t i;
    for (i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++) {
        unsigned char out[128];
        size_t written = 12345;
        yaml_emitter_t em;
        yaml_event_t ev;
        int ok = 1;
        memset(out, '#', sizeof(out));
        yaml_emitter_initialize(&em);
        yaml_emitter_set_output_string(&em, out, sizes[i], &written);
        printf("size=%zu written-after-set=%zu\n", sizes[i], written);
        yaml_stream_start_event_initialize(&ev, YAML_UTF8_ENCODING);
        ok = ok && yaml_emitter_emit(&em, &ev);
        yaml_document_start_event_initialize(&ev, NULL, NULL, NULL, 1);
        ok = ok && yaml_emitter_emit(&em, &ev);
        yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"0123456789", -1, 1, 1, YAML_PLAIN_SCALAR_STYLE);
        ok = ok && yaml_emitter_emit(&em, &ev);
        yaml_document_end_event_initialize(&ev, 1);
        ok = ok && yaml_emitter_emit(&em, &ev);
        yaml_stream_end_event_initialize(&ev);
        ok = ok && yaml_emitter_emit(&em, &ev);
        ok = ok && yaml_emitter_flush(&em);
        printf("  ok=%d error=%d problem=%s written=%zu hash-after=%d\n  ", ok, em.error,
               em.problem ? em.problem : "(null)", written, sizes[i] < sizeof(out) ? out[sizes[i]] == '#' : -1);
        print_escaped(out, written);
        putchar('\n');
        yaml_emitter_delete(&em);
    }
    return 0;
}

/* set_input / set_output with custom handlers: the reader delivers one byte per call; the writer collects chunks. */
#include "common.h"

struct src { const char *p; size_t left; int calls; int fail_after; };
struct sink { unsigned char buf[4096]; size_t n; int calls; int fail_after; };

static int read_one(void *data, unsigned char *buffer, size_t size, size_t *size_read)
{
    struct src *s = data;
    s->calls++;
    if (s->fail_after >= 0 && s->calls > s->fail_after) return 0;
    if (!s->left || !size) { *size_read = 0; return 1; }
    buffer[0] = (unsigned char)*s->p++;
    s->left--;
    *size_read = 1;
    return 1;
}

static int write_chunk(void *data, unsigned char *buffer, size_t size)
{
    struct sink *s = data;
    s->calls++;
    if (s->fail_after >= 0 && s->calls > s->fail_after) return 0;
    memcpy(s->buf + s->n, buffer, size);
    s->n += size;
    return 1;
}

int main(void)
{
    const char *text = "a: [1, 2]\nb: \"caf\xc3\xa9\"\n";
    struct src s = {text, 0, 0, -1};
    struct sink k = {{0}, 0, 0, -1};
    yaml_parser_t parser;
    yaml_emitter_t em;
    yaml_event_t ev;
    int ok;

    s.left = strlen(text);
    yaml_parser_initialize(&parser);
    yaml_parser_set_input(&parser, read_one, &s);
    yaml_emitter_initialize(&em);
    yaml_emitter_set_output(&em, write_chunk, &k);
    for (;;) {
        if (!yaml_parser_parse(&parser, &ev)) { print_parser_error(&parser); break; }
        if (ev.type == YAML_STREAM_END_EVENT) {
            yaml_emitter_emit(&em, &ev);
            break;
        }
        if (!yaml_emitter_emit(&em, &ev)) { printf("emit failed: %s\n", em.problem); break; }
    }
    yaml_emitter_flush(&em);
    printf("reader calls>1: %d, sink calls>=1: %d, error=%d\n", s.calls > 1, k.calls >= 1, em.error);
    print_escaped(k.buf, k.n);
    putchar('\n');
    yaml_parser_delete(&parser);
    yaml_emitter_delete(&em);

    /* a failing read handler gives a reader error "input error" */
    {
        struct src bad = {text, 0, 0, 3};
        bad.left = strlen(text);
        yaml_parser_initialize(&parser);
        yaml_parser_set_input(&parser, read_one, &bad);
        do { ok = yaml_parser_parse(&parser, &ev); if (ok) yaml_event_delete(&ev); } while (ok);
        print_parser_error(&parser);
        yaml_parser_delete(&parser);
    }
    /* a failing write handler gives a writer error "write error" */
    {
        struct sink bad = {{0}, 0, 0, 0};
        yaml_emitter_initialize(&em);
        yaml_emitter_set_output(&em, write_chunk, &bad);
        yaml_stream_start_event_initialize(&ev, YAML_UTF8_ENCODING);
        yaml_emitter_emit(&em, &ev);
        yaml_document_start_event_initialize(&ev, NULL, NULL, NULL, 1);
        yaml_emitter_emit(&em, &ev);
        yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"x", 1, 1, 1, 0);
        yaml_emitter_emit(&em, &ev);
        yaml_document_end_event_initialize(&ev, 1);
        yaml_emitter_emit(&em, &ev);
        yaml_stream_end_event_initialize(&ev);
        ok = yaml_emitter_emit(&em, &ev);
        printf("failing writer: flush=%d error=%d problem=%s\n", yaml_emitter_flush(&em), em.error,
               em.problem ? em.problem : "(null)");
        yaml_emitter_delete(&em);
    }
    return 0;
}

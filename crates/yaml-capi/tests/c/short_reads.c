/* A parser fed through a custom read handler that returns short reads (1..7 bytes, pseudo-random) and, in a second
 * pass, fails after N bytes. Event streams and error reports must match the string-input parse and the C library. */
#include "common.h"

struct src { const unsigned char *p; size_t left; unsigned state; size_t delivered; long fail_at; int calls; };

static unsigned next(unsigned *s) { *s = *s * 1103515245u + 12345u; return (*s >> 16) & 0x7fff; }

static int reader(void *data, unsigned char *buffer, size_t size, size_t *size_read)
{
    struct src *s = data;
    size_t n;
    s->calls++;
    if (s->fail_at >= 0 && (long)s->delivered >= s->fail_at) return 0;
    n = 1 + next(&s->state) % 7;
    if (n > size) n = size;
    if (n > s->left) n = s->left;
    if (s->fail_at >= 0 && (long)(s->delivered + n) > s->fail_at) n = (size_t)s->fail_at - s->delivered;
    memcpy(buffer, s->p, n);
    s->p += n; s->left -= n; s->delivered += n;
    *size_read = n;   /* 0 means EOF */
    return 1;
}

static unsigned long drive(yaml_parser_t *p, int verbose)
{
    yaml_event_t ev;
    unsigned long h = 5381;
    for (;;) {
        if (!yaml_parser_parse(p, &ev)) { if (verbose) print_parser_error(p); h = h * 33 + 99; return h; }
        h = h * 33 + (unsigned)ev.type + ev.start_mark.index * 7 + ev.end_mark.column;
        if (ev.type == YAML_SCALAR_EVENT) { size_t i; for (i = 0; i < ev.data.scalar.length; i++) h = h * 33 + ev.data.scalar.value[i]; }
        if (verbose) print_event(&ev);
        if (ev.type == YAML_STREAM_END_EVENT) { yaml_event_delete(&ev); return h; }
        yaml_event_delete(&ev);
    }
}

int main(int argc, char **argv)
{
    int i;
    for (i = 1; i < argc; i++) {
        const unsigned char *text = (const unsigned char *)argv[i];
        size_t len = strlen(argv[i]), cut;
        yaml_parser_t a, b;
        unsigned long ha, hb;
        struct src s;
        printf("--- input %d (%zu bytes)\n", i, len);
        yaml_parser_initialize(&a);
        yaml_parser_set_input_string(&a, text, len);
        ha = drive(&a, 1);
        yaml_parser_delete(&a);
        yaml_parser_initialize(&b);
        s.p = text; s.left = len; s.state = 42 + i; s.delivered = 0; s.fail_at = -1; s.calls = 0;
        yaml_parser_set_input(&b, reader, &s);
        hb = drive(&b, 0);
        printf("short reads: same events=%d calls>0=%d error=%d\n", ha == hb, s.calls > 0, b.error);
        yaml_parser_delete(&b);
        /* read errors at every byte position */
        for (cut = 0; cut <= len; cut += (len > 40 ? len / 20 : 1)) {
            yaml_parser_t c;
            yaml_event_t ev;
            int ok;
            yaml_parser_initialize(&c);
            s.p = text; s.left = len; s.state = 7; s.delivered = 0; s.fail_at = (long)cut; s.calls = 0;
            yaml_parser_set_input(&c, reader, &s);
            do { ok = yaml_parser_parse(&c, &ev); if (ok) { yaml_event_type_t t = ev.type; yaml_event_delete(&ev); if (t == YAML_STREAM_END_EVENT) break; } } while (ok);
            printf("fail_at=%zu ok=%d ", cut, ok);
            print_parser_error(&c);
            yaml_parser_delete(&c);
        }
    }
    return 0;
}

/* Test driver for the emitter port: runs a command script against the ORIGINAL libyaml and prints the result of every
 * command plus the output bytes. Stdin protocol: see crates/yaml/tests/emitter_common/mod.rs. */
#include <yaml.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static char *tok(void) {
    static char buf[1 << 23];
    int c;
    size_t n = 0;
    while ((c = getchar_unlocked()) != EOF && (c == ' ' || c == '\n' || c == '\t' || c == '\r')) {}
    if (c == EOF) { fprintf(stderr, "eof\n"); exit(2); }
    do { if (n < sizeof buf - 1) buf[n++] = (char)c; } while ((c = getchar_unlocked()) != EOF && c != ' ' && c != '\n' && c != '\t' && c != '\r');
    buf[n] = 0;
    return buf;
}
static long itok(void) { return strtol(tok(), NULL, 10); }

static int hv(char c) { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; }

/* hex token: "-" = NULL, otherwise "x" + hex digits. Returns malloc'd NUL-terminated buffer, sets *len. */
static unsigned char *stok(size_t *len) {
    char *t = tok();
    if (t[0] == '-') { if (len) *len = 0; return NULL; }
    size_t n = (strlen(t) - 1) / 2;
    unsigned char *r = malloc(n + 1);
    for (size_t i = 0; i < n; i++) {
        r[i] = (unsigned char)((hv(t[1 + 2 * i]) << 4) | hv(t[2 + 2 * i]));
    }
    r[n] = 0;
    if (len) *len = n;
    return r;
}

static void hexout(const unsigned char *p, size_t n) {
    static const char H[] = "0123456789abcdef";
    putchar_unlocked('x');
    for (size_t i = 0; i < n; i++) { putchar_unlocked(H[p[i] >> 4]); putchar_unlocked(H[p[i] & 15]); }
}

static yaml_emitter_t em;
#define EMIT(ev) (dead ? (yaml_event_delete(&(ev)), 1) : yaml_emitter_emit(&em, &(ev)))
static size_t written = 0;

static void result(int idx, int rc) {
    printf("R %d %d %d ", idx, rc, (int)em.error);
    if (em.problem) { hexout((const unsigned char *)em.problem, strlen(em.problem)); } else printf("-");
    printf("\n");
}

static int run_case(void) {
    int canonical, unicode, nlimit;
    long limit;
    long width, indent, brk, enc;
    int has_width, has_indent, has_break, has_enc;
    { int c; while ((c = getchar_unlocked()) == ' ' || c == '\n') {} if (c == EOF) return 0; ungetc(c, stdin); canonical = (int)itok(); }
    unicode = itok();
    has_width = itok(); width = itok();
    has_indent = itok(); indent = itok();
    has_break = itok(); brk = itok();
    has_enc = itok(); enc = itok();
    limit = itok();
    (void)nlimit;
    size_t cap = (size_t)limit;
    unsigned char *out = calloc(cap + 1, 1);
    written = 0;
    yaml_emitter_initialize(&em);
    yaml_emitter_set_output_string(&em, out, cap, &written);
    if (has_enc) yaml_emitter_set_encoding(&em, (yaml_encoding_t)enc);
    yaml_emitter_set_canonical(&em, canonical);
    yaml_emitter_set_unicode(&em, unicode);
    if (has_width) yaml_emitter_set_width(&em, (int)width);
    if (has_indent) yaml_emitter_set_indent(&em, (int)indent);
    if (has_break) yaml_emitter_set_break(&em, (yaml_break_t)brk);

    int ncmd = itok();
    int dead = 0;
    for (int c = 0; c < ncmd; c++) {
        char *cmd = tok();
        yaml_event_t ev;
        int rc = 1;
        if (!strcmp(cmd, "SS")) {
            yaml_stream_start_event_initialize(&ev, (yaml_encoding_t)itok());
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "SE")) {
            yaml_stream_end_event_initialize(&ev);
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "NOEV")) {
            memset(&ev, 0, sizeof ev);
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "DS")) {
            int hasvd = itok(); yaml_version_directive_t vd; vd.major = itok(); vd.minor = itok();
            int implicit = itok();
            int ntd = itok();
            yaml_tag_directive_t *tds = calloc(ntd + 1, sizeof *tds);
            for (int i = 0; i < ntd; i++) { tds[i].handle = stok(NULL); tds[i].prefix = stok(NULL); }
            if (!yaml_document_start_event_initialize(&ev, hasvd ? &vd : NULL, tds, tds + ntd, implicit)) {
                printf("R %d INITFAIL\n", c); continue;
            }
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "DE")) {
            yaml_document_end_event_initialize(&ev, itok());
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "AL")) {
            unsigned char *a = stok(NULL);
            if (!yaml_alias_event_initialize(&ev, a)) { printf("R %d INITFAIL\n", c); continue; }
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "SC")) {
            unsigned char *a = stok(NULL), *t = stok(NULL); size_t vl; unsigned char *v = stok(&vl);
            int pi = itok(), qi = itok(), st = itok();
            if (!yaml_scalar_event_initialize(&ev, a, t, v, (int)vl, pi, qi, (yaml_scalar_style_t)st)) { printf("R %d INITFAIL\n", c); continue; }
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "SQ")) {
            unsigned char *a = stok(NULL), *t = stok(NULL); int im = itok(), st = itok();
            if (!yaml_sequence_start_event_initialize(&ev, a, t, im, (yaml_sequence_style_t)st)) { printf("R %d INITFAIL\n", c); continue; }
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "SQE")) {
            yaml_sequence_end_event_initialize(&ev);
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "MP")) {
            unsigned char *a = stok(NULL), *t = stok(NULL); int im = itok(), st = itok();
            if (!yaml_mapping_start_event_initialize(&ev, a, t, im, (yaml_mapping_style_t)st)) { printf("R %d INITFAIL\n", c); continue; }
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "MPE")) {
            yaml_mapping_end_event_initialize(&ev);
            rc = EMIT(ev);
        } else if (!strcmp(cmd, "OPEN")) {
            rc = dead ? 1 : yaml_emitter_open(&em);
        } else if (!strcmp(cmd, "CLOSE")) {
            rc = dead ? 1 : yaml_emitter_close(&em);
        } else if (!strcmp(cmd, "FLUSH")) {
            rc = dead ? 1 : yaml_emitter_flush(&em);
        } else if (!strcmp(cmd, "DOC")) {
            int hasvd = itok(); yaml_version_directive_t vd; vd.major = itok(); vd.minor = itok();
            int si = itok(), ei = itok();
            int ntd = itok();
            yaml_tag_directive_t *tds = calloc(ntd + 1, sizeof *tds);
            for (int i = 0; i < ntd; i++) { tds[i].handle = stok(NULL); tds[i].prefix = stok(NULL); }
            yaml_document_t doc;
            if (!yaml_document_initialize(&doc, hasvd ? &vd : NULL, tds, tds + ntd, si, ei)) { printf("R %d INITFAIL\n", c); continue; }
            int nn = itok();
            int *kinds = calloc(nn + 1, sizeof(int));
            int (*app)[3] = calloc(1 << 20, sizeof *app);  /* (parent, a, b) */
            int napp = 0;
            for (int i = 1; i <= nn; i++) {
                char *k = tok();
                if (k[0] == 'S') {
                    unsigned char *t = stok(NULL); size_t vl; unsigned char *v = stok(&vl); int st = itok();
                    if (yaml_document_add_scalar(&doc, t, v, (int)vl, (yaml_scalar_style_t)st) != i) { printf("R %d ADDFAIL\n", c); exit(3); }
                } else if (k[0] == 'Q') {
                    unsigned char *t = stok(NULL); int st = itok(); int n = itok();
                    if (yaml_document_add_sequence(&doc, t, (yaml_sequence_style_t)st) != i) { printf("R %d ADDFAIL\n", c); exit(3); }
                    for (int j = 0; j < n; j++) { app[napp][0] = i; app[napp][1] = itok(); app[napp][2] = 0; napp++; }
                } else {
                    unsigned char *t = stok(NULL); int st = itok(); int n = itok();
                    if (yaml_document_add_mapping(&doc, t, (yaml_mapping_style_t)st) != i) { printf("R %d ADDFAIL\n", c); exit(3); }
                    for (int j = 0; j < n; j++) { app[napp][0] = -i; app[napp][1] = itok(); app[napp][2] = itok(); napp++; }
                }
            }
            for (int j = 0; j < napp; j++) {
                if (app[j][0] > 0) yaml_document_append_sequence_item(&doc, app[j][0], app[j][1]);
                else yaml_document_append_mapping_pair(&doc, -app[j][0], app[j][1], app[j][2]);
            }
            if (dead) { yaml_document_delete(&doc); rc = 1; } else rc = yaml_emitter_dump(&em, &doc);
        } else {
            fprintf(stderr, "bad command %s\n", cmd); exit(2);
        }
        if (dead) printf("R %d DEAD\n", c);
        else {
            result(c, rc);
            /* The original libyaml never empties the UTF-16 raw buffer after a failed write, so a later flush overflows it
             * (heap-buffer-overflow in writer.c). That is undefined behaviour in the C, so nothing is run past this point. */
            if (em.error == YAML_WRITER_ERROR && (em.encoding == YAML_UTF16LE_ENCODING || em.encoding == YAML_UTF16BE_ENCODING)) dead = 1;
        }
    }
    printf("OUT ");
    hexout(out, written);
    printf("\nEND\n");
    yaml_emitter_delete(&em);
    free(out);
    return 1;
}

int main(void) {
    while (run_case()) {}
    return 0;
}

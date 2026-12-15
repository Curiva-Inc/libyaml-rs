/* Reference token dumper for the scanner differential test (crates/yaml/tests/scanner_*.rs).
 * Usage: scanner_dump PACK   where PACK is a sequence of (u32 little-endian length, bytes) records.
 * For every record prints "== <index>" and the token / error lines described in scanner_common/mod.rs. */
#include <yaml.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *name(yaml_token_type_t t)
{
    switch (t) {
    case YAML_NO_TOKEN: return "NONE";
    case YAML_STREAM_START_TOKEN: return "STREAM-START";
    case YAML_STREAM_END_TOKEN: return "STREAM-END";
    case YAML_VERSION_DIRECTIVE_TOKEN: return "VERSION-DIRECTIVE";
    case YAML_TAG_DIRECTIVE_TOKEN: return "TAG-DIRECTIVE";
    case YAML_DOCUMENT_START_TOKEN: return "DOCUMENT-START";
    case YAML_DOCUMENT_END_TOKEN: return "DOCUMENT-END";
    case YAML_BLOCK_SEQUENCE_START_TOKEN: return "BLOCK-SEQUENCE-START";
    case YAML_BLOCK_MAPPING_START_TOKEN: return "BLOCK-MAPPING-START";
    case YAML_BLOCK_END_TOKEN: return "BLOCK-END";
    case YAML_FLOW_SEQUENCE_START_TOKEN: return "FLOW-SEQUENCE-START";
    case YAML_FLOW_SEQUENCE_END_TOKEN: return "FLOW-SEQUENCE-END";
    case YAML_FLOW_MAPPING_START_TOKEN: return "FLOW-MAPPING-START";
    case YAML_FLOW_MAPPING_END_TOKEN: return "FLOW-MAPPING-END";
    case YAML_BLOCK_ENTRY_TOKEN: return "BLOCK-ENTRY";
    case YAML_FLOW_ENTRY_TOKEN: return "FLOW-ENTRY";
    case YAML_KEY_TOKEN: return "KEY";
    case YAML_VALUE_TOKEN: return "VALUE";
    case YAML_ALIAS_TOKEN: return "ALIAS";
    case YAML_ANCHOR_TOKEN: return "ANCHOR";
    case YAML_TAG_TOKEN: return "TAG";
    case YAML_SCALAR_TOKEN: return "SCALAR";
    }
    return "?";
}

static void esc(const unsigned char *s, size_t n)
{
    size_t i;
    putchar('"');
    for (i = 0; i < n; i++) {
        unsigned char c = s[i];
        if (c >= 0x20 && c < 0x7f && c != '\\' && c != '"') putchar(c);
        else printf("\\x%02x", c);
    }
    putchar('"');
}

static void cesc(const unsigned char *s)
{
    if (!s) fputs("null", stdout);
    else esc(s, strlen((const char *)s));
}

static void mark(yaml_mark_t m)
{
    printf("%lu:%lu:%lu", (unsigned long)m.index, (unsigned long)m.line, (unsigned long)m.column);
}

static void print_token(const yaml_token_t *t)
{
    printf("T %s ", name(t->type));
    mark(t->start_mark);
    putchar(' ');
    mark(t->end_mark);
    switch (t->type) {
    case YAML_STREAM_START_TOKEN:
        printf(" enc=%d", (int)t->data.stream_start.encoding); break;
    case YAML_VERSION_DIRECTIVE_TOKEN:
        printf(" %d.%d", t->data.version_directive.major, t->data.version_directive.minor); break;
    case YAML_TAG_DIRECTIVE_TOKEN:
        fputs(" handle=", stdout); cesc(t->data.tag_directive.handle);
        fputs(" prefix=", stdout); cesc(t->data.tag_directive.prefix); break;
    case YAML_ALIAS_TOKEN:
        fputs(" value=", stdout); cesc(t->data.alias.value); break;
    case YAML_ANCHOR_TOKEN:
        fputs(" value=", stdout); cesc(t->data.anchor.value); break;
    case YAML_TAG_TOKEN:
        fputs(" handle=", stdout); cesc(t->data.tag.handle);
        fputs(" suffix=", stdout); cesc(t->data.tag.suffix); break;
    case YAML_SCALAR_TOKEN:
        printf(" style=%d len=%lu ", (int)t->data.scalar.style, (unsigned long)t->data.scalar.length);
        esc(t->data.scalar.value, t->data.scalar.length); break;
    default: break;
    }
    putchar('\n');
}

static void print_error(const yaml_parser_t *p)
{
    printf("E kind=%d problem=", (int)p->error);
    if (p->problem) { putchar('"'); fputs(p->problem, stdout); putchar('"'); } else fputs("null", stdout);
    printf(" offset=%lu value=%d pmark=", (unsigned long)p->problem_offset, p->problem_value);
    mark(p->problem_mark);
    fputs(" context=", stdout);
    if (p->context) { putchar('"'); fputs(p->context, stdout); putchar('"'); } else fputs("null", stdout);
    fputs(" cmark=", stdout);
    mark(p->context_mark);
    putchar('\n');
}

int main(int argc, char **argv)
{
    FILE *f;
    unsigned char hdr[4];
    unsigned long n = 0;

    if (argc < 2) return 2;
    f = fopen(argv[1], "rb");
    if (!f) return 2;
    while (fread(hdr, 1, 4, f) == 4) {
        size_t len = hdr[0] | (hdr[1] << 8) | (hdr[2] << 16) | ((size_t)hdr[3] << 24);
        unsigned char *buf = malloc(len ? len : 1);
        yaml_parser_t parser;
        yaml_token_t token;
        int i, done = 0, ok = 1;

        if (fread(buf, 1, len, f) != len) return 2;
        printf("== %lu\n", n++);
        yaml_parser_initialize(&parser);
        yaml_parser_set_input_string(&parser, buf, len);
        while (!done) {
            if (!yaml_parser_scan(&parser, &token)) { ok = 0; print_error(&parser); break; }
            print_token(&token);
            done = (token.type == YAML_STREAM_END_TOKEN);
            yaml_token_delete(&token);
        }
        for (i = 0; i < 3; i++) {
            int r = yaml_parser_scan(&parser, &token);
            printf("X ret=%d ", r);
            if (!r) print_error(&parser); else { print_token(&token); yaml_token_delete(&token); }
        }
        (void)ok;
        printf("M ");
        mark(parser.mark);
        putchar('\n');
        yaml_parser_delete(&parser);
        free(buf);
    }
    fclose(f);
    return 0;
}

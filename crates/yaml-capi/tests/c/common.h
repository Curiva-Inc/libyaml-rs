/* Shared printers for the C smoke programs: the same output is produced against the Rust port and the original C
 * library, and the Rust test compares the two. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <yaml.h>

static void print_escaped(const unsigned char *s, size_t n)
{
    size_t i;
    putchar('"');
    if (!s) { fputs("(null)", stdout); putchar('"'); return; }
    for (i = 0; i < n; i++) {
        unsigned char c = s[i];
        if (c == '\\') fputs("\\\\", stdout);
        else if (c == '"') fputs("\\\"", stdout);
        else if (c == '\n') fputs("\\n", stdout);
        else if (c == '\t') fputs("\\t", stdout);
        else if (c < 0x20 || c == 0x7f) printf("\\x%02x", c);
        else putchar(c);
    }
    putchar('"');
}

static void print_cstr(const unsigned char *s)
{
    if (!s) fputs("(null)", stdout); else print_escaped(s, strlen((const char *)s));
}

static void print_marks(yaml_mark_t a, yaml_mark_t b)
{
    printf(" [%zu:%zu:%zu-%zu:%zu:%zu]", a.index, a.line, a.column, b.index, b.line, b.column);
}

static void print_event(const yaml_event_t *e)
{
    yaml_tag_directive_t *td;
    switch (e->type) {
    case YAML_NO_EVENT: printf("NONE"); break;
    case YAML_STREAM_START_EVENT: printf("STREAM-START enc=%d", e->data.stream_start.encoding); break;
    case YAML_STREAM_END_EVENT: printf("STREAM-END"); break;
    case YAML_DOCUMENT_START_EVENT:
        printf("DOC-START implicit=%d", e->data.document_start.implicit);
        if (e->data.document_start.version_directive)
            printf(" version=%d.%d", e->data.document_start.version_directive->major,
                   e->data.document_start.version_directive->minor);
        for (td = e->data.document_start.tag_directives.start; td != e->data.document_start.tag_directives.end; td++) {
            printf(" tag=");
            print_cstr(td->handle);
            putchar('=');
            print_cstr(td->prefix);
        }
        break;
    case YAML_DOCUMENT_END_EVENT: printf("DOC-END implicit=%d", e->data.document_end.implicit); break;
    case YAML_ALIAS_EVENT: printf("ALIAS "); print_cstr(e->data.alias.anchor); break;
    case YAML_SCALAR_EVENT:
        printf("SCALAR style=%d plain=%d quoted=%d len=%zu anchor=", e->data.scalar.style,
               e->data.scalar.plain_implicit, e->data.scalar.quoted_implicit, e->data.scalar.length);
        print_cstr(e->data.scalar.anchor);
        printf(" tag=");
        print_cstr(e->data.scalar.tag);
        printf(" value=");
        print_escaped(e->data.scalar.value, e->data.scalar.length);
        break;
    case YAML_SEQUENCE_START_EVENT:
        printf("SEQ-START style=%d implicit=%d anchor=", e->data.sequence_start.style, e->data.sequence_start.implicit);
        print_cstr(e->data.sequence_start.anchor);
        printf(" tag=");
        print_cstr(e->data.sequence_start.tag);
        break;
    case YAML_SEQUENCE_END_EVENT: printf("SEQ-END"); break;
    case YAML_MAPPING_START_EVENT:
        printf("MAP-START style=%d implicit=%d anchor=", e->data.mapping_start.style, e->data.mapping_start.implicit);
        print_cstr(e->data.mapping_start.anchor);
        printf(" tag=");
        print_cstr(e->data.mapping_start.tag);
        break;
    case YAML_MAPPING_END_EVENT: printf("MAP-END"); break;
    default: printf("?%d", e->type);
    }
    print_marks(e->start_mark, e->end_mark);
    putchar('\n');
}

static void print_token(const yaml_token_t *t)
{
    printf("TOKEN %d", t->type);
    switch (t->type) {
    case YAML_STREAM_START_TOKEN: printf(" enc=%d", t->data.stream_start.encoding); break;
    case YAML_VERSION_DIRECTIVE_TOKEN: printf(" %d.%d", t->data.version_directive.major, t->data.version_directive.minor); break;
    case YAML_TAG_DIRECTIVE_TOKEN:
        putchar(' '); print_cstr(t->data.tag_directive.handle); putchar(' '); print_cstr(t->data.tag_directive.prefix); break;
    case YAML_ALIAS_TOKEN: putchar(' '); print_cstr(t->data.alias.value); break;
    case YAML_ANCHOR_TOKEN: putchar(' '); print_cstr(t->data.anchor.value); break;
    case YAML_TAG_TOKEN:
        putchar(' '); print_cstr(t->data.tag.handle); putchar(' '); print_cstr(t->data.tag.suffix); break;
    case YAML_SCALAR_TOKEN:
        printf(" style=%d len=%zu ", t->data.scalar.style, t->data.scalar.length);
        print_escaped(t->data.scalar.value, t->data.scalar.length); break;
    default: break;
    }
    print_marks(t->start_mark, t->end_mark);
    putchar('\n');
}

static void print_parser_error(const yaml_parser_t *p)
{
    printf("ERROR kind=%d problem=%s offset=%zu value=%d", p->error, p->problem ? p->problem : "(null)",
           p->problem_offset, p->problem_value);
    printf(" problem_mark=%zu:%zu:%zu", p->problem_mark.index, p->problem_mark.line, p->problem_mark.column);
    printf(" context=%s context_mark=%zu:%zu:%zu\n", p->context ? p->context : "(null)",
           p->context_mark.index, p->context_mark.line, p->context_mark.column);
}

static void print_document(yaml_document_t *d)
{
    yaml_node_t *n;
    int i = 1;
    printf("DOC nodes=%d implicit=%d/%d", (int)(d->nodes.top - d->nodes.start), d->start_implicit, d->end_implicit);
    if (d->version_directive) printf(" version=%d.%d", d->version_directive->major, d->version_directive->minor);
    if (d->tag_directives.start != d->tag_directives.end) {
        yaml_tag_directive_t *td;
        for (td = d->tag_directives.start; td != d->tag_directives.end; td++) {
            printf(" tag=");
            print_cstr(td->handle);
            putchar('=');
            print_cstr(td->prefix);
        }
    }
    print_marks(d->start_mark, d->end_mark);
    putchar('\n');
    for (n = d->nodes.start; n < d->nodes.top; n++, i++) {
        printf("  node %d type=%d tag=", i, n->type);
        print_cstr(n->tag);
        switch (n->type) {
        case YAML_SCALAR_NODE:
            printf(" style=%d len=%zu value=", n->data.scalar.style, n->data.scalar.length);
            print_escaped(n->data.scalar.value, n->data.scalar.length);
            break;
        case YAML_SEQUENCE_NODE: {
            yaml_node_item_t *it;
            printf(" style=%d items=", n->data.sequence.style);
            for (it = n->data.sequence.items.start; it < n->data.sequence.items.top; it++) printf("%d,", *it);
            break;
        }
        case YAML_MAPPING_NODE: {
            yaml_node_pair_t *pr;
            printf(" style=%d pairs=", n->data.mapping.style);
            for (pr = n->data.mapping.pairs.start; pr < n->data.mapping.pairs.top; pr++) printf("%d:%d,", pr->key, pr->value);
            break;
        }
        default: break;
        }
        print_marks(n->start_mark, n->end_mark);
        putchar('\n');
    }
}

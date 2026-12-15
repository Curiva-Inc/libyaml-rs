/* The whole public API in one program: parse -> load -> modify -> dump, with emitter options, string output,
 * custom-handler output with small chunks, and the event round trip. Output is compared with the C library. */
#include "common.h"

struct sink { unsigned char *buf; size_t n, cap; int calls; };

static int write_cb(void *data, unsigned char *buffer, size_t size)
{
    struct sink *s = data;
    s->calls++;
    if (s->n + size > s->cap) return 0;
    memcpy(s->buf + s->n, buffer, size);
    s->n += size;
    return 1;
}

static int find_scalar(yaml_document_t *d, const char *text)
{
    yaml_node_t *n;
    int i = 1;
    for (n = d->nodes.start; n < d->nodes.top; n++, i++)
        if (n->type == YAML_SCALAR_NODE && strlen(text) == n->data.scalar.length && !memcmp(n->data.scalar.value, text, n->data.scalar.length))
            return i;
    return 0;
}

/* modify: append items to the first sequence, add pairs to the first mapping, wrap in a new root mapping */
static void modify(yaml_document_t *d)
{
    yaml_node_t *n;
    int i = 1, seq = 0, map = 0, v, k, newroot;
    for (n = d->nodes.start; n < d->nodes.top; n++, i++) {
        if (n->type == YAML_SEQUENCE_NODE && !seq) seq = i;
        if (n->type == YAML_MAPPING_NODE && !map) map = i;
    }
    if (seq) {
        v = yaml_document_add_scalar(d, NULL, (yaml_char_t *)"appended \"item\"", -1, YAML_ANY_SCALAR_STYLE);
        printf("append seq item: %d\n", yaml_document_append_sequence_item(d, seq, v));
    }
    if (map) {
        k = yaml_document_add_scalar(d, NULL, (yaml_char_t *)"added-key", -1, YAML_PLAIN_SCALAR_STYLE);
        v = yaml_document_add_scalar(d, (yaml_char_t *)"tag:yaml.org,2002:int", (yaml_char_t *)"42", 2, YAML_PLAIN_SCALAR_STYLE);
        printf("append map pair: %d\n", yaml_document_append_mapping_pair(d, map, k, v));
    }
    i = find_scalar(d, "b");
    if (i) {
        yaml_node_t *s = yaml_document_get_node(d, i);
        s->data.scalar.style = YAML_DOUBLE_QUOTED_SCALAR_STYLE;       /* in-place edit through the node pointer */
    }
    if (yaml_document_get_root_node(d) && yaml_document_get_root_node(d)->type != YAML_MAPPING_NODE) {
        int old = 1;
        newroot = yaml_document_add_mapping(d, NULL, YAML_BLOCK_MAPPING_STYLE);
        k = yaml_document_add_scalar(d, NULL, (yaml_char_t *)"wrapped", -1, YAML_PLAIN_SCALAR_STYLE);
        printf("wrap pair: %d (new root is node %d; root stays node 1: %d)\n",
               yaml_document_append_mapping_pair(d, newroot, k, old), newroot, yaml_document_get_root_node(d) == d->nodes.start);
    }
}

/* returns the number of documents handed to yaml_emitter_dump: the emitter owns those (success or failure) */
static int dump_variant(yaml_document_t *docs, int ndocs, int variant)
{
    yaml_emitter_t em;
    unsigned char out[1 << 16];
    size_t written = 0;
    struct sink sk = {out, 0, sizeof(out), 0};
    int i, ok = 1, handed = 0;
    yaml_emitter_initialize(&em);
    if (variant == 0) yaml_emitter_set_output_string(&em, out, sizeof(out), &written);
    else yaml_emitter_set_output(&em, write_cb, &sk);
    if (variant == 1) { yaml_emitter_set_canonical(&em, 1); yaml_emitter_set_unicode(&em, 1); }
    if (variant == 2) { yaml_emitter_set_indent(&em, 4); yaml_emitter_set_width(&em, 20); yaml_emitter_set_break(&em, YAML_CRLN_BREAK); yaml_emitter_set_encoding(&em, YAML_UTF16LE_ENCODING); }
    if (variant == 3) { yaml_emitter_set_width(&em, -1); yaml_emitter_set_unicode(&em, 0); yaml_emitter_set_break(&em, YAML_CR_BREAK); }
    for (i = 0; i < ndocs && ok; i++) { handed++; ok = yaml_emitter_dump(&em, &docs[i]); }   /* each dump consumes its document */
    if (ndocs > 0) ok = ok && yaml_emitter_close(&em);   /* the C asserts on close without open */
    if (ndocs > 0) ok = ok && yaml_emitter_flush(&em);   /* likewise asserts before the stream starts */
    printf("variant %d: ok=%d error=%d problem=%s written=%zu calls=%d\n", variant, ok, em.error,
           em.problem ? em.problem : "(null)", variant == 0 ? written : sk.n, sk.calls);
    print_escaped(out, variant == 0 ? written : sk.n);
    putchar('\n');
    yaml_emitter_delete(&em);
    return handed;
}

int main(int argc, char **argv)
{
    int a;
    for (a = 1; a < argc; a++) {
        yaml_parser_t parser;
        yaml_document_t docs[4], copy[4];
        int nd = 0, variant, i;
        printf("=== input %d\n", a);
        yaml_parser_initialize(&parser);
        yaml_parser_set_input_string(&parser, (const unsigned char *)argv[a], strlen(argv[a]));
        while (nd < 4) {
            if (!yaml_parser_load(&parser, &docs[nd])) { print_parser_error(&parser); break; }
            if (!yaml_document_get_root_node(&docs[nd])) { yaml_document_delete(&docs[nd]); break; }
            modify(&docs[nd]);
            print_document(&docs[nd]);
            nd++;
        }
        yaml_parser_delete(&parser);
        for (variant = 0; variant < 4; variant++) {
            /* dump consumes documents: re-load a fresh copy of the modified-original for each variant */
            yaml_parser_t p2;
            int n2 = 0;
            yaml_parser_initialize(&p2);
            yaml_parser_set_input_string(&p2, (const unsigned char *)argv[a], strlen(argv[a]));
            while (n2 < 4) {
                if (!yaml_parser_load(&p2, &copy[n2])) break;
                if (!yaml_document_get_root_node(&copy[n2])) { yaml_document_delete(&copy[n2]); break; }
                modify(&copy[n2]);
                n2++;
            }
            yaml_parser_delete(&p2);
            for (i = dump_variant(copy, n2, variant); i < n2; i++) yaml_document_delete(&copy[i]);   /* never-dumped docs only */
        }
        for (i = 0; i < nd; i++) yaml_document_delete(&docs[i]);
    }
    return 0;
}

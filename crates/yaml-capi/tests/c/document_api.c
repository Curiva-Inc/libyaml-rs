/* Builds a document with the C-layout document API, reads nodes.start/top and the item/pair arrays by hand,
 * grows past the initial stack size, then dumps it with the emitter. */
#include "common.h"

int main(void)
{
    yaml_document_t doc;
    yaml_emitter_t emitter;
    unsigned char out[4096];
    size_t written = 0;
    yaml_version_directive_t vd = {1, 1};
    yaml_tag_directive_t tds[2] = {{(yaml_char_t *)"!e!", (yaml_char_t *)"tag:example.com,2000:"},
                                   {(yaml_char_t *)"!f!", (yaml_char_t *)"tag:f.com,2001:"}};
    int root, seq, map, k, v, i;
    char name[32];

    if (!yaml_document_initialize(&doc, &vd, tds, tds + 2, 0, 0)) { printf("init failed\n"); return 1; }
    root = yaml_document_add_mapping(&doc, NULL, YAML_BLOCK_MAPPING_STYLE);
    k = yaml_document_add_scalar(&doc, NULL, (yaml_char_t *)"list", -1, YAML_PLAIN_SCALAR_STYLE);
    seq = yaml_document_add_sequence(&doc, NULL, YAML_BLOCK_SEQUENCE_STYLE);
    printf("root=%d k=%d seq=%d\n", root, k, seq);
    printf("append pair: %d\n", yaml_document_append_mapping_pair(&doc, root, k, seq));
    for (i = 0; i < 40; i++) {                 /* beyond INITIAL_STACK_SIZE: exercises the doubling */
        sprintf(name, "item%d", i);
        v = yaml_document_add_scalar(&doc, (yaml_char_t *)"tag:yaml.org,2002:str", (yaml_char_t *)name, -1,
                                     i % 2 ? YAML_DOUBLE_QUOTED_SCALAR_STYLE : YAML_PLAIN_SCALAR_STYLE);
        if (!yaml_document_append_sequence_item(&doc, seq, v)) { printf("append failed at %d\n", i); return 1; }
    }
    map = yaml_document_add_mapping(&doc, NULL, YAML_FLOW_MAPPING_STYLE);
    k = yaml_document_add_scalar(&doc, NULL, (yaml_char_t *)"a\0b", 3, YAML_ANY_SCALAR_STYLE);
    v = yaml_document_add_scalar(&doc, NULL, (yaml_char_t *)"", 0, YAML_SINGLE_QUOTED_SCALAR_STYLE);
    yaml_document_append_mapping_pair(&doc, map, k, v);
    yaml_document_append_sequence_item(&doc, seq, map);
    printf("bad utf8 scalar: %d\n", yaml_document_add_scalar(&doc, NULL, (yaml_char_t *)"\xff", 1, 0));

    printf("root node: type=%d first==root: %d get(1)==root: %d get(0)=%p\n", yaml_document_get_root_node(&doc)->type,
           doc.nodes.start == yaml_document_get_root_node(&doc),
           yaml_document_get_node(&doc, 1) == yaml_document_get_root_node(&doc) ? 1 : 0,
           (void *)yaml_document_get_node(&doc, 0));
    printf("tag of node 2: %s, nodes=%d\n", (char *)yaml_document_get_node(&doc, 2)->tag, (int)(doc.nodes.top - doc.nodes.start));
    printf("seq items=%d\n", (int)(yaml_document_get_node(&doc, seq)->data.sequence.items.top -
                                   yaml_document_get_node(&doc, seq)->data.sequence.items.start));
    print_document(&doc);

    yaml_emitter_initialize(&emitter);
    yaml_emitter_set_output_string(&emitter, out, sizeof(out), &written);
    yaml_emitter_set_width(&emitter, 40);
    printf("dump: %d\n", yaml_emitter_dump(&emitter, &doc));   /* dumps the document, then deletes it */
    printf("closed after dump: doc.nodes.start=%p\n", (void *)doc.nodes.start);
    printf("close: %d\n", yaml_emitter_close(&emitter));
    printf("error=%d written=%zu\n----\n", emitter.error, written);
    fwrite(out, 1, written, stdout);
    yaml_emitter_delete(&emitter);
    return 0;
}

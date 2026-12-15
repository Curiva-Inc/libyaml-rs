#include "common.h"

int main(int argc, char **argv)
{
    int i;
    for (i = 1; i < argc; i++) {
        yaml_parser_t parser;
        yaml_document_t doc;
        printf("--- input %d\n", i);
        yaml_parser_initialize(&parser);
        yaml_parser_set_input_string(&parser, (const unsigned char *)argv[i], strlen(argv[i]));
        for (;;) {
            if (!yaml_parser_load(&parser, &doc)) { print_parser_error(&parser); break; }
            if (!yaml_document_get_root_node(&doc)) { printf("no root (end of stream)\n"); yaml_document_delete(&doc); break; }
            print_document(&doc);
            printf("get_node(0)=%p get_node(n+1)=%p\n", (void *)yaml_document_get_node(&doc, 0),
                   (void *)yaml_document_get_node(&doc, (int)(doc.nodes.top - doc.nodes.start) + 1));
            yaml_document_delete(&doc);
        }
        yaml_parser_delete(&parser);
    }
    return 0;
}

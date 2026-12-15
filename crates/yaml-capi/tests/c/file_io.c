/* set_input_file / set_output_file with tmpfile(). */
#include "common.h"

int main(void)
{
    const char *text = "- one\n- two: 2\n- [3, 4]\n";
    FILE *in = tmpfile(), *out = tmpfile();
    yaml_parser_t parser;
    yaml_emitter_t em;
    yaml_document_t doc;
    char buf[1024];
    size_t n;

    fwrite(text, 1, strlen(text), in);
    rewind(in);
    yaml_parser_initialize(&parser);
    yaml_parser_set_input_file(&parser, in);
    yaml_emitter_initialize(&em);
    yaml_emitter_set_output_file(&em, out);
    yaml_emitter_open(&em);
    while (yaml_parser_load(&parser, &doc) && yaml_document_get_root_node(&doc)) {
        print_document(&doc);
        if (!yaml_emitter_dump(&em, &doc)) { printf("dump failed: %s\n", em.problem); break; }
    }
    yaml_emitter_close(&em);
    yaml_emitter_flush(&em);
    printf("parser error=%d emitter error=%d\n", parser.error, em.error);
    rewind(out);
    n = fread(buf, 1, sizeof(buf), out);
    print_escaped((unsigned char *)buf, n);
    putchar('\n');
    yaml_parser_delete(&parser);
    yaml_emitter_delete(&em);
    fclose(in);
    fclose(out);
    return 0;
}

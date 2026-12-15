#include "common.h"

int main(int argc, char **argv)
{
    int i;
    for (i = 1; i < argc; i++) {
        yaml_parser_t parser;
        yaml_token_t token;
        printf("--- input %d\n", i);
        yaml_parser_initialize(&parser);
        yaml_parser_set_input_string(&parser, (const unsigned char *)argv[i], strlen(argv[i]));
        for (;;) {
            if (!yaml_parser_scan(&parser, &token)) { print_parser_error(&parser); break; }
            print_token(&token);
            if (token.type == YAML_STREAM_END_TOKEN) { yaml_token_delete(&token); break; }
            yaml_token_delete(&token);
        }
        /* after the end (or an error) scan returns 1 with a zeroed token, like the C library */
        {
            int r = yaml_parser_scan(&parser, &token);
            printf("after: r=%d type=%d\n", r, token.type);
        }
        yaml_parser_delete(&parser);
    }
    return 0;
}

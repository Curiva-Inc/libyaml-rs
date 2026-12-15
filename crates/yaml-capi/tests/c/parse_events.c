/* Parses every input given on the command line as a string (arguments are YAML text; "@file" reads a file via
 * yaml_parser_set_input_file) and prints events, or the error. */
#include "common.h"

static int run(const char *arg)
{
    yaml_parser_t parser;
    yaml_event_t event;
    FILE *f = NULL;
    int done = 0, status = 0;

    if (!yaml_parser_initialize(&parser)) { printf("init failed\n"); return 1; }
    if (arg[0] == '@') {
        f = fopen(arg + 1, "rb");
        if (!f) { printf("cannot open\n"); return 1; }
        yaml_parser_set_input_file(&parser, f);
    } else {
        yaml_parser_set_input_string(&parser, (const unsigned char *)arg, strlen(arg));
    }
    while (!done) {
        if (!yaml_parser_parse(&parser, &event)) {
            print_parser_error(&parser);
            status = 1;
            break;
        }
        print_event(&event);
        done = event.type == YAML_STREAM_END_EVENT;
        yaml_event_delete(&event);
    }
    printf("final: eof=%d offset=%zu mark=%zu:%zu:%zu enc=%d start=%d end=%d\n", parser.eof, parser.offset,
           parser.mark.index, parser.mark.line, parser.mark.column, parser.encoding, parser.stream_start_produced,
           parser.stream_end_produced);
    yaml_parser_delete(&parser);
    if (f) fclose(f);
    return status;
}

int main(int argc, char **argv)
{
    int i;
    for (i = 1; i < argc; i++) {
        printf("--- input %d\n", i);
        run(argv[i]);
    }
    return 0;
}

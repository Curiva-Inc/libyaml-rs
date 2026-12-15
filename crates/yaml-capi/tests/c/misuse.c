/* Port-only (the C library asserts or crashes here): calls on zeroed / deleted structs must not crash. */
#include "common.h"

void *yaml_malloc(size_t size);
void *yaml_realloc(void *ptr, size_t size);
void yaml_free(void *ptr);
yaml_char_t *yaml_strdup(const yaml_char_t *);
int yaml_string_extend(yaml_char_t **start, yaml_char_t **pointer, yaml_char_t **end);
int yaml_string_join(yaml_char_t **a_start, yaml_char_t **a_pointer, yaml_char_t **a_end,
        yaml_char_t **b_start, yaml_char_t **b_pointer, yaml_char_t **b_end);
int yaml_stack_extend(void **start, void **top, void **end);
int yaml_queue_extend(void **start, void **head, void **tail, void **end);
int yaml_parser_update_buffer(yaml_parser_t *parser, size_t length);
int yaml_parser_fetch_more_tokens(yaml_parser_t *parser);

int main(void)
{
    yaml_parser_t parser;
    yaml_emitter_t em;
    yaml_event_t ev;
    yaml_token_t tok;
    yaml_document_t doc;

    memset(&parser, 0, sizeof(parser));
    memset(&em, 0, sizeof(em));
    printf("parse on zeroed: %d\n", yaml_parser_parse(&parser, &ev));
    printf("scan on zeroed: %d\n", yaml_parser_scan(&parser, &tok));
    printf("load on zeroed: %d\n", yaml_parser_load(&parser, &doc));
    printf("update_buffer on zeroed: %d\n", yaml_parser_update_buffer(&parser, 1));
    yaml_parser_delete(&parser);
    yaml_parser_delete(&parser);
    yaml_stream_start_event_initialize(&ev, YAML_UTF8_ENCODING);
    printf("emit on zeroed: %d (event type now %d)\n", yaml_emitter_emit(&em, &ev), ev.type);
    printf("flush on zeroed: %d\n", yaml_emitter_flush(&em));
    yaml_emitter_delete(&em);
    yaml_emitter_delete(&em);

    /* DEVIATION (documented): strings that the C check accepts but that are not valid UTF-8 are refused */
    printf("encoded surrogate scalar: %d\n",
           yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"\xed\xa0\x80", 3, 1, 1, 0));
    printf("above U+10FFFF scalar: %d\n",
           yaml_scalar_event_initialize(&ev, NULL, NULL, (yaml_char_t *)"\xf7\xbf\xbf\xbf", 4, 1, 1, 0));
    printf("surrogate in a tag (byte strings keep the C check): %d\n",
           yaml_scalar_event_initialize(&ev, NULL, (yaml_char_t *)"\xed\xa0\x80", (yaml_char_t *)"v", 1, 1, 1, 0));
    yaml_event_delete(&ev);

    /* invalid document uses are refused (the C library asserts) */
    {
        yaml_document_t d;
        int root;
        yaml_document_initialize(&d, NULL, NULL, NULL, 1, 1);
        root = yaml_document_add_mapping(&d, NULL, 0);
        printf("bad append: %d %d %d\n", yaml_document_append_sequence_item(&d, root, 1),
               yaml_document_append_mapping_pair(&d, 999, 1, 1), yaml_document_append_mapping_pair(&d, root, 5, 1));
        yaml_document_delete(&d);
    }

    /* initialise / delete / re-initialise */
    printf("init: %d\n", yaml_parser_initialize(&parser));
    yaml_parser_delete(&parser);
    printf("zeroed after delete: error=%d unread=%zu buffer.start=%p\n", parser.error, parser.unread,
           (void *)parser.buffer.start);
    printf("init again: %d\n", yaml_parser_initialize(&parser));
    printf("parse without input: ");
    printf("%d\n", yaml_parser_parse(&parser, &ev));
    yaml_parser_delete(&parser);

    /* a fresh parser exposes the buffer like the C one (size 49152, pointer == start, unread == 0) */
    yaml_parser_initialize(&parser);
    printf("fresh: unread=%zu eof=%d buffer size=%zu pointer==start:%d error=%d\n", parser.unread, parser.eof,
           (size_t)(parser.buffer.end - parser.buffer.start), parser.buffer.pointer == parser.buffer.start, parser.error);
    yaml_parser_delete(&parser);

    return 0;
}

/* The exported internals of api.c: yaml_string_extend/join, yaml_stack_extend, yaml_queue_extend, yaml_realloc... */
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
    /* internals */
    {
        unsigned char *start = malloc(4), *ptr, *end;
        memcpy(start, "abc", 4);
        ptr = start + 3;
        end = start + 4;
        printf("string_extend: %d size=%zu used=%zu\n", yaml_string_extend(&start, &ptr, &end),
               (size_t)(end - start), (size_t)(ptr - start));
        printf("content: %s next=%d\n", start, start[5]);
        {
            unsigned char *bs = (unsigned char *)yaml_strdup((yaml_char_t *)"XYZ"), *bp = bs + 3, *be = bs + 4;
            printf("string_join: %d -> ", yaml_string_join(&start, &ptr, &end, &bs, &bp, &be));
            printf("%.*s size=%zu\n", (int)(ptr - start), start, (size_t)(end - start));
            yaml_free(bs);
        }
        yaml_free(start);
    }
    {
        int *s = yaml_malloc(4 * sizeof(int)), *t = s + 4, *e = s + 4;
        int i;
        for (i = 0; i < 4; i++) s[i] = i;
        printf("stack_extend: %d -> cap=%zu top=%zu s[3]=%d\n", yaml_stack_extend((void **)&s, (void **)&t, (void **)&e),
               (size_t)(e - s), (size_t)(t - s), s[3]);
        yaml_free(s);
    }
    {
        int *s = yaml_malloc(4 * sizeof(int)), *h = s + 2, *t = s + 4, *e = s + 4;
        s[2] = 7; s[3] = 8;
        printf("queue_extend (move): %d -> head=%zu tail=%zu cap=%zu q=%d,%d\n",
               yaml_queue_extend((void **)&s, (void **)&h, (void **)&t, (void **)&e), (size_t)(h - s), (size_t)(t - s),
               (size_t)(e - s), s[0], s[1]);
        h = s; t = s + 4; e = s + 4;
        printf("queue_extend (grow): %d -> head=%zu tail=%zu cap=%zu\n",
               yaml_queue_extend((void **)&s, (void **)&h, (void **)&t, (void **)&e), (size_t)(h - s), (size_t)(t - s),
               (size_t)(e - s));
        yaml_free(s);
    }
    printf("realloc(NULL,0) ok=%d strdup(NULL)=%p\n", yaml_realloc(NULL, 0) != NULL, (void *)yaml_strdup(NULL));
    return 0;
}

/* SPDX-License-Identifier: Apache-2.0 */
/* Card ARRAY-BOUNDS-INDEX-INVALIDATION, fifth step: a prefix one loop */
/* validates and the next one reads, a truth value as an index, and a length */
/* or position found by a call under `_Generic` or a cast. One function per */
/* line; `bad_*` may leave its array, `ok_*` may not. */
typedef int jmp_buf[64];
struct o { int n; };
int setjmp(jmp_buf env);
int cond(void);
void other(void);
void sink(int x);
void setb(unsigned char *p);
void keep(const unsigned char **p);
void keepn(__SIZE_TYPE__ *p);
char *find(const char *s, int c);
__SIZE_TYPE__ length(const char *s);
jmp_buf env;
unsigned char *gs;
__SIZE_TYPE__ gn;
static const int map[128];
static const int two[2];
#define SKIP continue
#define STORE(p) (*(p) = 200)
#define LOW 3 | 4
#define IS(x) (x) == 1 | 6
#define SPACE ' '

/* A validated prefix, and what does not end it. */
void ok_read_prefix(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_at_least(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] >= 128) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_or(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (i == 9 || s[i] > 127) return; } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_break(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (i == 9) { break; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_skip(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] == ' ') { ++i; } if (i == n) { break; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_continue(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == '\n' || s[i] == 13 && i > 3) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_macro(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == SPACE) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void ok_read_prefix_declared_chain(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; int j; for (i = j = 0; i < n; ++i) { if (s[i] > 127) { return; } } for (; i > 0; ++s, --i) { x += map[*s]; } }
void ok_read_prefix_local(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; int k = 0; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } k++; } k = 200; for (; i > 0; i--, s++) { k = 300; x += map[*s]; } }
void ok_read_prefix_own_array(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; int a[2]; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } a[1] = 200; for (; i > 0; i--, s++) { x += map[*s]; } }

/* Something may change an element between the loops. */
void bad_read_prefix_between_store(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } *s = 200; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_store_index(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } s[0] = 200; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_store_alias(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } *q = 200; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_store_member(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } p->n = 200; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_call(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } other(); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_call_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } setb(s); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_asm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } __asm__("" : : : "memory"); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_setjmp(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } setjmp(env); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_label(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } again: for (; i > 0; i--, s++) { x += map[*s]; } s = q; i = n; if (cond()) { goto again; } }
void bad_read_prefix_between_macro(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } STORE(s); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_global(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } gn = 200; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } s = q; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_pointer_step(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } s++; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_pointer_raise(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } s += 4; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_length(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } i = n; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_length_step(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } i++; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_length_raise(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } i += 4; for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_arm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } if (n > 4) { *q = 200; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_loop(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } while (cond()) { *q = 200; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_pointer_arm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } if (n > 4) { s = q; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_between_length_arm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } if (n > 4) { i = n; } for (; i > 0; i--, s++) { x += map[*s]; } }

/* Something may change an element inside a loop. */
void bad_read_prefix_first_store(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } *q = 200; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_store(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; *q = 200; } }
void bad_read_prefix_second_before_store(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { *q = 200; x += map[*s]; } }
void bad_read_prefix_first_store_index(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } q[0] = 200; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_store_index(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; q[0] = 200; } }
void bad_read_prefix_second_before_store_index(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { q[0] = 200; x += map[*s]; } }
void bad_read_prefix_first_store_member(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } p->n = 200; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_store_member(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; p->n = 200; } }
void bad_read_prefix_second_before_store_member(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { p->n = 200; x += map[*s]; } }
void bad_read_prefix_first_call(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } other(); } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_call(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; other(); } }
void bad_read_prefix_second_before_call(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { other(); x += map[*s]; } }
void bad_read_prefix_first_call_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } setb(s); } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_call_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; setb(s); } }
void bad_read_prefix_second_before_call_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { setb(s); x += map[*s]; } }
void bad_read_prefix_first_asm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } __asm__("" : : : "memory"); } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_asm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; __asm__("" : : : "memory"); } }
void bad_read_prefix_second_before_asm(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { __asm__("" : : : "memory"); x += map[*s]; } }
void bad_read_prefix_first_macro(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } STORE(q); } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_macro(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; STORE(q); } }
void bad_read_prefix_second_before_macro(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q, struct o *p) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { STORE(q); x += map[*s]; } }
void bad_read_prefix_first_condition(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n && (*q = 200); i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_first_step(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++, *q = 200) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_condition(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0 && (*q = 200); i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_step(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++, *q = 200) { x += map[*s]; } }
void bad_read_prefix_second_init(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (*q = 200; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_init_length(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (i = n; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_init_pointer(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (s++; i > 0; i--, s++) { x += map[*s]; } }

/* The names are not the function's alone. */
void bad_read_prefix_exposed_pointer(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; keep(&s); for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } other(); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_exposed_length(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; keepn(&i); for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } other(); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_volatile(volatile unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_volatile_length(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; volatile __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_signed_elements(signed char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_static(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; static __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } other(); for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_global(__SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (gs[i] > 127) { return; } } other(); for (; i > 0; i--, gs++) { x += map[*gs]; } }
void bad_read_prefix_inner_length(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i = n; for (__SIZE_TYPE__ i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_inner_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { unsigned char *s = q; if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_inner_pointer_second(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { unsigned char *s = q; x += map[*s]; } }
void bad_read_prefix_int_elements(int *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_inner_array(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { extern unsigned char s[]; if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_inner_array_second(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { extern unsigned char s[]; x += map[*s]; } }

/* The first loop steps over an element it does not test. */
void bad_read_prefix_start(unsigned char *s, __SIZE_TYPE__ n, __SIZE_TYPE__ k) { int x = 0; __SIZE_TYPE__ i; for (i = k + 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_start_other(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; int j; for (i = 5, j = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_start_none(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i = n; for (; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_start_twice(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0, i = 4; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_step_two(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i += 2) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_step_extra(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++, i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_step_pointer(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++, s++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_step_condition(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i++ < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_body_step(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } if (cond) { i++; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_body_step_before(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { i++; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_body_step_after(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } i++; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_body_pointer(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } s++; } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_guard_steps(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127 || i++ > 9) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_loop_steps(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } for (; i < 9; i++) { } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_do_steps(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } do { i++; } while (i < 9); } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_two(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] == ' ') { ++i; ++i; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_raise(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] == ' ') { i += 2; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_other(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] != ' ') { ++i; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_either(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] == ' ' || i < 9) { ++i; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_after(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } while (i < n && s[i] == ' ') { ++i; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_skip_great(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (i < n && s[i] == 200) { ++i; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_other(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i + 1] == 3) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_great(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == 200) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_either(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == 3 && n > 4 || n > 9) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_choice(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9 ? n : s[i] == 3) { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_else(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == 3) { x = 1; } else { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_macro(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) SKIP; if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_bare(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { continue; if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_switch(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { switch (n) { case 3: continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_literal(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == '\xc8') { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_continue_two_literals(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] == '\xc8' || s[i] == 'a') { continue; } if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_goto(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { goto next; } if (s[i] > 127) { return; } next: ; } for (; i > 0; i--, s++) { x += map[*s]; } }

/* The test does not cover every pass, or every element. */
void bad_read_prefix_test_nested(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { if (s[i] > 127) { return; } } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_else(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { x = 1; } else if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_and(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127 && n > 9) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_and_or(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9 && s[i] > 127 || n == 3) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_while(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { while (n > 9) { if (s[i] > 127) { return; } n--; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_no_return(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { x = 1; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_maybe_return(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { if (n > 9) { return; } } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_break_late(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (n > 9) { i++; break; } if (s[i] > 127) { x = 1; return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_other_element(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[0] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_other_pointer(unsigned char *s, __SIZE_TYPE__ n, unsigned char *q) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (q[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_great(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 128) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_shift(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] >> 7 > 1) { return; } } for (; i > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_test_none(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) {  } for (; i > 0; i--, s++) { x += map[*s]; } }

/* The second loop reads past the prefix. */
void bad_read_prefix_second_other_index(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[s[5]]; } }
void bad_read_prefix_second_next(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[*(s + 1)]; } }
void bad_read_prefix_second_last(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += map[s[i]]; } }
void bad_read_prefix_second_condition_other(unsigned char *s, __SIZE_TYPE__ n, __SIZE_TYPE__ k) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; k > 0; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_condition_either(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0 || n > 9; i--, s++) { x += map[*s]; } }
void bad_read_prefix_second_step_two(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++, s++) { x += map[*s]; } }
void bad_read_prefix_second_step_raise(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s += 2) { x += map[*s]; } }
void bad_read_prefix_second_step_up(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i++, s++) { x += map[*s]; } }
void bad_read_prefix_second_step_missing(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; s++) { x += map[*s]; } }
void bad_read_prefix_second_body_pointer(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { s++; x += map[*s]; } }
void bad_read_prefix_second_body_length(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { i++; x += map[*s]; } }
void bad_read_prefix_second_do(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } do { x += map[*s]; i--; s++; } while (i > 0); }
void bad_read_prefix_after(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += *s; } x += map[*s]; }
void bad_read_prefix_twice(unsigned char *s, __SIZE_TYPE__ n) { int x = 0; __SIZE_TYPE__ i; for (i = 0; i < n; i++) { if (s[i] > 127) { return; } } for (; i > 0; i--, s++) { x += *s; } for (i = n; i > 0; i--, s++) { x += map[*s]; } }

/* A truth value as an index. */
void ok_truth_equal(int x, int y) { int t[2]; t[x == y] = 0; }
void ok_truth_unequal(int x, int y) { int t[2]; t[x != y] = 0; }
void ok_truth_less(int x, int y) { int t[2]; t[x < y] = 0; }
void ok_truth_at_most(int x, int y) { int t[2]; t[x <= y] = 0; }
void ok_truth_greater(int x, int y) { int t[2]; t[x > y] = 0; }
void ok_truth_at_least(int x, int y) { int t[2]; t[x >= y] = 0; }
void ok_truth_and(int x, int y) { int t[2]; t[x && y] = 0; }
void ok_truth_or(int x, int y) { int t[2]; t[x || y] = 0; }
void ok_truth_not(int x, int y) { int t[2]; t[!x] = 0; }
void ok_truth_not_not(int x, int y) { int t[2]; t[!!x] = 0; }
void ok_truth_not_sum(int x, int y) { int t[2]; t[!(x + 5)] = 0; }
void ok_truth_or_mask(int x, int y) { int t[2]; t[x | 4 || y] = 0; }
void ok_truth_nested(int x, int y) { int t[2]; t[(x % 4) == 0 && ((x % 100) != 0 || (x % 400) == 0)] = 0; }
void ok_truth_and_choice(int x, int y) { int t[2]; t[x && (y ? 5 : 6)] = 0; }
void bad_truth_not_sum(int x, int y) { int t[2]; t[!x + 5] = 0; }
void bad_truth_not_product(int x, int y) { int t[2]; t[!x * 5] = 0; }
void bad_truth_not_less_sum(int x, int y) { int t[2]; t[(x < y) + 5] = 0; }
void bad_truth_or_bit(int x, int y) { int t[2]; t[x | y == 3] = 0; }
void bad_truth_or_bit_first(int x, int y) { int t[2]; t[x == 3 | y] = 0; }
void bad_truth_xor_bit(int x, int y) { int t[2]; t[x == 3 ^ y] = 0; }
void bad_truth_choice(int x, int y) { int t[2]; t[x == y ? 5 : 0] = 0; }
void bad_truth_choice_or(int x, int y) { int t[2]; t[x || y ? 5 : 0] = 0; }
void bad_truth_comma(int x, int y) { int t[2]; t[x == y, y] = 0; }
void bad_truth_assign(int x, int y) { int t[2]; t[x = y] = 0; }
void bad_truth_raise(int x, int y) { int t[2]; t[x += y == 3] = 0; }
void bad_truth_shift_assign(int x, int y) { int t[2]; t[x <<= 1] = 0; }
void bad_truth_shift(int x, int y) { int t[2]; t[x << 1] = 0; }
void bad_truth_shift_right(int x, int y) { int t[2]; t[x >> 1] = 0; }
void bad_truth_stepped_or(int x, int y) { int t[2]; t[x++ | y == 3] = 0; }
void bad_truth_macro(int x, int y) { int t[2]; t[x == LOW] = 0; }
void bad_truth_macro_call(int x, int y) { int t[2]; t[IS(x)] = 0; }
void bad_truth_member(int x, int y, struct o *p) { int t[2]; t[p->n] = 0; }
void bad_truth_minus(int x, int y) { int t[2]; t[x == y - 1 ? y : 0] = 0; }
void ok_truth_kept(int x, int y, int *p) { int t[2]; int i = x < y; other(); t[i] = 0; }
void bad_truth_assigned(int x, int y, int *p) { int t[2]; int i = x < y; i = y; t[i] = 0; }
void bad_truth_raised(int x, int y, int *p) { int t[2]; int i = x < y; i += y; t[i] = 0; }
void bad_truth_stepped(int x, int y, int *p) { int t[2]; int i = x < y; i++; t[i] = 0; }
void bad_truth_exposed(int x, int y, int *p) { int t[2]; int i = x < y; p = &i; *p = 50; t[i] = 0; }
void bad_truth_exposed_call(int x, int y, int *p) { int t[2]; int i = x < y; sink(*(p = &i)); p = &i; other(); t[i] = 0; }
void bad_truth_volatile(int x, int y, int *p) { int t[2]; volatile int i = x < y;  t[i] = 0; }
void bad_truth_static(int x, int y, int *p) { int t[2]; static int i; i = x < y; p = &i; other(); t[i] = 0; }
void bad_truth_asm(int x, int y, int *p) { int t[2]; int i = x < y; __asm__("" : "=r"(i)); t[i] = 0; }

/* A position in a string, found under `_Generic` or a cast. */
void ok_found_generic(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void ok_found_cast(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = (char *) find(h, 1); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void ok_found_plain(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = find(h, 1); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void ok_found_call(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { other(); n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_narrowed(const char *h, const char *o) { char b[46]; const char *z; int n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_generic_other(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(h, char *: find(h, 1), default: find(o, 1)); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_generic_plain(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(h, char *: find(h, 1), default: o); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_sum(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = (char *) find(h, 1) - 5; if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_choice(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = o ? find(h, 1) : o; if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_base_changed(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { h = o; n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_base_stepped(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { h++; n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_position_changed(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { z = o; n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_position_stepped(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { z--; n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_base_exposed(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; const char **q = &h; gs = (unsigned char *) q; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { other(); n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_position_exposed(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; const char **q = &z; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { *q = o; n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_base_other(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { n = z - o; if (n < 46) { b[n] = 0; } } }
void bad_found_asm(const char *h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { __asm__("" : "=r"(z)); n = z - h; if (n < 46) { b[n] = 0; } } }
void bad_found_volatile(const char *volatile h, const char *o) { char b[46]; const char *z; __PTRDIFF_TYPE__ n; z = _Generic(0 ? (h) : (void *) 1, const void *: (const char *) (find(h, 1)), default: find(h, 1)); if (z) { n = z - h; if (n < 46) { b[n] = 0; } } }
void ok_length_generic(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = _Generic(h, char *: length(h), default: length(h)); z = find(h, 1); if (z && n < 46) { __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void bad_length_string_changed(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = length(h); z = find(h, 1); if (z && n < 46) { h++; __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void bad_length_changed(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = length(h); z = find(h, 1); if (z && n < 46) { n--; __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void bad_length_volatile(const char *h) { char b[46]; volatile __PTRDIFF_TYPE__ n; const char *z; n = length(h); z = find(h, 1); if (z && n < 46) { __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void ok_length_plain(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = length(h); z = find(h, 1); if (z && n < 46) { __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void bad_length_narrowed(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = (signed char) length(h); z = find(h, 1); if (z && n < 46) { __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }
void bad_length_other(const char *h) { char b[46]; __PTRDIFF_TYPE__ n; const char *z; n = _Generic(h, char *: length(h), default: length(h + 1)); z = find(h, 1); if (z && n < 46) { __PTRDIFF_TYPE__ m = n - (z - h); b[m] = 0; } }

/* SPDX-License-Identifier: Apache-2.0 */
/* Card ARRAY-BOUNDS-INDEX-INVALIDATION, main's later facts: a post-loop bound, */
/* a second `do` pass, a string length, a compared sum, a guard on a constant, */
/* and `quant #depends_on`. One function per line; `bad_*` may leave its array */
/* or read an uninitialized variable, `ok_*` may not. */
int cond(void);
int give(void);
const char *give_text(void);
void other(void);
int pure(int x);
void seti(int *p);
void sets(const char **p);
void sink(int x);
void keep(char *p);
int snprintf(char *b, __SIZE_TYPE__ n, const char *f, ...);
__SIZE_TYPE__ strlen(const char *s);
int strcmp(const char *a, const char *b);
char *strchr(const char *s, int c);
void *memcpy(void *d, const void *s, __SIZE_TYPE__ n);
const char *find(const char *s);
int small(void);
int fill(int *out);
int g;
const char *gs;
struct o { int n; };

/* The bound after a `for`. */
void bad_post_alias(void) { char a[11]; int i; int *p = &i; for (i = 0; i < 10; i++) { *p = 50; } a[i] = 0; }
void bad_post_call(void) { char a[11]; int i; seti(&i); for (i = 0; i < 10; i++) { other(); } a[i] = 0; }
void bad_post_condition_call(void) { char a[11]; int i; seti(&i); for (i = 0; i < 10 && cond(); i++) { } a[i] = 0; }
void bad_post_global(void) { char a[11]; for (g = 0; g < 10; g++) { other(); } a[g] = 0; }
void bad_post_static(void) { char a[11]; static int i; for (i = 0; i < 10; i++) { bad_post_static(); } a[i] = 0; }
void bad_post_volatile(void) { char a[11]; volatile int i; for (i = 0; i < 10; i++) { } a[i] = 0; }
void bad_post_condition_writes(void) { char a[11]; int i; for (i = 0; i < 10 && pure(i = 50); i++) { } a[i] = 0; }
void bad_post_condition_steps(void) { char a[11]; int i; for (i = 0; i < 10 && i++ < 90; i++) { } a[i] = 0; }
void bad_post_body_writes(void) { char a[11]; int i; for (i = 0; i < 10; i++) { i += 5; } a[i] = 0; }
void bad_post_goto_in(void) { char a[11]; int i = 50; if (cond()) goto in; for (i = 0; i < 10; i++) { in: other(); } a[i] = 0; }
void bad_post_case_in(int k) { char a[11]; int i = 50; switch (k) { case 1: for (i = 0; i < 10; i++) { case 2: other(); } } a[i] = 0; }
void bad_post_asm(void) { char a[11]; int i; for (i = 0; i < 10; i++) { __asm__("" : "=r"(i)); } a[i] = 0; }
void bad_post_signed_wrap(void) { char a[200]; signed char i; for (i = 120; i <= 127 && cond(); i++) { } a[i] = 0; }
void bad_post_unsigned_wrap(void) { char a[200]; unsigned char i; for (i = 100; i <= 255 && cond(); i++) { } a[i - 100] = 0; }
void bad_post_bound_changes(int n) { char a[11]; int i; n = 10; for (i = 0; i < n; i++) { n = 50; } a[i] = 0; }
void bad_post_one_past(void) { char a[10]; int i; for (i = 0; i < 10; i++) { } a[i] = 0; }
void bad_post_start(int n) { char a[11]; int i; for (i = n; i < 10; i++) { } a[i] = 0; }
void bad_post_later_call(void) { char a[11]; int i; seti(&i); for (i = 0; i < 10; i++) { } other(); a[i] = 0; }
void ok_post(void) { char a[11]; int i; for (i = 0; i < 10; i++) { } a[i] = 0; }
void ok_post_call(void) { char a[11]; int i; for (i = 0; i < 10; i++) { other(); if (cond()) { break; } } a[i] = 0; }
void ok_post_switch(int k) { char a[11]; int i; for (i = 0; i < 10; i++) { switch (k) { case 1: other(); break; default: break; } } a[i] = 0; }
void ok_post_narrow(void) { char a[11]; unsigned char i; for (i = 0; i < 10; i++) { } a[i] = 0; }
void ok_post_exposed_no_event(void) { char a[11]; int i; seti(&i); for (i = 0; i < 10; i++) { } a[i] = 0; }

/* The second pass of a `do`. */
void bad_do_alias(void) { char a[10]; int i = 0; int *p = &i; do { a[i] = 0; if (i >= 9) { return; } i++; *p = 50; } while (cond()); }
void bad_do_call(void) { char a[10]; int i; seti(&i); i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; other(); } while (1); }
void bad_do_condition_call(void) { char a[10]; int i; seti(&i); i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; } while (cond()); }
void bad_do_global(void) { char a[10]; g = 0; do { a[g] = 0; if (g >= 9) { return; } g++; } while (cond()); }
void bad_do_static(void) { char a[10]; static int i; i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; bad_do_static(); } while (cond()); }
void bad_do_volatile(void) { char a[10]; volatile int i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; } while (cond()); }
void bad_do_condition_writes(void) { char a[10]; int i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; } while ((i = give())); }
void bad_do_condition_steps(void) { char a[10]; int i = 0; do { a[i] = 0; if (i >= 9) { return; } } while ((i += 5) < 100); }
void bad_do_continue(void) { char a[10]; int i = 0; do { a[i] = 0; if (cond()) { i = 50; continue; } if (i >= 9) { return; } i++; } while (cond()); }
void bad_do_first(void) { char a[10]; int i = 50; do { a[i] = 0; i = 3; } while (cond()); }
void bad_do_wrap(void) { char a[100]; signed char i = 0; do { a[i] = 0; i += 90; if (i > 99) { return; } } while (cond()); }
void bad_do_goto_in(void) { char a[10]; int i = 0; if (cond()) { i = 50; goto in; } do { in: a[i] = 0; if (i >= 9) { return; } i++; } while (cond()); }
void bad_do_inner(void) { char a[10]; int i = 0; int j; do { for (j = 0; j < 3; j++) { a[i] = 0; i++; } if (i >= 9) { return; } } while (cond()); }
void bad_do_late(void) { char a[10]; int i = 0; do { if (i >= 9) { return; } i++; a[i + 1] = 0; } while (cond()); }
void ok_do_return(void) { char a[10]; int i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; } while (cond()); }
void ok_do_continue(void) { char a[10]; int i = 0; do { a[i] = 0; if (i >= 9) { return; } i++; if (cond()) { continue; } other(); } while (cond()); }
void ok_do_condition_step(void) { char a[10]; int i = 0; do { a[i] = 0; if (i >= 9) { return; } } while (i++ < 90); }

/* The length of a formatted buffer. */
void bad_nul_alias_store(const char *s, int n) { char a[8]; char b[64]; char *p = b; snprintf(b, 8, "%s", s); p[n] = 'x'; a[strlen(b)] = 0; }
void bad_nul_alias_call(const char *s) { char a[8]; char b[64]; keep(b); snprintf(b, 8, "%s", s); other(); a[strlen(b)] = 0; }
void bad_nul_address_call(const char *s) { char a[8]; char b[64]; keep(&b[1]); snprintf(b, 8, "%s", s); other(); a[strlen(b)] = 0; }
void bad_nul_call(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); keep(b); a[strlen(b)] = 0; }
void bad_nul_copy(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); memcpy(b, s, 60); a[strlen(b)] = 0; }
void bad_nul_store(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); b[n] = 'x'; a[strlen(b)] = 0; }
void bad_nul_star(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); *(b + strlen(b)) = 'x'; a[strlen(b)] = 0; }
void bad_nul_compound(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); b[n] += 1; a[strlen(b)] = 0; }
void bad_nul_increment(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); b[n]++; a[strlen(b)] = 0; }
void bad_nul_swapped(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); n[b] = 'x'; a[strlen(b)] = 0; }
void bad_nul_interior(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); *strchr(b, 0) = 'x'; a[strlen(b)] = 0; }
void bad_nul_interior_kept(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); char *q = strchr(b, 0); *q = 'x'; a[strlen(b)] = 0; }
void bad_nul_pointer(const char *s) { char a[8]; char b[64]; char *q = b; snprintf(b, 8, "%s", s); snprintf(q, 64, "%s", s); a[strlen(b)] = 0; }
void bad_nul_second_write(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); snprintf(b, 64, "%s", s); a[strlen(b)] = 0; }
void bad_nul_parameter(const char *s, char b[4]) { char a[4]; snprintf(b, sizeof(b), "%s", s); a[strlen(b)] = 0; }
void bad_nul_size(const char *s) { char a[4]; char b[64]; snprintf(b, 8, "%s", s);  a[strlen(b)] = 0; }
void bad_nul_zero(const char *s) { char a[8]; char b[64]; snprintf(b, 0, "%s", s); a[strlen(b)] = 0; }
void bad_nul_variable_size(const char *s, int n) { char a[8]; char b[64]; snprintf(b, n, "%s", s); a[strlen(b)] = 0; }
void bad_nul_branch(const char *s) { char a[8]; char b[64]; if (cond()) { snprintf(b, 8, "%s", s); } a[strlen(b)] = 0; }
void bad_nul_loop(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); while (cond()) { a[strlen(b)] = 0; b[n] = 'x'; } }
void bad_nul_label(const char *s, int n) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); again: a[strlen(b)] = 0; b[n] = 'x'; if (cond()) goto again; }
void bad_nul_asm(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); __asm__("" : "=m"(b)); a[strlen(b)] = 0; }
void bad_nul_format_stores(const char *s) { char a[8]; char b[64]; char c[8]; snprintf(b, 8, "%s", s); snprintf(c, 8, "x%hhn", b); a[strlen(b)] = 0; }
void bad_nul_format_unknown(const char *s, const char *fmt) { char a[8]; char b[64]; char c[8]; snprintf(b, 8, "%s", s); snprintf(c, 8, fmt, b); a[strlen(b)] = 0; }
void bad_nul_unsequenced(const char *s) { char a[8]; char b[64]; a[strlen(b)] = (char) snprintf(b, 2, "%s", s); }
void bad_nul_volatile(const char *s) { char a[8]; volatile char b[64]; snprintf((char *) b, 8, "%s", s); a[strlen((char *) b)] = 0; }
void bad_nul_kept_length(const char *s) { char a[8]; char b[64]; int n; snprintf(b, 8, "%s", s); n = strlen(b); seti(&n); a[n] = 0; }
void ok_nul(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s);  a[strlen(b)] = 0; }
void ok_nul_kept(const char *s) { char a[8]; char b[64]; __SIZE_TYPE__ n; snprintf(b, 8, "%s", s); n = strlen(b); other(); a[n] = 0; }
void ok_nul_reader(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); if (strcmp(b, s) == 0) { return; } a[strlen(b)] = 0; }
void ok_nul_local_call(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s); other(); a[strlen(b)] = 0; }
void ok_nul_handed_later(const char *s) { char a[8]; char b[64]; snprintf(b, 8, "%s", s);  a[strlen(b)] = 0; keep(b); }
void ok_nul_format_source(const char *s) { char a[8]; char b[64]; char c[8]; snprintf(b, 8, "%s", s); snprintf(c, 8, "%s", b); a[strlen(b)] = 0; }

/* A compared sum. */
void bad_sum_unsigned(unsigned int n) { char a[10]; if (n + 1 < 10) { a[n] = 0; } }
void bad_sum_size(__SIZE_TYPE__ n) { char a[10]; if (n + 1 < 10) { a[n] = 0; } }
void bad_sum_negative(int i) { char a[10]; if (i + 1 < 10) { a[i] = 0; } }
void bad_sum_sizeof(int i) { char a[10]; if (i + 1 < sizeof(a)) { a[i] = 0; } }
void bad_sum_narrowed(int i) { char a[10]; if (i >= 0 && (signed char) (i + 1) < 10) { a[i] = 0; } }
void bad_sum_inner_cast(int i) { char a[10]; if (i >= 0 && (signed char) i + 1 < 10) { a[i] = 0; } }
void bad_sum_unsigned_cast(unsigned int n) { char a[10]; if ((int) (n + 5) < 10) { a[n] = 0; } }
void bad_sum_unsigned_operand(unsigned int n) { char a[10]; if ((int) n + 5 < 10) { a[n] = 0; } }
void bad_sum_off_by_one(int i) { char a[10]; if (i >= 0 && i + 1 < 12) { a[i] = 0; } }
void bad_sum_le(int i) { char a[10]; if (i >= 0 && i + 1 <= 11) { a[i] = 0; } }
void bad_sum_false_edge(int i) { char a[10]; if (i >= 0 && i + 1 < 10) { return; } a[i] = 0; }
void bad_sum_call(int i) { char a[10]; seti(&i); if (i >= 0 && i + 1 < 10) { other(); a[i] = 0; } }
void bad_sum_volatile(volatile int i) { char a[10]; if (i >= 0 && i + 1 < 10) { a[i] = 0; } }
void bad_sum_effect(int i) { char a[10]; if (i >= 0 && i++ + 1 < 10) { a[i + 1] = 0; } }
void ok_sum(int i) { char a[10]; if (i >= 0 && i + 1 < 10) { a[i + 1] = 0; } }
void ok_sum_swapped(int i) { char a[10]; if (i >= 0 && 1 + i < 10) { a[i] = 0; } }
void ok_sum_promoted(unsigned char c) { char a[10]; if (c + 1 < 10) { a[c] = 0; } }
void ok_sum_flipped(int i) { char a[10]; if (i >= 0 && 10 > i + 1) { a[i] = 0; } }

/* Constants, masks and positive bounds that decide an initialization. */
void bad_init_unsigned_constant(void) { int x; unsigned int k = 5; if (fill(&x) > k) { sink(x); } }
void bad_init_constant_changed(void) { int x; int k = 5; seti(&k); if (fill(&x) == k) { sink(x); } }
void bad_init_mask_other(int n) { int x; if (n & 4) { x = 1; } if (n & 6) { sink(x); } }
void bad_init_mask_changed(int n) { int x; if (n & 4) { x = 1; } n = give(); if (n & 4) { sink(x); } }
void bad_init_mask_exposed(int n) { int x; if (n & 4) { x = 1; } seti(&n); if (n & 4) { sink(x); } }
void bad_init_guard_cast(int n) { int x; if ((signed char) n > 0) { x = 1; } if (n > 0) { sink(x); } }
void bad_init_truth_cast(int n) { int x; if ((signed char) n) { x = 1; } if (n) { sink(x); } }
void bad_init_mask_cast(int n) { int x; if ((signed char) n & 256) { x = 1; } if (n & 256) { sink(x); } }
void bad_init_positive(int n, int i) { int x; if (n > 0) { x = 1; } if (i < n) { sink(x); } }
void bad_init_positive_cast(int n, int i) { int x; if (n > 0) { x = 1; } if (i >= 0 && i < (signed char) n) { sink(x); } }
void bad_init_positive_effect(int n, int i) { int x; if (n > 0) { x = 1; } if (i >= 0 && i < n++) { sink(x); } }
void bad_init_flag_wrap(void) { int x; signed char f; if (cond()) { f = 256; } else { f = 0; x = 1; } if (!f) { sink(x); } }
void bad_init_flag_label(void) { int x; int f = 0; again: if (cond()) { f = 1; x = 1; } if (f) { sink(x); } f = 1; if (cond()) goto again; }
void bad_init_flag_unknown(void) { int x; int f; if (cond()) { f = give(); } else { f = 0; x = 1; } if (!f) { sink(x); } }
void bad_init_bool_mask(int n) { int x; if (n & 1) { x = 1; } if ((_Bool) n & 1) { sink(x); } }
void bad_init_positive_unsigned(int n) { int x; if (n > 0) { x = 1; } if ((unsigned int) n > 0) { sink(x); } }
void bad_init_unsigned_literal(void) { int x; if (fill(&x) > 5u) { sink(x); } }
void bad_init_unsigned_result(void) { int x; unsigned int r = fill(&x); if (r > 5) { sink(x); } }
void bad_init_narrow_result(void) { int x; unsigned char r = fill(&x); if (r > 5) { sink(x); } }
void ok_init_long_result(void) { int x; __INT64_TYPE__ r = fill(&x); if (r != -1) { sink(x); } }
void bad_init_flag_status(int k) { int x; int f; if (k) { f = fill(&x); } else { f = 1; x = 1; } if (f) { sink(x); } }
void ok_init_flag_status(int k) { int x; int f; if (k) { f = fill(&x); } else { f = 0; x = 1; } if (!f) { sink(x); } }
void ok_init_flag(void) { int x; int f = 0; if (cond()) { f = 1; x = 1; } if (f) { sink(x); } }
void ok_init_mask_unsigned(int n) { int x; if (n & 4u) { x = 1; } if (n & 4u) { sink(x); } }
void ok_init_constant(void) { int x; int k = 5; if (fill(&x) == k) { sink(x); } }
void ok_init_mask(int n) { int x; if (n & 4) { x = 1; } if (n & 4) { sink(x); } }
void ok_init_positive(int n, int i) { int x; if (n > 0) { x = 1; } if (i >= 0 && i < n) { sink(x); } }

/* A declared result. */
void bad_ret_parameter(int (*small)(void)) { char a[7]; a[small()] = 0; }
void bad_ret_pointer(int (*p)(void)) { char a[7]; p = p ? p : small; a[p()] = 0; }
void bad_ret_size(void) { char a[6]; a[small()] = 0; }
void bad_ret_exposed(void) { char a[7]; int i = small(); seti(&i); a[i] = 0; }
void ok_ret(void) { char a[7]; a[small()] = 0; }
void ok_ret_kept(void) { char a[7]; int i = small(); other(); a[i] = 0; }
void bad_find_unguarded(const char *h) { char a[10]; const char *z = find(h);  { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } }
void bad_find_base_moved(const char *h) { char a[10]; const char *z = find(h); if (z) { h += 5; { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_result_moved(const char *h) { char a[10]; const char *z = find(h); if (z) { z -= 5; { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_loop(const char *h) { char a[10]; const char *z = find(h); if (z) { while (cond()) { { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } h += 5; } } }
void bad_find_label(const char *h) { char a[10]; const char *z = find(h); if (z) { again: { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } h += 5; if (cond()) goto again; } }
void bad_find_exposed(const char *h) { char a[10]; const char *z = find(h); sets(&h); z = find(h); if (z) { other(); { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_result_exposed(const char *h) { char a[10]; const char *z = find(h); sets(&z); z = find(h); if (z) { other(); { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_exposed_store(const char *h, const char **q) { char a[10]; const char *z = find(h); q = &h; z = find(h); if (z) { *q = give_text(); { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_global(void) { char a[10]; const char *z = find(gs); if (z) { other(); { __PTRDIFF_TYPE__ d = z - gs; if (d < 10) { a[d] = 0; } } } }
void bad_find_volatile(const char *volatile h) { char a[10]; const char *z = find(h); if (z) { { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_between(const char *h) { char a[10]; const char *z; sets(&h); z = find(h); other(); if (z) { { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void bad_find_truncated(const char *h) { char a[10]; const char *z = find(h); if (z) { if ((int) (__INTPTR_TYPE__) z - (int) (__INTPTR_TYPE__) h < 10) { a[(int) (__INTPTR_TYPE__) z - (int) (__INTPTR_TYPE__) h] = 0; } } }
void bad_find_truncated_kept(const char *h) { char a[10]; const char *z = find(h); if (z) { int d = (int) (__INTPTR_TYPE__) z - (int) (__INTPTR_TYPE__) h; if (d < 10) { a[d] = 0; } } }
void bad_find_int_variable(const char *h) { char a[10]; const char *z = find(h); if (z) { __PTRDIFF_TYPE__ w = z - h; int d = (int) w; if (d < 10) { a[d] = 0; } } }
void bad_find_reversed(const char *h) { char a[10]; const char *z = find(h); if (z) { { __PTRDIFF_TYPE__ d = h - z; if (d < 10) { a[d] = 0; } } } }
void bad_find_narrowed(const char *h) { char a[10]; const char *z = find(h); if (z) { signed char d = z - h; if (d < 10) { a[d] = 0; } } }
void ok_find(const char *h) { char a[10]; const char *z = find(h); if (z) { { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void ok_find_call(const char *h) { char a[10]; const char *z = find(h); if (z) { other(); { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } } }
void open_find_in_int(const char *h) { char a[10]; const char *z = find(h); if (z) { int d = (int) (z - h); if (d < 10) { a[d] = 0; } } }

/* A fact its callers establish. `call_*` holds the only call of its consumer. */
static void ok_dep(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_ok_dep(const char *h) { const char *z = find(h); if (z) { ok_dep(h, z); } }
static void ok_dep_call(const char *base, const char *zone) { char a[10]; other(); { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_ok_dep_call(const char *h) { const char *z = find(h); if (z) { ok_dep_call(h, z); } }
static void bad_dep_zone_assigned(const char *base, const char *zone) { char a[10]; zone = give_text(); { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_zone_assigned(const char *h) { const char *z = find(h); if (z) { bad_dep_zone_assigned(h, z); } }
static void bad_dep_base_moved(const char *base, const char *zone) { char a[10]; base += 5; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_base_moved(const char *h) { const char *z = find(h); if (z) { bad_dep_base_moved(h, z); } }
static void bad_dep_exposed_call(const char *base, const char *zone) { char a[10]; sets(&base); other(); { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_exposed_call(const char *h) { const char *z = find(h); if (z) { bad_dep_exposed_call(h, z); } }
static void bad_dep_exposed_store(const char *base, const char *zone) { char a[10]; const char **q = &base; *q = give_text(); { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_exposed_store(const char *h) { const char *z = find(h); if (z) { bad_dep_exposed_store(h, z); } }
static void bad_dep_loop(const char *base, const char *zone) { char a[10]; while (cond()) { { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } base += 5; } }
void call_bad_dep_loop(const char *h) { const char *z = find(h); if (z) { bad_dep_loop(h, z); } }
static void bad_dep_label(const char *base, const char *zone) { char a[10]; again: { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } base += 5; if (cond()) goto again; }
void call_bad_dep_label(const char *h) { const char *z = find(h); if (z) { bad_dep_label(h, z); } }
static void bad_dep_caller_moved(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_moved(const char *h) { const char *z = find(h); if (z) { h += 5; bad_dep_caller_moved(h, z); } }
static void bad_dep_caller_result_moved(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_result_moved(const char *h) { const char *z = find(h); if (z) { z -= 5; bad_dep_caller_result_moved(h, z); } }
static void bad_dep_caller_result_steps(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_result_steps(const char *h) { const char *z = find(h); if (z) { z--; bad_dep_caller_result_steps(h, z); } }
static void bad_dep_caller_exposed(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_exposed(const char *h) { const char *z; sets(&h); z = find(h); if (z) { other(); bad_dep_caller_exposed(h, z); } }
static void bad_dep_caller_result_exposed(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_result_exposed(const char *h) { const char *z; sets(&z); z = find(h); if (z) { other(); bad_dep_caller_result_exposed(h, z); } }
static void bad_dep_caller_global(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_global(const char *h) { gs = find(h); if (gs) { other(); bad_dep_caller_global(h, gs); } }
static void bad_dep_caller_reused(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_reused(const char *h) { const char *z = h; h = find(h); if (h) { h = find(h); if (h) { bad_dep_caller_reused(h, z); } } }
static void bad_dep_caller_same(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_same(const char *h) { h = find(h); if (h) { bad_dep_caller_same(h + 5, h); } }
static void bad_dep_caller_skipped(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_skipped(const char *h) { const char *z = give_text(); if (cond() && (z = find(h))) { other(); } if (z) { bad_dep_caller_skipped(h, z); } }
static void bad_dep_caller_ternary(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_ternary(const char *h) { const char *z = give_text(); cond() ? (z = find(h)) : 0; if (z) { bad_dep_caller_ternary(h, z); } }
static void bad_dep_caller_or(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_or(const char *h) { const char *z = find(h); if (z || cond()) { bad_dep_caller_or(h, z); } }
static void bad_dep_caller_loop(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_loop(const char *h) { const char *z; for (z = find(h); cond(); other()) { if (z) { bad_dep_caller_loop(h, z); } z = give_text(); } }
static void bad_dep_caller_loop_base(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_loop_base(const char *h) { const char *z = find(h); if (z) { while (cond()) { bad_dep_caller_loop_base(h, z); h += 5; } } }
static void bad_dep_caller_label(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_label(const char *h) { const char *z = give_text(); if (cond()) goto in; z = find(h); if (z) { in: bad_dep_caller_label(h, z); } }
static void bad_dep_caller_after_return(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_after_return(const char *h) { const char *z = give_text(); if (cond()) goto in; return; in: bad_dep_caller_after_return(h, z); }
static void bad_dep_caller_switch(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_switch(const char *h) { const char *z = give_text(); switch (give()) { case 1: z = find(h); if (!z) { return; } case 2: bad_dep_caller_switch(h, z); } }
static void bad_dep_caller_address(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_caller_address(const char *h) { const char *z = find((const char *) &h); if (z) { bad_dep_caller_address(h, z); } }
static void bad_dep_table(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } } void (*const table_of_bad_dep_table[])(const char *, const char *) = { bad_dep_table };
void call_bad_dep_table(const char *h) { const char *z = find(h); if (z) { bad_dep_table(h, z); } }
static void bad_dep_function_pointer(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_function_pointer(const char *h) { const char *z = find(h); if (z) { bad_dep_function_pointer(h, z); } { void (*p)(const char *, const char *) = bad_dep_function_pointer; p(h + 5, h); } }
static void bad_dep_function_passed(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_bad_dep_function_passed(const char *h) { const char *z = find(h); if (z) { bad_dep_function_passed(h, z); } keep((char *) bad_dep_function_passed); }
static void ok_dep_caller_early(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_ok_dep_caller_early(const char *h) { const char *z = find(h); if (!z) { return; } other(); ok_dep_caller_early(h, z); }
static void ok_dep_caller_stores(const char *base, const char *zone) { char a[10]; { __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } } }
void call_ok_dep_caller_stores(const char *h, int *q) { const char *z = find(h); if (z) { *q = 3; ok_dep_caller_stores(h, z); } }
static void open_dep_in_int(const char *base, const char *zone) { char a[10]; int d = (int) (zone - base); if (d < 10) { a[d] = 0; } }
void call_open_dep_in_int(const char *h) { const char *z = find(h); if (z) { open_dep_in_int(h, z); } }

/* SPDX-License-Identifier: Apache-2.0 */
/* Card ARRAY-BOUNDS-INDEX-INVALIDATION, third step: the bound of `*p` and */
/* `a[i]`, the range of an element's type, a mask, shift or remainder by a */
/* changed variable, a `quant #via` bound, and a call status kept under a */
/* guard. One function per line; `bad_*` may leave its array or read an */
/* uninitialized variable, `ok_*` may not. */
typedef int jmp_buf[64];
typedef volatile unsigned char port;
struct o { int n; };
struct w { unsigned char b[4]; int n; };
int setjmp(jmp_buf env);
int cond(void);
void other(void);
void sink(int x);
void seti(int *p);
void setb(unsigned char *p);
void keep(unsigned char **p);
int decode(unsigned char *dst, __SIZE_TYPE__ n, int *used);
int own_decode(unsigned char *dst, __SIZE_TYPE__ n, int *used) { *used = 90; return 0; }
int g;
unsigned char *gs;
jmp_buf env;
static signed char s8[4];
static volatile unsigned char reg[4];
#define BUMP(x) ((x)++)
#define FILL(p) (*(p) = 200)
#define AT j
#define NEXT (s++)

/* A bound of `*s` (deref). */
void ok_element_deref(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; }  t[*s] = 0; }
void ok_element_deref_local(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } k = 200; t[*s] = 0; }
void ok_element_deref_loop(unsigned char *s) { char t[128]; while (cond()) { if (*s > 127) { continue; } t[*s] = 0; } }
void bad_element_deref_call(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } other(); t[*s] = 0; }
void bad_element_deref_store(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } *s = 200; t[*s] = 0; }
void bad_element_deref_store_first(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } s[0] = 200; t[*s] = 0; }
void bad_element_deref_or(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } *s |= 128; t[*s] = 0; }
void bad_element_deref_step(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } (*s)++; t[*s] = 0; }
void bad_element_deref_prefix(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } ++*s; t[*s] = 0; }
void bad_element_deref_macro(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } FILL(s); t[*s] = 0; }
void bad_element_deref_alias(unsigned char *s) { char t[128]; int k; unsigned char *q = s; if (*s > 127) { return; } *q = 200; t[*s] = 0; }
void bad_element_deref_alias_index(unsigned char *s) { char t[128]; int k; k = 0; unsigned char *q = s; if (*s > 127) { return; } q[k] = 200; t[*s] = 0; }
void bad_element_deref_member(unsigned char *s, struct o *p) { char t[128]; int k; if (*s > 127) { return; } p->n = 200; t[*s] = 0; }
void bad_element_deref_asm(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } __asm__("" : : : "memory"); t[*s] = 0; }
void bad_element_deref_setjmp(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } setjmp(env); t[*s] = 0; }
void bad_element_deref_atomic(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } __atomic_store_n(&*s, 200, 5); t[*s] = 0; }
void bad_element_deref_branch(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } if (cond()) { *s = 200; } t[*s] = 0; }
void bad_element_deref_choice(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } k = 1 ? (*s = 200) : 0; t[*s] = 0; }
void bad_element_deref_comma(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } k = 1, *s = 200; t[*s] = 0; }
void bad_element_deref_loop_store(unsigned char *s) { char t[128]; if (*s > 127) { return; } while (cond()) { t[*s] = 0; *s = 200; } }
void bad_element_deref_for_step(unsigned char *s) { char t[128]; if (*s > 127) { return; } for (; 1; *s = 200) { t[*s] = 0; } }
void bad_element_deref_do(unsigned char *s) { char t[128]; if (*s > 127) { return; } do { t[*s] = 0; other();  } while (1); }
void bad_element_deref_goto(unsigned char *s) { char t[128]; if (*s > 127) { return; } again: t[*s] = 0; *s = 200; goto again; }
void bad_element_deref_goto_in(unsigned char *s) { char t[128]; if (cond()) { goto in; } if (*s > 127) { return; } in: t[*s] = 0; }
void bad_element_deref_case(unsigned char *s, int c) { char t[128]; switch (c) { case 1: if (*s > 127) { break; } case 2: t[*s] = 0; } }
void bad_element_deref_joined(unsigned char *s) { char t[128]; if (cond()) { if (*s > 127) { return; } } t[*s] = 0; }
void bad_element_deref_and(unsigned char *s) { char t[128]; if (*s < 128 && (*s = 200)) { t[*s] = 0; } }
void bad_element_deref_moved(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } s++; t[*s] = 0; }
void bad_element_deref_moved_far(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } s += 2; t[*s] = 0; }
void bad_element_deref_assigned(unsigned char *s, unsigned char *q) { char t[128]; int k; if (*s > 127) { return; } s = q; t[*s] = 0; }
void bad_element_deref_moved_store(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } *s++ = 0; t[*s] = 0; }
void bad_element_deref_moved_read(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } k = *s++; t[*s] = 0; }
void bad_element_deref_moved_macro(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } NEXT; t[*s] = 0; }
void bad_element_deref_moved_choice(unsigned char *s) { char t[128]; int k; if (*s > 127) { return; } k && s++; t[*s] = 0; }
void bad_element_deref_moved_alias(unsigned char *s) { char t[128]; int k; unsigned char **q = &s; if (*s > 127) { return; } *q = s + 1; t[*s] = 0; }
void bad_element_deref_moved_loop(unsigned char *s) { char t[128]; if (*s > 127) { return; } while (cond()) { t[*s] = 0; s++; } }
void bad_element_deref_moved_for(unsigned char *s) { char t[128]; if (*s > 127) { return; } for (; cond(); s++) { t[*s] = 0; } }
void bad_element_deref_named(unsigned char *s) { char t[128]; int k; unsigned char c; s = &c; c = 0; if (*s > 127) { return; } c = 200; t[*s] = 0; }
void bad_element_deref_named_step(unsigned char *s) { char t[128]; int k; unsigned char c; s = &c; c = 127; if (*s > 127) { return; } c++; t[*s] = 0; }
void bad_element_deref_part(unsigned char *s) { char t[128]; int k; struct w v; s = (unsigned char *) &v.n; v.n = 0; if (*s > 127) { return; } v.n = -1; t[*s] = 0; }
void bad_element_deref_part_element(unsigned char *s) { char t[128]; int k; struct w v; s = (unsigned char *) v.b; v.b[0] = 0; if (*s > 127) { return; } v.b[0] = 200; t[*s] = 0; }
void bad_element_deref_volatile(volatile unsigned char *s) { char t[128]; if (*s > 127) { return; } t[*s] = 0; }
void bad_element_deref_volatile_after(unsigned char *q) { char t[128]; unsigned char volatile *s = q; if (*s > 127) { return; } t[*s] = 0; }
void bad_element_deref_shadow(unsigned char *s, unsigned char *q) { char t[128]; if (*s > 127) { return; } { unsigned char *s = q; t[*s] = 0; } }
void bad_element_deref_shadow_out(unsigned char *s, unsigned char *q) { char t[128]; { unsigned char *s = q; if (*s > 127) { goto out; } } t[*s] = 0; out:; }
void bad_element_deref_escaped(unsigned char *s) { char t[128]; int k; keep((unsigned char **) &s); if (*s > 127) { return; } other(); t[*s] = 0; }

/* A bound of `s[i]` (sub). */
void ok_element_sub(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; }  t[s[i]] = 0; }
void ok_element_sub_local(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } k = 200; t[s[i]] = 0; }
void ok_element_sub_loop(unsigned char *s, int i) { char t[128]; while (cond()) { if (s[i] > 127) { continue; } t[s[i]] = 0; } }
void bad_element_sub_call(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } other(); t[s[i]] = 0; }
void bad_element_sub_store(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } s[i] = 200; t[s[i]] = 0; }
void bad_element_sub_store_first(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } s[0] = 200; t[s[i]] = 0; }
void bad_element_sub_or(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } s[i] |= 128; t[s[i]] = 0; }
void bad_element_sub_step(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } (s[i])++; t[s[i]] = 0; }
void bad_element_sub_prefix(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } ++s[i]; t[s[i]] = 0; }
void bad_element_sub_macro(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } FILL(s); t[s[i]] = 0; }
void bad_element_sub_alias(unsigned char *s, int i) { char t[128]; int k; unsigned char *q = s; if (s[i] > 127) { return; } *q = 200; t[s[i]] = 0; }
void bad_element_sub_alias_index(unsigned char *s, int i) { char t[128]; int k; k = 0; unsigned char *q = s; if (s[i] > 127) { return; } q[k] = 200; t[s[i]] = 0; }
void bad_element_sub_member(unsigned char *s, int i, struct o *p) { char t[128]; int k; if (s[i] > 127) { return; } p->n = 200; t[s[i]] = 0; }
void bad_element_sub_asm(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } __asm__("" : : : "memory"); t[s[i]] = 0; }
void bad_element_sub_setjmp(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } setjmp(env); t[s[i]] = 0; }
void bad_element_sub_atomic(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } __atomic_store_n(&s[i], 200, 5); t[s[i]] = 0; }
void bad_element_sub_branch(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } if (cond()) { s[i] = 200; } t[s[i]] = 0; }
void bad_element_sub_choice(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } k = 1 ? (s[i] = 200) : 0; t[s[i]] = 0; }
void bad_element_sub_comma(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } k = 1, s[i] = 200; t[s[i]] = 0; }
void bad_element_sub_loop_store(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } while (cond()) { t[s[i]] = 0; s[i] = 200; } }
void bad_element_sub_for_step(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } for (; 1; s[i] = 200) { t[s[i]] = 0; } }
void bad_element_sub_do(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } do { t[s[i]] = 0; other();  } while (1); }
void bad_element_sub_goto(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } again: t[s[i]] = 0; s[i] = 200; goto again; }
void bad_element_sub_goto_in(unsigned char *s, int i) { char t[128]; if (cond()) { goto in; } if (s[i] > 127) { return; } in: t[s[i]] = 0; }
void bad_element_sub_case(unsigned char *s, int i, int c) { char t[128]; switch (c) { case 1: if (s[i] > 127) { break; } case 2: t[s[i]] = 0; } }
void bad_element_sub_joined(unsigned char *s, int i) { char t[128]; if (cond()) { if (s[i] > 127) { return; } } t[s[i]] = 0; }
void bad_element_sub_and(unsigned char *s, int i) { char t[128]; if (s[i] < 128 && (s[i] = 200)) { t[s[i]] = 0; } }
void bad_element_sub_moved(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } s++; t[s[i]] = 0; }
void bad_element_sub_moved_far(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } s += 2; t[s[i]] = 0; }
void bad_element_sub_assigned(unsigned char *s, int i, unsigned char *q) { char t[128]; int k; if (s[i] > 127) { return; } s = q; t[s[i]] = 0; }
void bad_element_sub_moved_store(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } *s++ = 0; t[s[i]] = 0; }
void bad_element_sub_moved_read(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } k = *s++; t[s[i]] = 0; }
void bad_element_sub_moved_macro(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } NEXT; t[s[i]] = 0; }
void bad_element_sub_moved_choice(unsigned char *s, int i) { char t[128]; int k; if (s[i] > 127) { return; } k && s++; t[s[i]] = 0; }
void bad_element_sub_moved_alias(unsigned char *s, int i) { char t[128]; int k; unsigned char **q = &s; if (s[i] > 127) { return; } *q = s + 1; t[s[i]] = 0; }
void bad_element_sub_moved_loop(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } while (cond()) { t[s[i]] = 0; s++; } }
void bad_element_sub_moved_for(unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } for (; cond(); s++) { t[s[i]] = 0; } }
void bad_element_sub_named(unsigned char *s, int i) { char t[128]; int k; unsigned char c; s = &c; c = 0; if (s[i] > 127) { return; } c = 200; t[s[i]] = 0; }
void bad_element_sub_named_step(unsigned char *s, int i) { char t[128]; int k; unsigned char c; s = &c; c = 127; if (s[i] > 127) { return; } c++; t[s[i]] = 0; }
void bad_element_sub_part(unsigned char *s, int i) { char t[128]; int k; struct w v; s = (unsigned char *) &v.n; v.n = 0; if (s[i] > 127) { return; } v.n = -1; t[s[i]] = 0; }
void bad_element_sub_part_element(unsigned char *s, int i) { char t[128]; int k; struct w v; s = (unsigned char *) v.b; v.b[0] = 0; if (s[i] > 127) { return; } v.b[0] = 200; t[s[i]] = 0; }
void bad_element_sub_volatile(volatile unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } t[s[i]] = 0; }
void bad_element_sub_volatile_after(unsigned char *q, int i) { char t[128]; unsigned char volatile *s = q; if (s[i] > 127) { return; } t[s[i]] = 0; }
void bad_element_sub_shadow(unsigned char *s, int i, unsigned char *q) { char t[128]; if (s[i] > 127) { return; } { unsigned char *s = q; t[s[i]] = 0; } }
void bad_element_sub_shadow_out(unsigned char *s, int i, unsigned char *q) { char t[128]; { unsigned char *s = q; if (s[i] > 127) { goto out; } } t[s[i]] = 0; out:; }
void bad_element_sub_escaped(unsigned char *s, int i) { char t[128]; int k; keep((unsigned char **) &s); if (s[i] > 127) { return; } other(); t[s[i]] = 0; }

/* A bound of `s[0]` (first). */
void ok_element_first(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; }  t[s[0]] = 0; }
void ok_element_first_local(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } k = 200; t[s[0]] = 0; }
void ok_element_first_loop(unsigned char *s) { char t[128]; while (cond()) { if (s[0] >= 128) { continue; } t[s[0]] = 0; } }
void bad_element_first_call(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } other(); t[s[0]] = 0; }
void bad_element_first_store(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } s[0] = 200; t[s[0]] = 0; }
void bad_element_first_store_first(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } s[0] = 200; t[s[0]] = 0; }
void bad_element_first_or(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } s[0] |= 128; t[s[0]] = 0; }
void bad_element_first_step(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } (s[0])++; t[s[0]] = 0; }
void bad_element_first_prefix(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } ++s[0]; t[s[0]] = 0; }
void bad_element_first_macro(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } FILL(s); t[s[0]] = 0; }
void bad_element_first_alias(unsigned char *s) { char t[128]; int k; unsigned char *q = s; if (s[0] >= 128) { return; } *q = 200; t[s[0]] = 0; }
void bad_element_first_alias_index(unsigned char *s) { char t[128]; int k; k = 0; unsigned char *q = s; if (s[0] >= 128) { return; } q[k] = 200; t[s[0]] = 0; }
void bad_element_first_member(unsigned char *s, struct o *p) { char t[128]; int k; if (s[0] >= 128) { return; } p->n = 200; t[s[0]] = 0; }
void bad_element_first_asm(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } __asm__("" : : : "memory"); t[s[0]] = 0; }
void bad_element_first_setjmp(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } setjmp(env); t[s[0]] = 0; }
void bad_element_first_atomic(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } __atomic_store_n(&s[0], 200, 5); t[s[0]] = 0; }
void bad_element_first_branch(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } if (cond()) { s[0] = 200; } t[s[0]] = 0; }
void bad_element_first_choice(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } k = 1 ? (s[0] = 200) : 0; t[s[0]] = 0; }
void bad_element_first_comma(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } k = 1, s[0] = 200; t[s[0]] = 0; }
void bad_element_first_loop_store(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } while (cond()) { t[s[0]] = 0; s[0] = 200; } }
void bad_element_first_for_step(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } for (; 1; s[0] = 200) { t[s[0]] = 0; } }
void bad_element_first_do(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } do { t[s[0]] = 0; other();  } while (1); }
void bad_element_first_goto(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } again: t[s[0]] = 0; s[0] = 200; goto again; }
void bad_element_first_goto_in(unsigned char *s) { char t[128]; if (cond()) { goto in; } if (s[0] >= 128) { return; } in: t[s[0]] = 0; }
void bad_element_first_case(unsigned char *s, int c) { char t[128]; switch (c) { case 1: if (s[0] >= 128) { break; } case 2: t[s[0]] = 0; } }
void bad_element_first_joined(unsigned char *s) { char t[128]; if (cond()) { if (s[0] >= 128) { return; } } t[s[0]] = 0; }
void bad_element_first_and(unsigned char *s) { char t[128]; if (s[0] < 128 && (s[0] = 200)) { t[s[0]] = 0; } }
void bad_element_first_moved(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } s++; t[s[0]] = 0; }
void bad_element_first_moved_far(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } s += 2; t[s[0]] = 0; }
void bad_element_first_assigned(unsigned char *s, unsigned char *q) { char t[128]; int k; if (s[0] >= 128) { return; } s = q; t[s[0]] = 0; }
void bad_element_first_moved_store(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } *s++ = 0; t[s[0]] = 0; }
void bad_element_first_moved_read(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } k = *s++; t[s[0]] = 0; }
void bad_element_first_moved_macro(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } NEXT; t[s[0]] = 0; }
void bad_element_first_moved_choice(unsigned char *s) { char t[128]; int k; if (s[0] >= 128) { return; } k && s++; t[s[0]] = 0; }
void bad_element_first_moved_alias(unsigned char *s) { char t[128]; int k; unsigned char **q = &s; if (s[0] >= 128) { return; } *q = s + 1; t[s[0]] = 0; }
void bad_element_first_moved_loop(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } while (cond()) { t[s[0]] = 0; s++; } }
void bad_element_first_moved_for(unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } for (; cond(); s++) { t[s[0]] = 0; } }
void bad_element_first_named(unsigned char *s) { char t[128]; int k; unsigned char c; s = &c; c = 0; if (s[0] >= 128) { return; } c = 200; t[s[0]] = 0; }
void bad_element_first_named_step(unsigned char *s) { char t[128]; int k; unsigned char c; s = &c; c = 127; if (s[0] >= 128) { return; } c++; t[s[0]] = 0; }
void bad_element_first_part(unsigned char *s) { char t[128]; int k; struct w v; s = (unsigned char *) &v.n; v.n = 0; if (s[0] >= 128) { return; } v.n = -1; t[s[0]] = 0; }
void bad_element_first_part_element(unsigned char *s) { char t[128]; int k; struct w v; s = (unsigned char *) v.b; v.b[0] = 0; if (s[0] >= 128) { return; } v.b[0] = 200; t[s[0]] = 0; }
void bad_element_first_volatile(volatile unsigned char *s) { char t[128]; if (s[0] >= 128) { return; } t[s[0]] = 0; }
void bad_element_first_volatile_after(unsigned char *q) { char t[128]; unsigned char volatile *s = q; if (s[0] >= 128) { return; } t[s[0]] = 0; }
void bad_element_first_shadow(unsigned char *s, unsigned char *q) { char t[128]; if (s[0] >= 128) { return; } { unsigned char *s = q; t[s[0]] = 0; } }
void bad_element_first_shadow_out(unsigned char *s, unsigned char *q) { char t[128]; { unsigned char *s = q; if (s[0] >= 128) { goto out; } } t[s[0]] = 0; out:; }
void bad_element_first_escaped(unsigned char *s) { char t[128]; int k; keep((unsigned char **) &s); if (s[0] >= 128) { return; } other(); t[s[0]] = 0; }

/* A bound of `s[2]` (own). */
void ok_element_own(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; }  t[s[2]] = 0; }
void ok_element_own_local(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } k = 200; t[s[2]] = 0; }
void ok_element_own_loop(int i) { char t[128]; unsigned char s[4]; setb(s); while (cond()) { if (s[2] > 127) { continue; } t[s[2]] = 0; } }
void bad_element_own_call(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } setb(s); t[s[2]] = 0; }
void bad_element_own_store(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } s[2] = 200; t[s[2]] = 0; }
void bad_element_own_store_first(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } s[0] = 200; t[s[2]] = 0; }
void bad_element_own_or(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } s[2] |= 128; t[s[2]] = 0; }
void bad_element_own_step(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } (s[2])++; t[s[2]] = 0; }
void bad_element_own_prefix(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } ++s[2]; t[s[2]] = 0; }
void bad_element_own_macro(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } FILL(s); t[s[2]] = 0; }
void bad_element_own_alias(int i) { char t[128]; int k; unsigned char s[4]; setb(s); unsigned char *q = s; if (s[2] > 127) { return; } *q = 200; t[s[2]] = 0; }
void bad_element_own_alias_index(int i) { char t[128]; int k; unsigned char s[4]; setb(s); k = 0; unsigned char *q = s; if (s[2] > 127) { return; } q[k] = 200; t[s[2]] = 0; }
void bad_element_own_member(int i, struct o *p) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } p->n = 200; t[s[2]] = 0; }
void bad_element_own_asm(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } __asm__("" : : : "memory"); t[s[2]] = 0; }
void bad_element_own_setjmp(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } setjmp(env); t[s[2]] = 0; }
void bad_element_own_atomic(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } __atomic_store_n(&s[2], 200, 5); t[s[2]] = 0; }
void bad_element_own_branch(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } if (cond()) { s[2] = 200; } t[s[2]] = 0; }
void bad_element_own_choice(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } k = 1 ? (s[2] = 200) : 0; t[s[2]] = 0; }
void bad_element_own_comma(int i) { char t[128]; int k; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } k = 1, s[2] = 200; t[s[2]] = 0; }
void bad_element_own_loop_store(int i) { char t[128]; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } while (cond()) { t[s[2]] = 0; s[2] = 200; } }
void bad_element_own_for_step(int i) { char t[128]; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } for (; 1; s[2] = 200) { t[s[2]] = 0; } }
void bad_element_own_do(int i) { char t[128]; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } do { t[s[2]] = 0; other(); setb(s); } while (1); }
void bad_element_own_goto(int i) { char t[128]; unsigned char s[4]; setb(s); if (s[2] > 127) { return; } again: t[s[2]] = 0; s[2] = 200; goto again; }
void bad_element_own_goto_in(int i) { char t[128]; unsigned char s[4]; setb(s); if (cond()) { goto in; } if (s[2] > 127) { return; } in: t[s[2]] = 0; }
void bad_element_own_case(int i, int c) { char t[128]; unsigned char s[4]; setb(s); switch (c) { case 1: if (s[2] > 127) { break; } case 2: t[s[2]] = 0; } }
void bad_element_own_joined(int i) { char t[128]; unsigned char s[4]; setb(s); if (cond()) { if (s[2] > 127) { return; } } t[s[2]] = 0; }
void bad_element_own_and(int i) { char t[128]; unsigned char s[4]; setb(s); if (s[2] < 128 && (s[2] = 200)) { t[s[2]] = 0; } }

/* A bound of `*s` (wide). */
void ok_element_wide(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; }  t[*s] = 0; }
void ok_element_wide_local(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } k = 200; t[*s] = 0; }
void ok_element_wide_loop(int *s) { char t[128]; while (cond()) { if (*s < 0 || *s > 127) { continue; } t[*s] = 0; } }
void bad_element_wide_call(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } other(); t[*s] = 0; }
void bad_element_wide_store(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } *s = 200; t[*s] = 0; }
void bad_element_wide_store_first(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } s[0] = 200; t[*s] = 0; }
void bad_element_wide_or(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } *s |= 128; t[*s] = 0; }
void bad_element_wide_step(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } (*s)++; t[*s] = 0; }
void bad_element_wide_prefix(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } ++*s; t[*s] = 0; }
void bad_element_wide_macro(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } FILL(s); t[*s] = 0; }
void bad_element_wide_alias(int *s) { char t[128]; int k; int *q = s; if (*s < 0 || *s > 127) { return; } *q = 200; t[*s] = 0; }
void bad_element_wide_alias_index(int *s) { char t[128]; int k; k = 0; int *q = s; if (*s < 0 || *s > 127) { return; } q[k] = 200; t[*s] = 0; }
void bad_element_wide_member(int *s, struct o *p) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } p->n = 200; t[*s] = 0; }
void bad_element_wide_asm(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } __asm__("" : : : "memory"); t[*s] = 0; }
void bad_element_wide_setjmp(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } setjmp(env); t[*s] = 0; }
void bad_element_wide_atomic(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } __atomic_store_n(&*s, 200, 5); t[*s] = 0; }
void bad_element_wide_branch(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } if (cond()) { *s = 200; } t[*s] = 0; }
void bad_element_wide_choice(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } k = 1 ? (*s = 200) : 0; t[*s] = 0; }
void bad_element_wide_comma(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } k = 1, *s = 200; t[*s] = 0; }
void bad_element_wide_loop_store(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } while (cond()) { t[*s] = 0; *s = 200; } }
void bad_element_wide_for_step(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } for (; 1; *s = 200) { t[*s] = 0; } }
void bad_element_wide_do(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } do { t[*s] = 0; other();  } while (1); }
void bad_element_wide_goto(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } again: t[*s] = 0; *s = 200; goto again; }
void bad_element_wide_goto_in(int *s) { char t[128]; if (cond()) { goto in; } if (*s < 0 || *s > 127) { return; } in: t[*s] = 0; }
void bad_element_wide_case(int *s, int c) { char t[128]; switch (c) { case 1: if (*s < 0 || *s > 127) { break; } case 2: t[*s] = 0; } }
void bad_element_wide_joined(int *s) { char t[128]; if (cond()) { if (*s < 0 || *s > 127) { return; } } t[*s] = 0; }
void bad_element_wide_and(int *s) { char t[128]; if (*s < 128 && (*s = 200)) { t[*s] = 0; } }
void bad_element_wide_moved(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } s++; t[*s] = 0; }
void bad_element_wide_moved_far(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } s += 2; t[*s] = 0; }
void bad_element_wide_assigned(int *s, int *q) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } s = q; t[*s] = 0; }
void bad_element_wide_moved_store(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } *s++ = 0; t[*s] = 0; }
void bad_element_wide_moved_read(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } k = *s++; t[*s] = 0; }
void bad_element_wide_moved_macro(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } NEXT; t[*s] = 0; }
void bad_element_wide_moved_choice(int *s) { char t[128]; int k; if (*s < 0 || *s > 127) { return; } k && s++; t[*s] = 0; }
void bad_element_wide_moved_alias(int *s) { char t[128]; int k; int **q = &s; if (*s < 0 || *s > 127) { return; } *q = s + 1; t[*s] = 0; }
void bad_element_wide_moved_loop(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } while (cond()) { t[*s] = 0; s++; } }
void bad_element_wide_moved_for(int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } for (; cond(); s++) { t[*s] = 0; } }
void bad_element_wide_named(int *s) { char t[128]; int k; int c; s = &c; c = 0; if (*s < 0 || *s > 127) { return; } c = 200; t[*s] = 0; }
void bad_element_wide_named_step(int *s) { char t[128]; int k; int c; s = &c; c = 127; if (*s < 0 || *s > 127) { return; } c++; t[*s] = 0; }
void bad_element_wide_part(int *s) { char t[128]; int k; struct w v; s = (int *) &v.n; v.n = 0; if (*s < 0 || *s > 127) { return; } v.n = -1; t[*s] = 0; }
void bad_element_wide_part_element(int *s) { char t[128]; int k; struct w v; s = (int *) v.b; v.b[0] = 0; if (*s < 0 || *s > 127) { return; } v.b[0] = 200; t[*s] = 0; }
void bad_element_wide_volatile(volatile int *s) { char t[128]; if (*s < 0 || *s > 127) { return; } t[*s] = 0; }
void bad_element_wide_volatile_after(int *q) { char t[128]; int volatile *s = q; if (*s < 0 || *s > 127) { return; } t[*s] = 0; }
void bad_element_wide_shadow(int *s, int *q) { char t[128]; if (*s < 0 || *s > 127) { return; } { int *s = q; t[*s] = 0; } }
void bad_element_wide_shadow_out(int *s, int *q) { char t[128]; { int *s = q; if (*s < 0 || *s > 127) { goto out; } } t[*s] = 0; out:; }
void bad_element_wide_escaped(int *s) { char t[128]; int k; keep((unsigned char **) &s); if (*s < 0 || *s > 127) { return; } other(); t[*s] = 0; }

/* The index and the pointer of an element. */
void bad_index_step(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } i++; t[s[i]] = 0; }
void bad_index_back(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } --i; t[s[i]] = 0; }
void bad_index_raise(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } i += 1; t[s[i]] = 0; }
void bad_index_assigned(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } i = cond(); t[s[i]] = 0; }
void bad_index_macro(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } BUMP(i); t[s[i]] = 0; }
void bad_index_alias(const unsigned char *s, int i) { char t[128]; int *q = &i; if (s[i] > 127) { return; } *q = 1; t[s[i]] = 0; }
void bad_index_called(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } seti(&i); t[s[i]] = 0; }
void bad_index_choice(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } cond() && i++; t[s[i]] = 0; }
void bad_index_comma(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } sink(1), i++; t[s[i]] = 0; }
void bad_index_in_use(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } i++, t[s[i]] = 0; }
void bad_index_for(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } for (i = 0; i < 9; i++) { t[s[i]] = 0; } }
void bad_index_loop(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } while (cond()) { t[s[i]] = 0; i++; } }
void bad_index_shadow(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } { int i = cond(); t[s[i]] = 0; } }
void bad_index_shadow_for(const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } for (int i = 1; i < 2; i++) { t[s[i]] = 0; } }
void bad_index_macro_name(const unsigned char *s, int j) { char t[128]; if (s[AT] > 127) { return; } j++; t[s[AT]] = 0; }
void bad_index_global(const unsigned char *s) { char t[128]; if (s[g] > 127) { return; } other(); t[s[g]] = 0; }
void bad_index_static(const unsigned char *s) { char t[128]; static int i; if (s[i] > 127) { return; } bad_index_static(s); t[s[i]] = 0; i++; }
void bad_index_volatile(const unsigned char *s) { char t[128]; volatile int i = 0; if (s[i] > 127) { return; } t[s[i]] = 0; }
void bad_pointer_global(void) { char t[128]; if (*gs > 127) { return; } other(); t[*gs] = 0; }
void bad_pointer_global_store(int *q) { char t[128]; if (*gs > 127) { return; } *q = 1; t[*gs] = 0; }
void bad_pointer_volatile(unsigned char *volatile s) { char t[128]; if (*s > 127) { return; } t[*s] = 0; }
void bad_pointer_port(port *s) { char t[128]; if (*s > 127) { return; } t[*s] = 0; }
void bad_array_volatile(void) { char t[128]; if (reg[0] > 127) { return; } t[reg[0]] = 0; }
void bad_array_static(int i) { char t[128]; static unsigned char s[4]; if (s[2] > 127) { return; } bad_array_static(i); t[s[2]] = 0; s[2] = 200; }
void bad_other_element(const unsigned char *s, int i, int k) { char t[128]; if (s[i] > 127) { return; } t[s[k]] = 0; }
void bad_other_pointer(const unsigned char *s, const unsigned char *q) { char t[128]; if (*s > 127) { return; } t[*q] = 0; }
void bad_next_element(const unsigned char *s) { char t[128]; if (*s > 127) { return; } t[*(s + 1)] = 0; }
void bad_after_step(const unsigned char *s) { char t[128]; if (*s > 127) { return; } t[*++s] = 0; }
void bad_guard_steps(const unsigned char *s) { char t[128]; if (*s++ > 127) { return; } t[*s] = 0; }
void bad_guard_index_steps(const unsigned char *s, int i) { char t[128]; if (s[i++] > 127) { return; } t[s[i]] = 0; }
void bad_guard_calls(unsigned char *s) { char t[128]; if (*s > 127 || cond()) { return; } t[*s] = 0; }
void bad_guard_or(unsigned char *s) { char t[128]; if (*s > 127 && cond()) { return; } t[*s] = 0; }
void bad_use_calls(unsigned char *s) { char t[128]; if (*s > 127) { return; } t[(other(), *s)] = 0; }
void ok_element_twice(const unsigned char *s, int i) { char t[128]; if (s[i] > 127 || t[s[i]] == 1) { return; } t[s[i]] = 0; }
void bad_element_kept_array(int i, int k) { char t[128]; int s[4]; s[2] = i; if (s[2] < 0 || s[2] > 127) { return; } s[2] = k; t[s[2]] = 0; }
void ok_element_kept_array(int i, int k) { char t[128]; int s[4]; int u[4]; s[2] = i; if (s[2] < 0 || s[2] > 127) { return; } u[2] = k; t[s[2]] = 0; }
void bad_element_handed_array(int k) { char t[128]; int u[4]; int *s = u; u[0] = 1; if (*s < 0 || *s > 127) { return; } u[0] = k; t[*s] = 0; }
void ok_element_stored(unsigned char *d, const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } d[i] = t[s[i]]; }
void ok_element_stored_through(unsigned char *d, const unsigned char *s) { char t[128]; if (*s > 127) { return; } *d = t[*s]; }
void bad_element_read_stored(unsigned char *d, const unsigned char *s, int i) { char t[128]; if (s[i] > 127) { return; } d[i] = 200; d[1] = t[s[i]]; }
void bad_element_read_stored_through(unsigned char *d, const unsigned char *s) { char t[128]; if (*s > 127) { return; } *d = t[*s]; d[1] = t[*s]; }
void bad_element_read_stored_with_call(unsigned char *d, const unsigned char *s) { char t[128]; if (*s > 127) { return; } *d = cond() + t[*s]; }
void bad_element_read_stored_with_store(unsigned char *d, unsigned char *s) { char t[128]; if (*s > 127) { return; } *d = (*s = 200, t[*s]); }
void bad_element_read_stored_in_loop(unsigned char *d, const unsigned char *s) { char t[128]; if (*s > 127) { return; } while (cond()) { *d = t[*s]; } }
void bad_element_stored_into_table(unsigned char *s) { unsigned char t[128]; s = t; setb(s); if (*s > 127) { return; } t[0] = 200; t[*s] = 0; }
void bad_member_stored(struct o *p, struct o *q) { char t[4]; if (p->n < 0 || p->n > 3) { return; } q->n = 90; t[p->n] = 0; }
void bad_element_stored_shadowed(unsigned char *s, unsigned char *d) { char t[128]; { unsigned char d[4]; d[0] = 1; } if (*s > 127) { return; } d[0] = 200; t[*s] = 0; }
void bad_member_stored_shadowed(struct o *p, int *d) { char t[4]; { int d[4]; d[0] = 1; } p->n = 3; d[0] = 90; t[p->n] = 0; }
void ok_element_copied(const unsigned char *s, int i) { char t[128]; int v = s[i]; if (v > 127) { return; } other(); s++; t[v] = 0; }

/* The range of an element's type. */
void ok_type_byte(const unsigned char *s, int i) { char t[256]; other(); t[*s] = 0; t[s[i]] = 0; t[s[i + 1]] = 0; t[*s++] = 0; }
void ok_type_changed(unsigned char *s) { char t[256]; *s = 200; other(); t[*s] = 0; }
void ok_type_array(void) { char t[256]; unsigned char s[4]; setb(s); t[s[1]] = 0; }
void bad_type_plain(const char *s) { char t[256]; t[*s] = 0; }
void bad_type_signed(const signed char *s, int i) { char t[256]; t[s[i]] = 0; }
void bad_type_short(const unsigned short *s) { char t[256]; t[*s] = 0; }
void bad_type_int(const int *s, int i) { char t[256]; if (s[i] > 255) { return; } t[s[i]] = 0; }
void bad_type_unsigned(const unsigned *s) { char t[256]; t[*s] = 0; }
void bad_type_shadow(const unsigned char *s, const signed char *q) { char t[256]; { const signed char *s = q; t[*s] = 0; } }
void bad_type_shadow_out(const signed char *s, const unsigned char *q) { char t[256]; { const unsigned char *s = q; sink(*s); } t[*s] = 0; }
void bad_type_shadow_array(const unsigned char *s, int i) { char t[256]; { signed char s[4]; s[1] = -1; t[s[1]] = 0; } }
void bad_type_shadow_param(const signed char *reg) { char t[256]; t[*reg] = 0; }
void bad_type_shadow_file(void) { char t[256]; t[s8[1]] = 0; }
void bad_type_shadow_for(const signed char *s, const unsigned char *q) { char t[256]; for (const unsigned char *s = q; *s; s++) { sink(*s); } t[*s] = 0; }
void bad_type_cast_read(const int *s) { char t[256]; (void) (unsigned char) *s; t[*s] = 0; }
void bad_type_cast_name(int x) { char t[256]; (unsigned char) x; t[x] = 0; }
void bad_type_cast_pointer(const unsigned char *s) { char t[256]; t[*(const signed char *) s] = 0; }
void bad_type_two(const unsigned char *a, const signed char *b) { char t[256]; const unsigned char *s = a, *r = a; const signed char *q = b, *u = b; sink(*s + *r + *q); t[*u] = 0; }
void bad_type_pointers(int **s) { char t[256]; t[**s] = 0; }
void bad_type_difference(const unsigned char *s) { char t[256]; t[*s - 48] = 0; }
void bad_type_sum(const unsigned char *s) { char t[256]; t[*s + 1] = 0; }
void bad_type_narrowed(const unsigned char *s) { char t[256]; t[(signed char) *s] = 0; }
void bad_type_not(const unsigned char *s) { char t[256]; t[~*s] = 0; }
void bad_type_negated(const unsigned char *s) { char t[256]; t[-*s] = 0; }
void ok_type_digit(const unsigned char *s, int i) { char t[10]; if (s[i] >= 48 && s[i] <= 57) { t[s[i] - 48] = 0; } }
void ok_type_sum(const unsigned char *s) { char t[128]; if (*s + 1 < 128) { t[*s] = 0; } }
void bad_type_sum_unsigned(const unsigned *s) { char t[128]; if (*s + 1 < 128) { t[*s] = 0; } }
void bad_type_compared_unsigned(const int *s) { char t[128]; if (*s < 128u) { t[*s + 1] = 0; } }

/* A mask, a shift and a remainder by a variable. */
void ok_mask(int x) { char t[16]; int k = 15; t[x & k] = 0; t[k & x] = 0; }
void ok_mask_small(const unsigned char *s) { char t[8]; if (*s > 7) { return; } t[*s & 255] = 0; }
void ok_shift_variable(const unsigned char *s) { char t[16]; int k = 4; t[*s >> k] = 0; }
void ok_remainder(const unsigned char *s) { char t[8]; int k = 8; t[*s % k] = 0; if (*s < 3) { char u[3]; u[*s % 9] = 0; } }
void bad_mask_negative(int x) { char t[8]; if (x > 7) { return; } t[x & 255] = 0; }
void bad_mask_negative_mask(int x) { char t[16]; int k = -16; t[x & k] = 0; }
void bad_mask_wide(int x) { char t[16]; t[x & 0x1F] = 0; }
void bad_mask_or(int x) { char t[16]; t[x & 15 | 16] = 0; }
void bad_mask_sum(int x) { char t[16]; t[x & 15 + 1] = 0; }
void bad_mask_cast(int x) { char t[16]; t[(unsigned char) x & 31] = 0; }
void bad_shift_sum(const unsigned char *s) { char t[16]; t[*s >> 4 - 1] = 0; }
void bad_remainder_signed(int x) { char t[8]; t[x % 8] = 0; }
void bad_remainder_product(int x) { char t[8]; t[x * 2 % 8] = 0; }
void bad_remainder_order(unsigned x) { char t[8]; t[x % 8 * 2] = 0; }
void bad_remainder_sum(unsigned x) { char t[8]; t[1 + x % 8] = 0; }
void bad_mask_by_assigned(int x) { char t[16]; int k = 15; k = 99; t[x & k] = 0; }
void bad_mask_by_call(int x) { char t[16]; int k = 15; seti(&k); k = 15; other(); t[x & k] = 0; }
void bad_mask_by_store(int x) { char t[16]; int k = 15; int *q = &k; *q = 99; t[x & k] = 0; }
void bad_mask_by_loop(int x) { char t[16]; int k = 15; while (cond()) { t[x & k] = 0; k = 99; } t[x & k] = 0; }
void bad_mask_by_asm(int x) { char t[16]; int k = 15; __asm__("" : "=r"(k)); t[x & k] = 0; }
void bad_mask_by_branch(int x) { char t[16]; int k = 15; if (cond()) { k = 99; } t[x & k] = 0; }
void bad_mask_by_volatile(int x) { char t[16]; volatile int k = 15; t[x & k] = 0; }
void bad_shift_by_assigned(unsigned char x) { char t[16]; int k = 4; k = 1; t[x >> k] = 0; }
void bad_shift_by_call(unsigned char x) { char t[16]; int k = 4; seti(&k); k = 4; other(); t[x >> k] = 0; }
void bad_shift_by_store(unsigned char x) { char t[16]; int k = 4; int *q = &k; *q = 1; t[x >> k] = 0; }
void bad_shift_by_loop(unsigned char x) { char t[16]; int k = 4; while (cond()) { t[x >> k] = 0; k = 1; } t[x >> k] = 0; }
void bad_shift_by_asm(unsigned char x) { char t[16]; int k = 4; __asm__("" : "=r"(k)); t[x >> k] = 0; }
void bad_shift_by_branch(unsigned char x) { char t[16]; int k = 4; if (cond()) { k = 1; } t[x >> k] = 0; }
void bad_shift_by_volatile(unsigned char x) { char t[16]; volatile int k = 4; t[x >> k] = 0; }
void bad_remainder_by_assigned(unsigned x) { char t[16]; int k = 16; k = 99; t[x % k] = 0; }
void bad_remainder_by_call(unsigned x) { char t[16]; int k = 16; seti(&k); k = 16; other(); t[x % k] = 0; }
void bad_remainder_by_store(unsigned x) { char t[16]; int k = 16; int *q = &k; *q = 99; t[x % k] = 0; }
void bad_remainder_by_loop(unsigned x) { char t[16]; int k = 16; while (cond()) { t[x % k] = 0; k = 99; } t[x % k] = 0; }
void bad_remainder_by_asm(unsigned x) { char t[16]; int k = 16; __asm__("" : "=r"(k)); t[x % k] = 0; }
void bad_remainder_by_branch(unsigned x) { char t[16]; int k = 16; if (cond()) { k = 99; } t[x % k] = 0; }
void bad_remainder_by_volatile(unsigned x) { char t[16]; volatile int k = 16; t[x % k] = 0; }

/* A length bounded through a contract trait. */
void ok_via(unsigned char *d) { char a[8]; int i; decode(d, 7, &i);  a[i] = 0; }
void bad_via_call(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); other(); a[i] = 0; }
void bad_via_store(unsigned char *d) { char a[8]; int i; int *q = &i; decode(d, 7, &i); *q = 90; a[i] = 0; }
void bad_via_step(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); i += 90; a[i] = 0; }
void bad_via_asm(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); __asm__("" : "=r"(i)); a[i] = 0; }
void bad_via_defined(unsigned char *d) { char a[8]; int i; own_decode(d, 7, &i);  a[i] = 0; }
void bad_via_volatile(unsigned char *d) { char a[8]; volatile int i; decode(d, 7, &i);  a[i] = 0; }
void bad_via_atomic(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_via_loop(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); while (cond()) { a[i] = 0; i += 90; } a[i] = 0; }
void bad_via_goto(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); again: a[i] = 0; i = 90; if (cond()) { goto again; } a[i] = 0; }
void bad_via_length(unsigned char *d, int n) { char a[8]; int i; if (n > 7) { return; } decode(d, n, &i); a[i] = 0; }
void bad_via_length_changed(unsigned char *d) { char a[8]; int i; int n = 7; n = cond(); decode(d, n, &i); a[i] = 0; }
void bad_via_setjmp(unsigned char *d) { char a[8]; int i; decode(d, 7, &i); setjmp(env); a[i] = 0; i = 90; other(); }
void bad_via_static(unsigned char *d) { char a[8]; static int i; decode(d, 7, &i); bad_via_static(d); a[i] = 0; i = 90; }

/* What a body says of the least value it returns. The exit that writes nothing
   returns a literal, so the declared `gt 0` write stands in this defining unit
   (rule 123, card RETURN-CORRELATED-WRITE-BODY-CHECK). */
static int least(int *out, int k) { int n = 0; if (k) { *out = 1; n++; return n; } return 0; }
void ok_init_least(int k) { int x; int r; r = least(&x, k); if (r) { sink(x); } }
static int least_literal(int *out, int k) { int n = 0; if (k) { *out = 1; n += 2; return n; } return 0; }
void ok_init_least_literal(int k) { int x; int r; r = least_literal(&x, k); if (r) { sink(x); } }
static int least_unset(int *out, int k) { int n; n = 0; if (k) { *out = 1; ++n; return n; } return 0; }
void ok_init_least_unset(int k) { int x; int r; r = least_unset(&x, k); if (r) { sink(x); } }
static int least_parameter(int *out, int k) { if (k > 0) { *out = 1; return 1; } if (cond()) { k = 0; } return k; }
void bad_init_least_parameter(int k) { int x; int r; r = least_parameter(&x, k); if (r) { sink(x); } }
static int least_global(int *out, int k) { if (k > 0) { *out = 1; return 1; } g = 0; other(); return g; }
void bad_init_least_global(int k) { int x; int r; r = least_global(&x, k); if (r) { sink(x); } }
static int least_static(int *out, int k) { if (k > 0) { *out = 1; return 1; } static int n; if (cond()) { n = 0; } return n; }
void bad_init_least_static(int k) { int x; int r; r = least_static(&x, k); if (r) { sink(x); } }
static int least_static_call(int *out, int k) { if (k > 0) { *out = 1; return 1; } static int n = 0; seti(&n); return n; }
void bad_init_least_static_call(int k) { int x; int r; r = least_static_call(&x, k); if (r) { sink(x); } }
static int least_volatile(int *out, int k) { if (k > 0) { *out = 1; return 1; } volatile int n = 0; return n; }
void bad_init_least_volatile(int k) { int x; int r; r = least_volatile(&x, k); if (r) { sink(x); } }
static int least_exposed(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; seti(&n); return n; }
void bad_init_least_exposed(int k) { int x; int r; r = least_exposed(&x, k); if (r) { sink(x); } }
static int least_asm(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; __asm__("" : "=r"(n)); return n; }
void bad_init_least_asm(int k) { int x; int r; r = least_asm(&x, k); if (r) { sink(x); } }
static int least_setjmp(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; if (setjmp(env)) { return n; } return n; }
void bad_init_least_setjmp(int k) { int x; int r; r = least_setjmp(&x, k); if (r) { sink(x); } }
static int least_narrow(int *out, int k) { if (k > 0) { *out = 1; return 1; } signed char n = 0; while (cond()) { n++; } return n; }
void bad_init_least_narrow(int k) { int x; int r; r = least_narrow(&x, k); if (r) { sink(x); } }
static int least_narrow_sum(int *out, int k) { if (k > 0) { *out = 1; return 1; } signed char n = 0; while (cond()) { n += 1; } return n; }
void bad_init_least_narrow_sum(int k) { int x; int r; r = least_narrow_sum(&x, k); if (r) { sink(x); } }
static int least_narrow_store(int *out, int k) { if (k > 0) { *out = 1; return 1; } signed char n = 200; return n; }
void bad_init_least_narrow_store(int k) { int x; int r; r = least_narrow_store(&x, k); if (r) { sink(x); } }
static int least_unsigned(int *out, int k) { if (k > 0) { *out = 1; return 1; } unsigned n = 0; while (cond()) { n++; } return n; }
void bad_init_least_unsigned(int k) { int x; int r; r = least_unsigned(&x, k); if (r) { sink(x); } }
static int least_unsigned_cast(int *out, int k) { if (k > 0) { *out = 1; return 1; } unsigned n = 0; while (cond()) { n++; } return (int) n; }
void bad_init_least_unsigned_cast(int k) { int x; int r; r = least_unsigned_cast(&x, k); if (r) { sink(x); } }
static int least_long(int *out, int k) { if (k > 0) { *out = 1; return 1; } __INT64_TYPE__ n = 0; while (cond()) { n++; } return n; }
void bad_init_least_long(int k) { int x; int r; r = least_long(&x, k); if (r) { sink(x); } }
static int least_long_cast(int *out, int k) { if (k > 0) { *out = 1; return 1; } __INT64_TYPE__ n = 0; while (cond()) { n += 1; } return (int) n; }
void bad_init_least_long_cast(int k) { int x; int r; r = least_long_cast(&x, k); if (r) { sink(x); } }
static signed char least_result(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; while (cond()) { n++; } return n; }
void bad_init_least_result(int k) { int x; int r; r = least_result(&x, k); if (r) { sink(x); } }
static int least_unsigned_sum(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n += 4294967295u; return n; }
void bad_init_least_unsigned_sum(int k) { int x; int r; r = least_unsigned_sum(&x, k); if (r) { sink(x); } }
static int least_long_sum(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; while (cond()) { n += 4294967295; } return n; }
void bad_init_least_long_sum(int k) { int x; int r; r = least_long_sum(&x, k); if (r) { sink(x); } }
static int least_wrapped_literal(int *out, int k) { if (k > 0) { *out = 1; return 1; } return 4294967295; }
void bad_init_least_wrapped_literal(int k) { int x; int r; r = least_wrapped_literal(&x, k); if (r) { sink(x); } }
static signed char least_wrapped_byte(int *out, int k) { if (k > 0) { *out = 1; return 1; } return 200; }
void bad_init_least_wrapped_byte(int k) { int x; int r; r = least_wrapped_byte(&x, k); if (r) { sink(x); } }
static int least_down(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n--; return n; }
void bad_init_least_down(int k) { int x; int r; r = least_down(&x, k); if (r) { sink(x); } }
static int least_minus(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n -= 1; return n; }
void bad_init_least_minus(int k) { int x; int r; r = least_minus(&x, k); if (r) { sink(x); } }
static int least_copied(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n = k; return n; }
void bad_init_least_copied(int k) { int x; int r; r = least_copied(&x, k); if (r) { sink(x); } }
static int least_not(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n ^= -1; return n; }
void bad_init_least_not(int k) { int x; int r; r = least_not(&x, k); if (r) { sink(x); } }
static int least_negated(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; n++; return -n; }
void bad_init_least_negated(int k) { int x; int r; r = least_negated(&x, k); if (r) { sink(x); } }
static int least_one_path(int *out, int k) { if (k > 0) { *out = 1; return 1; } int n = 0; if (cond()) { return k; } return n; }
void bad_init_least_one_path(int k) { int x; int r; r = least_one_path(&x, k); if (r) { sink(x); } }
void ok_init_least_not_equal(int k) { int x; int r = least(&x, k); if (r != 0) { sink(x); } }
void bad_init_least_equal(int k) { int x; int r = least(&x, k); if (r == 0) { sink(x); } }
void bad_init_least_changed(int k) { int x; int r = least(&x, k); r = cond(); if (r) { sink(x); } }
static int least_many(int *out, int k) { int n = 0; while (cond()) { n++; } if (n > 0 && n < 999) { *out = 1; } else { n = 0; } return n; }
void bad_init_least_stored_narrow(int k) { int x; signed char r = least_many(&x, k); if (r) { sink(x); } }

/* A status compared as unsigned. */
static int down(int *out, int k) { if (k > 0) { *out = 1; return 1; } return -1; }
static int down_forward(int *out, int k) { int r; r = down(out, k); if (r > 0u) { return 0; } return -2; }
static int down_forward_signed(int *out, int k) { int r; r = down(out, k); if (r > 0) { return 0; } return -2; }
void bad_init_unsigned_status(int k) { int x; int r = down(&x, k); if (r > 0u) { sink(x); } }
void bad_init_unsigned_status_direct(int k) { int x; if (down(&x, k) > 0u) { sink(x); } }
void bad_init_unsigned_status_forwarded(int k) { int x; if (down_forward(&x, k) == 0) { sink(x); } }
void bad_init_unsigned_status_negated(int k) { int x; int r = down(&x, k); if (r < 1u) { return; } sink(x); }
void ok_init_signed_status(int k) { int x; int r = down(&x, k); if (r > 0) { sink(x); } }
void ok_init_signed_status_forwarded(int k) { int x; if (down_forward_signed(&x, k) == 0) { sink(x); } }

/* A call status kept under a guard. */
static int fill(int *out, int k) { if (k) { *out = 1; return 0; } return -1; }
static int fill_many(int *out, int k) { if (k) { *out = 1; return 0; } return 256; }
static int least_result_down(int *out, int k) { if (k > 0) { *out = 1; return 1; } return -1; }
void ok_init_guarded(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) {  if (c) { sink(x); } } }
void ok_init_guarded_call(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } other(); if (r == 0) {  if (c) { sink(x); } } }
void ok_init_guarded_least(int c, int k) { int x; int r = 0; if (c) { r = least(&x, k); }  if (r != 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } r = 0; if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_step(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } r++; if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_store(int c, int k) { int x; int r = 0; int *q = &r; if (c) { r = fill(&x, k); } *q = 0; if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_call(int c, int k) { int x; int r = 0; seti(&r); if (c) { r = fill(&x, k); } other(); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_atomic(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } __atomic_store_n(&r, 0, 5); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_branch(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (k) { r = 0; } if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_loop(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } while (cond()) { r = 0; } if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_choice(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } k && (r = 0); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_asm(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } __asm__("" : "=r"(r)); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } c = cond(); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { c = cond(); if (c) { sink(x); } } }
void bad_init_guarded_flag_step(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } c++; if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_step_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { c++; if (c) { sink(x); } } }
void bad_init_guarded_flag_store(int c, int k) { int x; int r = 0; int *q = &c; if (c) { r = fill(&x, k); } *q = 1; if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_store_late(int c, int k) { int x; int r = 0; int *q = &c; if (c) { r = fill(&x, k); }  if (r == 0) { *q = 1; if (c) { sink(x); } } }
void bad_init_guarded_flag_call(int c, int k) { int x; int r = 0; seti(&c); if (c) { r = fill(&x, k); } other(); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_call_late(int c, int k) { int x; int r = 0; seti(&c); if (c) { r = fill(&x, k); }  if (r == 0) { other(); if (c) { sink(x); } } }
void bad_init_guarded_flag_loop(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } while (cond()) { c = 1; } if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_loop_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { while (cond()) { c = 1; } if (c) { sink(x); } } }
void bad_init_guarded_flag_asm(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } __asm__("" : "=r"(c)); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_asm_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { __asm__("" : "=r"(c)); if (c) { sink(x); } } }
void bad_init_guarded_flag_choice(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } k || (c = 1); if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_choice_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { k || (c = 1); if (c) { sink(x); } } }
void bad_init_guarded_label(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (cond()) { r = 0; c = 1; goto in; } in: if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_result_volatile(int c, int k) { int x; volatile int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_volatile(volatile int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_flag_global(int k) { int x; int r = 0; if (g) { r = fill(&x, k); } other(); if (r == 0) {  if (g) { sink(x); } } }
void bad_init_guarded_pointee_call(struct o *p, int k) { int x; int r = 0; if (p->n) { r = fill(&x, k); } other(); if (r == 0) {  if (p->n) { sink(x); } } }
void bad_init_guarded_pointee_store(struct o *p, int *q, int k) { int x; int r = 0; if (p->n) { r = fill(&x, k); } *q = 1; if (r == 0) {  if (p->n) { sink(x); } } }
void bad_init_guarded_pointee_call_late(struct o *p, int k) { int x; int r = 0; if (p->n) { r = fill(&x, k); }  if (r == 0) { other(); if (p->n) { sink(x); } } }
void bad_init_guarded_label_late(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r == 0) { if (cond()) { c = 1; goto in; } in: if (c) { sink(x); } } }
void bad_init_guarded_other_result(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (k == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_test_writes(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if ((r = k) == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_test_steps(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r++ == -1) {  if (c) { sink(x); } } }
void bad_init_guarded_negative(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); }  if (r != 0) {  if (c) { sink(x); } } }
void bad_init_guarded_narrow(int c, int k) { int x; signed char r = 0; if (c) { r = fill_many(&x, k); }  if (r == 0) {  if (c) { sink(x); } } }
void bad_init_guarded_unsigned(int c, int k) { int x; unsigned r = 0; if (c) { r = fill_many(&x, k); }  if (r >= 0) {  if (c) { sink(x); } } }
void bad_init_guarded_unsigned_above(int c, int k) { int x; unsigned r = 0; if (c) { r = least_result_down(&x, k); }  if (r > 0) {  if (c) { sink(x); } } }
void bad_init_guarded_setjmp(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (setjmp(env)) { r = 0; } if (r == 0) { if (c) { sink(x); } } }
void bad_init_guarded_other_flag(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (r == 0) { if (k) { sink(x); } } }
void bad_init_guarded_other_arm(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (r == 0) { if (!c) { sink(x); } } }
void ok_init_guarded_else(int c, int k) { int x; int r = 0; if (c) { sink(k); } else { r = fill(&x, k); } if (r == 0) { if (!c) { sink(x); } } }
void bad_init_guarded_back(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } again: if (r == 0) { if (c) { sink(x); } } r = 0; if (cond()) { goto again; } }
void bad_init_guarded_promoted(int c, int k) { int x; int r = 0; if (c) { r = fill(&x, k); } if (r == 0) { c = 1; if (c) { sink(x); } } }
void bad_init_guarded_promoted_call(struct o *p, int k) { int x; int r = 0; if (p->n) { r = fill(&x, k); } if (r != 0) { return; } other(); if (p->n) { sink(x); } }
void ok_init_guarded_promoted(int c, int k) { int x; int r = 1; if (c) { r = fill(&x, k); } if (r != 0) { return; } other(); if (c) { sink(x); } }

/* SPDX-License-Identifier: Apache-2.0 */
/* Card ARRAY-BOUNDS-INDEX-INVALIDATION: a unit that defines a name says itself */
/* what the function returns, not the library or a contract. */
int cond(void);
int small(void) { return cond() ? 50 : 3; }
__SIZE_TYPE__ strlen(const char *s) { return s[0] ? 50 : 3; }
int snprintf(char *b, __SIZE_TYPE__ n, const char *f, ...) { b[n] = f[0]; return 0; }
const char *find(const char *s) { return s - 5; }
int fill(int *out) { return out ? 0 : 1; }
void sink(int x);
unsigned char narrow(char *p) { *p = 0; return 300; }
void bad_redefined_range(void) { char a[7]; a[small()] = 0; }
void bad_redefined_strlen(void) { char a[8]; char b[8]; __builtin_snprintf(b, 8, "x"); a[strlen(b)] = 0; }
void bad_redefined_length(const char *s) { char a[8]; char b[8]; snprintf(b, 8, "%s", s); a[strlen(b)] = 0; }
void bad_redefined_find(const char *h) { char a[10]; const char *z = find(h); if (z) { __PTRDIFF_TYPE__ d = z - h; if (d < 10) { a[d] = 0; } } }
void bad_init_redefined_initialized(void) { int x; if (fill(&x) != -1) { sink(x); } }
void bad_redefined_constant(void) { char a[301]; char c; a[300 - narrow(&c) + 300] = 0; }
static void bad_redefined_producer(const char *base, const char *zone) { char a[10]; __PTRDIFF_TYPE__ d = zone - base; if (d < 10) { a[d] = 0; } }
void call_bad_redefined_producer(const char *h) { const char *z = find(h); if (z) { bad_redefined_producer(h, z); } }

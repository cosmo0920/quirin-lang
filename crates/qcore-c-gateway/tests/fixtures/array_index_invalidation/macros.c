// SPDX-License-Identifier: Apache-2.0
/* Macros that write an index between its test and the access. */
#define SET_TO(x, v) ((x) = (v))
#define BUMP(x) (x)++
#define RESET_I i = 50
#define SET_THROUGH(p) do { *(p) = 50; } while (0)
#define OUTER(x) SET_TO(x, 50)
#define TWO_LINES(x) \
    (x) = 50
#define LIMIT 10
#define READ(x) ((x) + 0)
#define FOR_EACH(v, n) for ((v) = 0; (v) < (n); (v)++)

void bad_macro_set(int i) { char a[10]; if (i >= 0 && i < 10) { SET_TO(i, 50); a[i] = 0; } }
void bad_macro_bump(int i) { char a[10]; if (i >= 0 && i < 10) { BUMP(i); a[i] = 0; } }
void bad_macro_object(int i) { char a[10]; if (i >= 0 && i < 10) { RESET_I; a[i] = 0; } }
void bad_macro_pointer(void) { char a[10]; int i = 3; SET_THROUGH(&i); a[i] = 0; }
void bad_macro_nested(int i) { char a[10]; if (i >= 0 && i < 10) { OUTER(i); a[i] = 0; } }
void bad_macro_continued(int i) { char a[10]; if (i >= 0 && i < 10) { TWO_LINES(i); a[i] = 0; } }
void bad_macro_in_condition(int i) { char a[10]; if (i >= 0 && i < 10 && SET_TO(i, 50)) { a[i] = 0; } }
void bad_macro_loop_after(void) { char a[10]; int i; FOR_EACH(i, 10) { a[0] = 0; } a[i] = 0; }
void ok_macro_limit(int i) { char a[10]; if (i >= 0 && i < LIMIT) { a[i] = 0; } }
void ok_macro_read(int i) { char a[10]; int j; if (i >= 0 && i < 10) { j = READ(i); a[i] = (char) j; } }

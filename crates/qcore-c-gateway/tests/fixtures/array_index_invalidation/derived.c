/* SPDX-License-Identifier: Apache-2.0 */
/* Card ARRAY-BOUNDS-INDEX-INVALIDATION, second merge with main: a shift, an */
/* unequal endpoint, a contract's return and out range, a constant return, a */
/* member store, a division loop, a flag, a small set of values and the unit's */
/* own write summaries. One function per line; `bad_*` may leave its array or */
/* read an uninitialized variable, `ok_*` may not. */
typedef int jmp_buf[64];
struct o { int n; };
struct c { signed char n; };
struct b { int n : 3; unsigned u : 1; };
struct v { volatile int moving; };
struct m { int n; char buf[4]; };
int setjmp(jmp_buf env);
int cond(void);
void other(void);
void sink(int x);
void seti(int *p);
void setm(struct o *p);
void keep(char *p);
int pure(int x);
int seven_or_less(void);
void out_seven(int *p);
int write_byte(char *out);
int own_range(void) { return 50; }
int own_old(p) int p; { return p; }
void own_out(int *p) { *p = 50; }
int recv(int fd, void *buf, __SIZE_TYPE__ n, int flags);
int flb_pipe_r(int fd, void *buf, __SIZE_TYPE__ n) { return (int) n; }
int g;
int *gq;
char *gp;
jmp_buf env;
static int seven(int *p) { *p = 1; return 7; }

/* shift. */
void ok_shift(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; a[i >> 2] = 0; }
void ok_shift_exposed(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = 28; a[i >> 2] = 0; }
void ok_shift_call(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; other(); a[i >> 2] = 0; }
void bad_shift_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = 28; other(); a[i >> 2] = 0; }
void bad_shift_store(void) { char a[8]; int i; int w; int k; unsigned q; int *p = &i; i = 28; *p = 90; a[i >> 2] = 0; }
void bad_shift_loop(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; while (cond()) { a[i >> 2] = 0; i += 90; } }
void bad_shift_loop_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = 28; while (cond()) { a[i >> 2] = 0; other(); } }
void bad_shift_goto(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; again: a[i >> 2] = 0; i = 90; if (cond()) { goto again; } }
void bad_shift_goto_in(void) { char a[8]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } i = 28; in: a[i >> 2] = 0; }
void bad_shift_case(int s) { char a[8]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { i = 28; case 2: a[i >> 2] = 0; } } }
void bad_shift_static(void) { char a[8]; static int i; int w; int k; unsigned q; i = 28; bad_shift_static(); a[i >> 2] = 0; }
void bad_shift_asm(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; __asm__("" : "=r"(i)); a[i >> 2] = 0; }
void bad_shift_setjmp(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; setjmp(env); a[i >> 2] = 0; i = 90; other(); }
void bad_shift_atomic(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; __atomic_store_n(&i, 90, 5); a[i >> 2] = 0; }
void bad_shift_step(void) { char a[8]; int i; int w; int k; unsigned q; i = 28; i += 90; a[i >> 2] = 0; }
void bad_shift_volatile(void) { char a[8]; volatile int i; int w; int k; unsigned q; i = 28; a[i >> 2] = 0; }

/* unequal. */
void ok_unequal(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } a[i] = 0; }
void ok_unequal_exposed(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } a[i] = 0; }
void ok_unequal_call(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } other(); a[i] = 0; }
void bad_unequal_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } other(); a[i] = 0; }
void bad_unequal_store(void) { char a[8]; int i; int w; int k; unsigned q; int *p = &i; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } *p = 90; a[i] = 0; }
void bad_unequal_loop(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } while (cond()) { a[i] = 0; i += 90; } }
void bad_unequal_loop_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } while (cond()) { a[i] = 0; other(); } }
void bad_unequal_goto(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_unequal_goto_in(void) { char a[8]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } in: a[i] = 0; }
void bad_unequal_case(int s) { char a[8]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { i = cond(); if (i < 0 || i > 8) { break; } if (i == 8) { break; } case 2: a[i] = 0; } } }
void bad_unequal_static(void) { char a[8]; static int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } bad_unequal_static(); a[i] = 0; }
void bad_unequal_asm(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } __asm__("" : "=r"(i)); a[i] = 0; }
void bad_unequal_setjmp(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } setjmp(env); a[i] = 0; i = 90; other(); }
void bad_unequal_atomic(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_unequal_step(void) { char a[8]; int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } i += 90; a[i] = 0; }
void bad_unequal_volatile(void) { char a[8]; volatile int i; int w; int k; unsigned q; i = cond(); if (i < 0 || i > 8) { return; } if (i == 8) { return; } a[i] = 0; }

/* ret_range. */
void ok_ret_range(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); a[i] = 0; }
void ok_ret_range_exposed(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven_or_less(); a[i] = 0; }
void ok_ret_range_call(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); other(); a[i] = 0; }
void bad_ret_range_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven_or_less(); other(); a[i] = 0; }
void bad_ret_range_store(void) { char a[8]; int i; int w; int k; unsigned q; int *p = &i; i = seven_or_less(); *p = 90; a[i] = 0; }
void bad_ret_range_loop(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); while (cond()) { a[i] = 0; i += 90; } }
void bad_ret_range_loop_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven_or_less(); while (cond()) { a[i] = 0; other(); } }
void bad_ret_range_goto(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_ret_range_goto_in(void) { char a[8]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } i = seven_or_less(); in: a[i] = 0; }
void bad_ret_range_case(int s) { char a[8]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { i = seven_or_less(); case 2: a[i] = 0; } } }
void bad_ret_range_static(void) { char a[8]; static int i; int w; int k; unsigned q; i = seven_or_less(); bad_ret_range_static(); a[i] = 0; }
void bad_ret_range_asm(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); __asm__("" : "=r"(i)); a[i] = 0; }
void bad_ret_range_setjmp(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); setjmp(env); a[i] = 0; i = 90; other(); }
void bad_ret_range_atomic(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_ret_range_step(void) { char a[8]; int i; int w; int k; unsigned q; i = seven_or_less(); i += 90; a[i] = 0; }
void bad_ret_range_volatile(void) { char a[8]; volatile int i; int w; int k; unsigned q; i = seven_or_less(); a[i] = 0; }

/* out_range. */
void ok_out_range(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); a[i] = 0; }
void ok_out_range_exposed(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); out_seven(&i); a[i] = 0; }
void bad_out_range_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); out_seven(&i); other(); a[i] = 0; }
void bad_out_range_store(void) { char a[8]; int i; int w; int k; unsigned q; int *p = &i; out_seven(&i); *p = 90; a[i] = 0; }
void bad_out_range_loop(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); while (cond()) { a[i] = 0; i += 90; } }
void bad_out_range_loop_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); out_seven(&i); while (cond()) { a[i] = 0; other(); } }
void bad_out_range_goto(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_out_range_goto_in(void) { char a[8]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } out_seven(&i); in: a[i] = 0; }
void bad_out_range_case(int s) { char a[8]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { out_seven(&i); case 2: a[i] = 0; } } }
void bad_out_range_static(void) { char a[8]; static int i; int w; int k; unsigned q; out_seven(&i); bad_out_range_static(); a[i] = 0; }
void bad_out_range_asm(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); __asm__("" : "=r"(i)); a[i] = 0; }
void bad_out_range_setjmp(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); setjmp(env); a[i] = 0; i = 90; other(); }
void bad_out_range_atomic(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_out_range_step(void) { char a[8]; int i; int w; int k; unsigned q; out_seven(&i); i += 90; a[i] = 0; }

/* const_return. */
void ok_const_return(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); a[i] = 0; }
void ok_const_return_exposed(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven(&w); a[i] = 0; }
void ok_const_return_call(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); other(); a[i] = 0; }
void bad_const_return_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven(&w); other(); a[i] = 0; }
void bad_const_return_store(void) { char a[8]; int i; int w; int k; unsigned q; int *p = &i; i = seven(&w); *p = 90; a[i] = 0; }
void bad_const_return_loop(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); while (cond()) { a[i] = 0; i += 90; } }
void bad_const_return_loop_call(void) { char a[8]; int i; int w; int k; unsigned q; seti(&i); i = seven(&w); while (cond()) { a[i] = 0; other(); } }
void bad_const_return_goto(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_const_return_goto_in(void) { char a[8]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } i = seven(&w); in: a[i] = 0; }
void bad_const_return_case(int s) { char a[8]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { i = seven(&w); case 2: a[i] = 0; } } }
void bad_const_return_static(void) { char a[8]; static int i; int w; int k; unsigned q; i = seven(&w); bad_const_return_static(); a[i] = 0; }
void bad_const_return_asm(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); __asm__("" : "=r"(i)); a[i] = 0; }
void bad_const_return_setjmp(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); setjmp(env); a[i] = 0; i = 90; other(); }
void bad_const_return_atomic(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_const_return_step(void) { char a[8]; int i; int w; int k; unsigned q; i = seven(&w); i += 90; a[i] = 0; }
void bad_const_return_volatile(void) { char a[8]; volatile int i; int w; int k; unsigned q; i = seven(&w); a[i] = 0; }

/* addend. */
void ok_addend(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } a[i] = 0; }
void ok_addend_exposed(void) { char a[5]; int i; int w; int k; unsigned q; seti(&i); k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } a[i] = 0; }
void ok_addend_call(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } other(); a[i] = 0; }
void bad_addend_call(void) { char a[5]; int i; int w; int k; unsigned q; seti(&i); k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } other(); a[i] = 0; }
void bad_addend_store(void) { char a[5]; int i; int w; int k; unsigned q; int *p = &i; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } *p = 90; a[i] = 0; }
void bad_addend_loop(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } while (cond()) { a[i] = 0; i += 90; } }
void bad_addend_loop_call(void) { char a[5]; int i; int w; int k; unsigned q; seti(&i); k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } while (cond()) { a[i] = 0; other(); } }
void bad_addend_goto(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_addend_goto_in(void) { char a[5]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } in: a[i] = 0; }
void bad_addend_case(int s) { char a[5]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { k = 3; i = cond(); if (i < 0 || i + k >= 8) { break; } case 2: a[i] = 0; } } }
void bad_addend_static(void) { char a[5]; static int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } bad_addend_static(); a[i] = 0; }
void bad_addend_asm(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } __asm__("" : "=r"(i)); a[i] = 0; }
void bad_addend_setjmp(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } setjmp(env); a[i] = 0; i = 90; other(); }
void bad_addend_atomic(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_addend_step(void) { char a[5]; int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } i += 90; a[i] = 0; }
void bad_addend_volatile(void) { char a[5]; volatile int i; int w; int k; unsigned q; k = 3; i = cond(); if (i < 0 || i + k >= 8) { return; } a[i] = 0; }

/* radix. */
void ok_radix(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } a[i] = 0; }
void ok_radix_call(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } other(); a[i] = 0; }
void bad_radix_call(void) { char a[9]; int i; int w; int k; unsigned q; seti(&i); q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } other(); a[i] = 0; }
void bad_radix_store(void) { char a[9]; int i; int w; int k; unsigned q; int *p = &i; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } *p = 90; a[i] = 0; }
void bad_radix_loop(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } while (cond()) { a[i] = 0; i += 90; } }
void bad_radix_loop_call(void) { char a[9]; int i; int w; int k; unsigned q; seti(&i); q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } while (cond()) { a[i] = 0; other(); } }
void bad_radix_goto(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } again: a[i] = 0; i = 90; if (cond()) { goto again; } }
void bad_radix_goto_in(void) { char a[9]; int i; int w; int k; unsigned q; i = 90; if (cond()) { goto in; } q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } in: a[i] = 0; }
void bad_radix_case(int s) { char a[9]; int i; int w; int k; unsigned q; i = 90; k = 90; switch (s) { case 1: { q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } case 2: a[i] = 0; } } }
void bad_radix_static(void) { char a[9]; static int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } bad_radix_static(); a[i] = 0; }
void bad_radix_asm(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } __asm__("" : "=r"(i)); a[i] = 0; }
void bad_radix_setjmp(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } setjmp(env); a[i] = 0; i = 90; other(); }
void bad_radix_atomic(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } __atomic_store_n(&i, 90, 5); a[i] = 0; }
void bad_radix_step(void) { char a[9]; int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } i += 90; a[i] = 0; }
void bad_radix_volatile(void) { char a[9]; volatile int i; int w; int k; unsigned q; q = (unsigned) cond(); i = 0; while (q != 0) { q /= 16; i++; } a[i] = 0; }

/* Shifts and their types. */
void ok_shift_type(unsigned x) { char a[16]; a[x >> 28] = 0; }
void ok_shift_type_after_call(void) { char a[16]; unsigned x; seti((int *) &x); x = 3; other(); a[x >> 28] = 0; }
void bad_shift_signed(int x) { char a[16]; a[x >> 28] = 0; }
void bad_shift_wide(__UINT64_TYPE__ x) { char a[16]; a[x >> 28] = 0; }
void bad_shift_cast(int x) { char a[8]; if (x < 8) { a[(unsigned) x >> 1] = 0; } }
void bad_shift_whole(unsigned x) { char a[1]; a[x >> 32] = 0; }
void bad_shift_precedence(void) { char a[4]; int x = 15; a[x >> 2 + 1 - 2] = 0; }
void bad_shift_in_bound(unsigned x) { char a[8]; int n = -1; if (n < (x >> 1u)) { a[n] = 0; } }
void bad_shift_write_in_bound(int x) { char a[8]; if (x >= 0 && x < 16) { a[(x = 90) >> 1] = 0; } }

/* Values and conversions. */
void bad_cast_signed_char(void) { char a[101]; int x = 200; a[(signed char) x - 100] = 0; }
void bad_cast_unsigned_char(void) { char a[200]; int x = 300; a[x - 0 - (unsigned char) x + 0] = 0; }
void bad_cast_step(void) { char a[256]; int i = 255; a[(unsigned char) i++ + 1] = 0; }
void bad_cast_literal(int x) { char a[97]; if (x >= 0 && x < 9) { a[(unsigned char) 'a' + x] = 0; } }
void bad_mask_remainder(int x) { char a[3]; a[7 & x % 4] = 0; }
void bad_conditional_bound(unsigned c) { char a[5]; int n = -1; if (n < (c > 0u ? 4 : 5)) { a[n] = 0; } }
void bad_unequal_far(int i) { char a[8]; if (i < 0 || i > 8) { return; } if (i != 3) { a[i] = 0; } }
void bad_unequal_write(int i) { char a[8]; if (i < 0 || i > 8) { return; } if (i++ != 8) { a[i] = 0; } }
void bad_addend_unsigned(unsigned k) { char a[8]; int i = 3; if (k + i < 8) { a[k] = 0; } }
void bad_addend_changed(int k) { char a[8]; int i = 1; if (k < 0 || k + i >= 8) { return; } i = 5; a[k + i] = 0; }
void bad_or_write(int i) { char a[4]; if (i < 0) { return; } if (i < 4 || (i = 90)) { a[i] = 0; } }
void bad_or_call(void) { char a[4]; int i; seti(&i); if (i < 0) { return; } if (i < 4 || cond()) { other(); a[i] = 0; } }
void bad_and_write(int i) { char a[4]; if (i < 0) { return; } if (!(i >= 4 && (i = 90))) { a[i] = 0; } }
void bad_ret_range_defined(void) { char a[8]; a[own_range()] = 0; }
void bad_ret_range_old(void) { char a[8]; a[own_old(50)] = 0; }
void bad_out_range_defined(void) { char a[8]; int i; own_out(&i); a[i] = 0; }
void bad_out_range_volatile(void) { char a[8]; volatile int i; out_seven((int *) &i); a[i] = 0; }
void bad_out_range_volatile_plain(void) { char a[8]; volatile int i; out_seven(&i); a[i] = 0; }
void bad_out_range_part(void) { char a[8]; __INT64_TYPE__ i = -1; out_seven((int *) &i); a[i] = 0; }
void bad_shift_negative(int i) { char a[8]; if (i > 28) { return; } a[i >> 2] = 0; }
void bad_loose_product(void) { char a[8]; int i = 0; a[8 + 1 * i] = 0; }
void bad_const_case(int s) { char a[4]; switch (s) { case 0: other(); const int n = 3; case 1: a[n] = 0; } }
void bad_const_goto(int s) { char a[4]; if (s) { goto in; } const int n = 3; in: a[n] = 0; }
void ok_const(int s) { char a[4]; const int n = 3; switch (s) { case 0: other(); case 1: a[n] = 0; } }

/* Members. */
void ok_member(void) { char a[4]; struct o s; s.n = 3; if (s.n >= 0 && s.n < 4) { a[s.n] = 0; } }
void bad_member_wraps(void) { char a[201]; struct c s; s.n = 456; a[s.n] = 0; }
void bad_member_call(void) { char a[4]; struct o s; setm(&s); s.n = 3; other(); a[s.n] = 0; }
void bad_member_store(void) { char a[4]; struct o s; struct o *p = &s; s.n = 3; p->n = 90; a[s.n] = 0; }
void bad_member_copy(struct o t) { char a[4]; struct o s; s.n = 3; s = t; a[s.n] = 0; }
void bad_member_loop(void) { char a[4]; struct o s; s.n = 3; while (cond()) { a[s.n] = 0; s.n += 90; } }
void bad_member_goto(void) { char a[4]; struct o s; s.n = 3; again: a[s.n] = 0; s.n = 90; if (cond()) { goto again; } }
void bad_member_asm(void) { char a[4]; struct o s; s.n = 3; __asm__("" : "=m"(s)); a[s.n] = 0; }
void bad_member_volatile(void) { char a[4]; struct v s; s.moving = 3; a[s.moving] = 0; }
void bad_member_static(void) { char a[4]; static struct o s; s.n = 3; bad_member_static(); a[s.n] = 0; }
void bad_member_pointee_call(struct o *p) { char a[4]; p->n = 3; other(); a[p->n] = 0; }
void bad_member_pointee_store(struct o *p, int *q) { char a[4]; p->n = 3; *q = 90; a[p->n] = 0; }
void bad_member_pointee_moved(struct o *p, struct o *q) { char a[4]; p->n = 3; p = q; a[p->n] = 0; }
void bad_member_narrow(void) { char a[201]; struct c s; s.n = 200; a[s.n] = 0; }
void bad_member_bits(void) { char a[8]; struct b s; s.n = 7; a[s.n] = 0; }
void bad_member_decays(void) { char a[4]; struct m s; keep(s.buf); s.n = 3; other(); a[s.n] = 0; }

/* The passes of a division loop. */
void ok_radix_body(unsigned p) { unsigned q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q /= 10; } }
void bad_radix_one_more(unsigned p) { unsigned q = p; char a[9]; int i = 0; while (q != 0) { a[i++] = 0; q /= 10; } }
void bad_radix_char_counter(__UINT64_TYPE__ p) { __UINT64_TYPE__ q = p; char a[200]; signed char i = 100; while (q != 0) { a[i] = 0; i++; q /= 2; } a[i] = 0; }
void bad_radix_body_asm(unsigned p) { unsigned q = p; char a[10]; int i = 0; while (q != 0) { __asm__("" : "=r"(i)); a[i++] = 0; q /= 10; } }
void bad_radix_step_asm(unsigned p) { unsigned q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q /= 10; __asm__("" : "=r"(q)); } }
void bad_radix_body_setjmp(unsigned p) { unsigned q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q /= 10; setjmp(env); } }
void bad_radix_body_call(unsigned p) { unsigned q = p; char a[10]; int i; seti(&i); i = 0; while (q != 0) { other(); a[i++] = 0; q /= 10; } }
void bad_radix_wide_step(int p) { int q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q = (int) ((__UINT64_TYPE__) q / 10); } }
void bad_radix_wide_operand(int p) { int q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q = (__UINT64_TYPE__) q / 10; } }
void bad_radix_wide_compound(int p) { int q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; q /= (__UINT64_TYPE__) 10; } }
void bad_radix_volatile_source(void) { char a[10]; volatile unsigned q = 9; int i = 0; while (q != 0) { a[i++] = 0; q /= 10; } }
void bad_radix_two_counters(unsigned p) { unsigned q = p; char a[10]; int i = 0; while (q != 0) { a[i++] = 0; if (cond()) { i++; } q /= 10; } }

/* A flag that says a variable is initialized. */
void ok_init_mark(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } if (f) { sink(x); } }
void ok_init_mark_call(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } other(); if (f) { sink(x); } }
void bad_init_mark_store(void) { int x; int f = 0; int *p = &f; if (cond()) { x = 1; f = 1; } *p = 1; if (f) { sink(x); } }
void bad_init_mark_call(void) { int x; int f = 0; seti(&f); f = 0; if (cond()) { x = 1; f = 1; } other(); if (f) { sink(x); } }
void bad_init_mark_asm(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } __asm__("" : "=r"(f)); if (f) { sink(x); } }
void bad_init_mark_step(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } f++; if (f) { sink(x); } }
void bad_init_mark_loop(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } while (cond()) { f = pure(1); } if (f) { sink(x); } }
void bad_init_mark_label(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } if (cond()) { f = pure(2); goto in; } in: if (f) { sink(x); } }
void bad_init_mark_setjmp(void) { int x; int f = 0; if (cond()) { x = 1; f = 1; } other(); if (setjmp(env)) { f = pure(1); } if (f) { sink(x); } }
void bad_init_mark_volatile(void) { int x; volatile int f = 0; if (cond()) { x = 1; f = 1; } if (f) { sink(x); } }
void bad_init_mark_bits_compared(void) { int x; struct b s; if (cond()) { s.u = 2; } else { x = 1; s.u = 0; } if (s.u == 0) { sink(x); } }
void bad_init_mark_bits(void) { int x; struct b s; if (cond()) { s.u = 2; } else { x = 1; s.u = 0; } if (!s.u) { sink(x); } }
void bad_init_mark_narrow(void) { int x; signed char f; if (cond()) { f = (signed char) 256; } else { x = 1; f = 0; } if (!f) { sink(x); } }
void bad_init_mark_decays(void) { int x; struct m s; keep(s.buf); s.n = 0; if (cond()) { x = 1; s.n = 1; } other(); if (s.n) { sink(x); } }
void ok_init_mark_member(void) { int x; struct o s; s.n = 0; if (cond()) { x = 1; s.n = 1; } if (s.n) { sink(x); } }
void bad_init_formal_moved(struct o *p, struct o t) { int x; struct o s; s.n = cond(); p = &s; if (p->n) { x = 1; } s = t; if (p->n) { sink(x); } }
void bad_init_compared_cast(int f) { int x; if ((signed char) f == 44) { x = 1; } if (f == 300) { sink(x); } if (f == 44) { sink(x); } if ((unsigned char) f == 44) { sink(x); } }
void bad_init_compared_literal(int f) { int x; if (f == (signed char) 300) { x = 1; } if (f == 300) { sink(x); } }
void bad_init_for_condition(int n) { int x; int i; if (n) { x = 1; } for (i = 0; (n = 1) && n && i < 2; i++) { sink(x); } }
void bad_init_for_condition_assigned(int n, int k) { int x; if (n) { x = 1; } for (; (n = k); k--) { sink(x); } }
void bad_init_for_condition_compared(int n, int k) { int x; if (n) { x = 1; } for (; (n = k) != 0; k--) { sink(x); } }

/* A small set of values stored through `&x`. */
static char *pick(int *kind, int k) { if (k == 1) { *kind = 2; return gp; } if (k == 2) { *kind = 4; return gp; } return 0; }
static char *pick_two(int *kind, int *more, int k) { *kind = 2; *more = 5; if (k) { return gp; } return 0; }
static char *pick_step(int *kind, int k) { *kind = 2; (*kind)++; if (k) { return gp; } return 0; }
static char *pick_add(int *kind, int k) { *kind = 2; *kind += 3; if (k) { return gp; } return 0; }
static char *pick_atomic(int *kind, int k) { *kind = 2; __atomic_store_n(gq, 9, 5); if (k) { return gp; } return 0; }
static char *pick_global(int *kind, int k) { *kind = 2; g = 9; if (k) { return gp; } return 0; }
static char *pick_wide(int *kind, int k) { *kind = 4294967298; if (k) { return gp; } return 0; }
static char *pick_narrow(signed char *kind, int k) { *kind = (signed char) 258; if (k) { return gp; } return 0; }
void ok_init_pick(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_call(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } other(); if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_store(int k) { int x; char *r = 0; int kind; int *q = &kind; r = pick(&kind, k); if (!r) { return; } *q = 9; if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_step(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } kind++; if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_asm(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } __asm__("" : "=r"(kind)); if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_atomic(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } __atomic_store_n(&kind, 9, 5); if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_label(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } if (cond()) { kind = 9; goto in; } in: if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_volatile(int k) { int x; char *r = 0; volatile int kind; r = pick((int *) &kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_loop(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } while (cond()) { int y; if (kind == 2) { y = 1; } else if (kind == 4) { y = 2; } sink(y); kind = 9; } }
void bad_init_pick_back(int k) { int y; char *r = 0; int kind; r = pick(&kind, k); if (!r) { return; } again: if (kind == 2) { y = 1; } else if (kind == 4) { y = 2; } sink(y); kind = 9; if (cond()) { goto again; } }
void bad_init_pick_result(int k) { int x; char *r = 0; int kind; r = pick(&kind, k); r = gp; if (!r) { return; } if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_case(int k) { int x; char *r = 0; int kind; kind = 9; switch (k) { case 1: { r = pick(&kind, k); if (!r) { break; } case 2: if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); } } }
void bad_init_pick_same(int k) { int x; char *r = 0; int kind; r = pick_two(&kind, &kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_through_step(int k) { int x; char *r = 0; int kind; r = pick_step(&kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_through_add(int k) { int x; char *r = 0; int kind; r = pick_add(&kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_through_atomic(int k) { int x; char *r = 0; int kind; gq = &kind; r = pick_atomic(&kind, k); if (!r) { return; }  if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_through_global(int k) { int x; char *r = 0; r = pick_global(&g, k); if (!r) { return; } int kind = g; if (kind == 2) { x = 1; } else if (kind == 4) { x = 2; } sink(x); }
void bad_init_pick_wide(int k) { int x; char *r = 0; int kind; r = pick_wide(&kind, k); if (!r) { return; } if (kind == 2) { sink(x); } }
void bad_init_pick_narrow(int k) { int x; char *r = 0; signed char kind; r = pick_narrow(&kind, k); if (!r) { return; } if (kind == 258) { x = 1; } sink(x); }

/* What a function of the unit says it writes. */
static int part(int *out, int k) { if (k) { *out = 1; return 0; } return -1; }
static int whole(int *out, int k) { int r; r = part(out, k); return r; }
static int whole_step(int *out, int k) { int r; r = part(out, k); r++; return r; }
static int whole_add(int *out, int k) { int r; r = part(out, k); r += 1; return r; }
static int whole_loop(int *out, int k) { int r; r = part(out, k); while (cond()) { r = 0; } return r; }
static int whole_for(int *out, int k) { int r; r = part(out, k); for (int i = 0; i < 2; i++) { r++; } return r; }
static int whole_store(int *out, int k) { int r; int *p = &r; r = part(out, k); *p = 0; return r; }
static int whole_call(int *out, int k) { int r; seti(&r); r = part(out, k); other(); return r; }
static int whole_static(int *out, int k) { static int r; r = part(out, k); other(); return r; }
static int whole_asm(int *out, int k) { int r; r = part(out, k); __asm__("" : "=r"(r)); return r; }
static int whole_volatile(int *out, int k) { volatile int r; r = part(out, k); return r; }
static int whole_and(int *out, int k) { k && (*out = 1); return 0; }
static int whole_choice(int *out, int k) { return k ? (*out = 1) : 0; }
static int whole_byte(int *out, int k) { if (k) { return 1; } *(char *) out = 1; return 0; }
static int byte_of(char *out) { *out = 1; return 0; }
static int whole_byte_forwarded(int *out, int k) { if (k) { return 1; } byte_of((char *) out); return 0; }
static int whole_byte_library(int *out, int k) { int r; if (k) { return 1; } r = write_byte((char *) out); return r; }
static int whole_library(char *out, int k) { int r; if (k) { return 1; } r = write_byte(out); return r; }
static int whole_wrap_int(int *out, int k) { if (k) { return 4294967296; } *out = 1; return 0; }
static signed char whole_wrap(int *out, int k) { if (k) { return 256; } *out = 1; return 0; }
static signed char whole_narrow(int *out, int k) { if (k) { return (signed char) 257; } *out = 1; return 1; }
void ok_init_whole(int k) { int x; if (whole(&x, k) == 0) { sink(x); } }
void bad_init_mark_status(int k) { int x; int f = 1; gq = &f; if (cond()) { f = whole(&x, k); other(); } if (!f) { sink(x); } }
void bad_init_mark_status_store(int k, int *p) { int x; int f = 1; if (cond()) { p = &f; f = whole(&x, k); *p = 0; } if (!f) { sink(x); } }
void ok_init_mark_status(int k) { int x; int f = 1; if (cond()) { f = whole(&x, k); other(); } if (!f) { sink(x); } }
void bad_init_whole_unchecked(int k) { int x; whole(&x, k); sink(x); }
void bad_init_whole_step(int k) { int x; if (whole_step(&x, k) == 0) { sink(x); } }
void bad_init_whole_add(int k) { int x; if (whole_add(&x, k) == 0) { sink(x); } }
void bad_init_whole_loop(int k) { int x; if (whole_loop(&x, k) == 0) { sink(x); } }
void bad_init_whole_for(int k) { int x; if (whole_for(&x, k) == 0) { sink(x); } }
void bad_init_whole_store(int k) { int x; if (whole_store(&x, k) == 0) { sink(x); } }
void bad_init_whole_call(int k) { int x; if (whole_call(&x, k) == 0) { sink(x); } }
void bad_init_whole_static(int k) { int x; if (whole_static(&x, k) == 0) { sink(x); } }
void bad_init_whole_asm(int k) { int x; if (whole_asm(&x, k) == 0) { sink(x); } }
void bad_init_whole_volatile(int k) { int x; if (whole_volatile(&x, k) == 0) { sink(x); } }
void bad_init_whole_and(int k) { int x; if (whole_and(&x, k) == 0) { sink(x); } }
void bad_init_whole_choice(int k) { int x; if (whole_choice(&x, k) == 0) { sink(x); } }
void bad_init_whole_wrap_int(int k) { int x; if (whole_wrap_int(&x, k) == 0) { sink(x); } }
void ok_init_whole_library(int k) { char x; if (whole_library(&x, k) == 0) { sink(x); } }
void bad_init_whole_byte(int k) { int x; if (whole_byte(&x, k) == 0) { sink(x); } }
void bad_init_whole_byte_forwarded(int k) { int x; if (whole_byte_forwarded(&x, k) == 0) { sink(x); } }
void bad_init_whole_byte_library(int k) { int x; if (whole_byte_library(&x, k) == 0) { sink(x); } }
void bad_init_whole_wrap(int k) { int x; if (whole_wrap(&x, k) == 0) { sink(x); } }
void bad_init_whole_narrow(int k) { int x; if (whole_narrow(&x, k) == 1) { sink(x); } }

/* A read repeated until the object is whole. */
void ok_init_accumulated(int fd) { int x; int n; __SIZE_TYPE__ at = 0; while (1) { n = recv(fd, (char *) &x + at, sizeof(x) - at, 0); if (n <= 0) { break; } at += n; if (at != sizeof(x)) { continue; } at = 0; sink(x); } }
void bad_init_accumulated_defined(int fd) { int x; int n; __SIZE_TYPE__ at = 0; while (1) { n = flb_pipe_r(fd, (char *) &x + at, sizeof(x) - at); if (n <= 0) { break; } at += n; if (at != sizeof(x)) { continue; } at = 0; sink(x); } }
void bad_init_accumulated_short(int fd) { int x; int n; __SIZE_TYPE__ at = 0; while (1) { n = recv(fd, (char *) &x + at, sizeof(x) - at, 0); if (n <= 0) { other(); } at += n; if (at != sizeof(x)) { continue; } at = 0; sink(x); } }

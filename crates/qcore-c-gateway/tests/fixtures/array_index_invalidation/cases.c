/* Card ARRAY-BOUNDS-INDEX-INVALIDATION. Each function writes one array.
 * `bad_*`: the index may be out of bounds, so neither reader may call it Safe.
 * `ok_*`: the index is in bounds and nothing may change it. */
typedef __SIZE_TYPE__ size_t;
struct o { unsigned int n; int s; };
struct arr { int idx[4]; unsigned int len; };
union u { int i; unsigned char b[4]; };
struct w { struct o in; struct o *p; };
struct vol { volatile unsigned int live; };
typedef volatile int live_int;
void seti(int *p);
void seto(struct o *p);
void setu(union u *p);
void setpp(int **p);
void other(void);
int cond(void);
__SIZE_TYPE__ strlen(const char *s);
int pure(int v);
int give(void);
void reg(void (*cb)(void *), void *arg);
void cb(void *arg);
int _setjmp(void *env);
void run(void *env);
extern int *gp;
extern int g;
extern struct o go;
extern _Atomic int ag;
static int sg;
static void bump_sg(void) { sg = 50; }

/* An event that is no assignment to the index. */
void bad_ptr_write(void) { char a[10]; int i = 3; int *p = &i; *p = 50; a[i] = 0; }
void bad_call_write(void) { char a[10]; int i = 3; seti(&i); a[i] = 0; }
void bad_call_in_init(void) { char a[10]; int i = 3; int r = (seti(&i), 1); a[i] = (char) r; }
void bad_call_in_condition(void) { char a[10]; int i = 3; if (pure((seti(&i), 1))) { a[i] = 0; } }
void bad_call_in_loop_condition(void) { char a[10]; int i = 3; while ((seti(&i), cond())) { a[i] = 0; } }
void bad_call_in_rhs(void) { char a[10]; int i = 3; a[i] = 0; a[i] = (seti(&i), 1); }
void bad_paren_address(void) { char a[10]; int i = 3; seti(&(i)); a[i] = 0; }
void bad_cast_address(void) { char a[10]; int i = 3; seti((int *) &i); a[i] = 0; }
void bad_ptr_incdec(void) { char a[10]; int i = 9; int *p = &i; (*p)++; a[i] = 0; }
void bad_ptr_compound(void) { char a[10]; int i = 9; int *p = &i; *p += 9; a[i] = 0; }
void bad_ptr_subscript(void) { char a[10]; int i = 9; int *p = &i; p[0] = 50; a[i] = 0; }
void bad_ptr_to_ptr(void) { char a[10]; int i = 9; int *p = &i; int **q = &p; **q = 50; a[i] = 0; }
void bad_stored_address(void) { char a[10]; int i = 3; gp = &i; other(); a[i] = 0; }
void bad_callback(void) { char a[10]; int i = 3; reg(cb, &i); i = 4; other(); a[i] = 0; }
void bad_loop_alias(void) { char a[10]; int i = 0; int *p = &i; while (cond()) { *p = 40; a[i] = 0; } }
void bad_loop_alias_after(void) { char a[10]; int i = 0; int *p = &i; while (cond()) { a[i] = 0; *p = 40; } }
void bad_loop_call_after(void) { char a[10]; int i = 0; while (cond()) { a[i] = 0; seti(&i); } }
void bad_do_alias(void) { char a[60]; int i = 0; int *p = &i; do { *p += 90; i++; a[i] = 0; } while (i < 3); }
void bad_do_alias_after(void) { char a[60]; int i = 0; int *p = &i; do { a[i] = 0; *p += 90; } while (cond()); }
void bad_for_alias(void) { char a[10]; int i; int *p = &i; for (i = 0; i < 10; i++) { *p += 5; a[i] = 0; } }
void bad_for_call(void) { char a[10]; int i; for (i = 0; i < 10; i++) { seti(&i); a[i] = 0; } }
void bad_nested_loop_alias(void) { char a[10]; int i = 0; int j; int *p = &i; for (j = 0; j < 4; j++) { while (cond()) { a[i] = 0; } *p = 40; } }
void bad_global_call(void) { char a[10]; if (g >= 0 && g < 10) { other(); a[g] = 0; } }
void bad_global_store(int *p) { char a[10]; if (g >= 0 && g < 10) { *p = 50; a[g] = 0; } }
void bad_static_global_call(void) { char a[10]; if (sg >= 0 && sg < 10) { bump_sg(); a[sg] = 0; } }
void bad_global_loop(void) { char a[10]; if (g >= 0 && g < 10) { while (cond()) { a[g] = 0; } } }
void bad_global_member_call(void) { char a[10]; if (go.n < 10) { other(); a[go.n] = 0; } }
void bad_static_local(void) { char a[10]; static int i = 3; a[i] = 0; i = 50; }
void bad_static_local_reenter(void) { char a[10]; static int i; if (i < 0 || i > 9) { return; } other(); a[i] = 0; }
void bad_volatile(void) { char a[10]; volatile int i = 3; a[i] = 0; }
void bad_volatile_guard(volatile unsigned int *p) { char a[10]; if (*p < 10) { a[*p] = 0; } }
void bad_volatile_param(volatile unsigned int n) { char a[10]; if (n < 10) { a[n] = 0; } }
void bad_volatile_member(struct vol *p) { char a[10]; if (p->live < 10) { a[p->live] = 0; } }
void bad_volatile_typedef(live_int i) { char a[10]; if (i >= 0 && i < 10) { a[i] = 0; } }
void bad_volatile_cast_store(void) { char a[10]; int i = 3; *(volatile int *) &i = 50; a[i] = 0; }
void bad_atomic(void) { char a[10]; if (ag >= 0 && ag < 10) { a[ag] = 0; } }
void bad_atomic_builtin(void) { char a[10]; int i = 3; __atomic_store_n(&i, 50, 0); a[i] = 0; }
void bad_asm_output(void) { char a[10]; int i = 3; __asm__("" : "=r"(i)); a[i] = 0; }
void bad_asm_volatile_output(void) { char a[10]; int i = 3; __asm__ volatile("" : "+r"(i) : : "memory"); a[i] = 0; }
void bad_asm_memory(struct o *p) { char a[10]; if (p->n < 10) { __asm__ volatile("" : : : "memory"); a[p->n] = 0; } }
void bad_setjmp(void *env) { char a[10]; int i = 3; if (_setjmp(env)) { a[i] = 0; return; } i = 50; run(env); }

/* Members, unions, arrays of indexes. */
void bad_member_call(struct o b) { char a[10]; if (b.n < 10) { seto(&b); a[b.n] = 0; } }
void bad_member_ptr_call(struct o *p) { char a[10]; if (p->n < 10) { seto(p); a[p->n] = 0; } }
void bad_member_other_call(struct o *p) { char a[10]; if (p->n < 10) { other(); a[p->n] = 0; } }
void bad_member_alias(struct o *p, struct o *q) { char a[10]; if (p->n < 10) { q->n = 50; a[p->n] = 0; } }
void bad_member_int_alias(struct o *p, unsigned int *q) { char a[10]; if (p->n < 10) { *q = 50; a[p->n] = 0; } }
void bad_member_named_alias(struct o b) { char a[10]; struct o *p = &b; if (p->n < 10) { b.n = 50; a[p->n] = 0; } }
void bad_member_plain_store(struct o *p) { char a[10]; if (p->n < 10) { p->n = 50; a[p->n] = 0; } }
void bad_member_rebind(struct o *p, struct o *q) { char a[10]; if (p->n < 10) { p = q; a[p->n] = 0; } }
void bad_member_advance(struct o *p) { char a[10]; if (p->n < 10) { p++; a[p->n] = 0; } }
void bad_member_whole_store(struct o b, struct o d) { char a[10]; if (b.n < 10) { b = d; a[b.n] = 0; } }
void bad_member_field_address(struct o b) { char a[10]; unsigned int *q = &b.n; if (b.n < 10) { *q = 50; a[b.n] = 0; } }
void bad_member_loop(struct o b) { char a[10]; if (b.n < 10) { while (cond()) { a[b.n] = 0; b.n += 5; } } }
void bad_member_inc(struct o b) { char a[10]; if (b.n < 10) { b.n++; a[b.n] = 0; } }
void bad_member_compound(struct o *p) { char a[10]; if (p->n < 10) { p->n += 9; a[p->n] = 0; } }
void bad_union_byte(union u v) { char a[10]; if (v.i >= 0 && v.i < 10) { v.b[1] = 9; a[v.i] = 0; } }
void bad_union_call(union u v) { char a[10]; if (v.i >= 0 && v.i < 10) { setu(&v); a[v.i] = 0; } }
void bad_index_array(int *t) { char a[10]; if (t[0] >= 0 && t[0] < 10) { t[0] = 50; a[t[0]] = 0; } }
void bad_index_member_array(struct arr *t) { char a[10]; if (t->idx[0] >= 0 && t->idx[0] < 10) { t->idx[0] = 50; a[t->idx[0]] = 0; } }
void bad_index_array_len(struct arr *t) { char a[10]; if (t->len < 10) { t->idx[0] = 50; other(); a[t->len] = 0; } }

/* Conversions and arithmetic that change the value. */
void bad_char_trunc(void) { char a[256]; signed char i = 200; a[i] = 0; }
void bad_char_assign(void) { char a[256]; signed char i; i = 200; a[i] = 0; }
void bad_narrow_var(int n) { char a[256]; if (n >= 0 && n < 200) { signed char i = n; a[i] = 0; } }
void bad_cast_narrow_index(int n) { char a[256]; if (n >= 0 && n < 200) { a[(signed char) n] = 0; } }
void bad_cast_guard(int n) { char a[10]; if ((unsigned char) n < 10) { a[n] = 0; } }
void bad_wide_guard(unsigned long long n) { char a[10]; if ((unsigned int) n < 10) { a[n] = 0; } }
void bad_wide_trunc(unsigned long long n) { char a[10]; int i = (int) n; if (n >= 10) { a[i] = 0; } }
void bad_signed_to_size(int n) { char a[10]; if (n < 10) { a[(size_t) n] = 0; } }
void bad_signed_to_size_var(int n) { char a[10]; if (n < 10) { size_t m = n; a[m] = 0; } }
void bad_half_range_guard(int n) { char a[10]; if (n < 3000000000u && n < 10) { a[n] = 0; } }
void bad_neg_to_unsigned(void) { char a[10]; unsigned int i = -1; a[i] = 0; }
void bad_unsigned_dec(void) { char a[10]; unsigned int i = 0; i--; a[i] = 0; }
void bad_unsigned_sub(unsigned int n) { char a[10]; if (n < 10) { unsigned int m = n - 5; a[m] = 0; } }
void bad_unsigned_sub_guard(unsigned int n) { char a[10]; if (n - 5 < 5) { a[n - 6] = 0; } }
void bad_unsigned_add_guard(unsigned int n) { char a[10]; if (n + 5 < 10) { a[n] = 0; } }
void bad_mul_wrap(unsigned int n) { char a[10]; if (n > 5) { return; } a[n * 2] = 0; }
void bad_uchar_inc(void) { char a[256]; signed char i = 127; i++; a[i] = 0; }
void bad_mixed_sign_ge(int i) { char a[10]; if (i >= 0u && i < 10) { a[i] = 0; } }
void bad_mixed_sign_gt(int i) { char a[10]; unsigned int z = 1; if (i > z && i < 10) { a[i] = 0; } }
void bad_mixed_sign_mod(int i) { char a[10]; a[i % 10] = 0; }
void bad_neg_only(int n) { char a[10]; if (n < 10) { a[n] = 0; } }
void bad_sizeof_wrap(size_t n) { char a[10]; char t[1]; if (n < sizeof(t) - 5) { a[n] = 0; } }
void bad_sizeof_wrap_le(size_t n) { char a[10]; char t[1]; if (n > sizeof(t) - 5) { return; } a[n] = 0; }
void bad_literal_wrap(size_t n) { char a[10]; if (n < 0u - 5) { a[n] = 0; } }
void bad_uchar_cmp(int n) { char a[10]; unsigned char u = 5; if (n < u) { a[n] = 0; } }

void bad_left_assoc_sub(int i) { char a[10]; if (i >= 0 && i < 9) { a[i - 1 - 2] = 0; } }
void bad_left_assoc_mix(int i) { char a[10]; if (i >= 5 && i < 10) { a[i - 2 + 3] = 0; } }
void bad_mul_div(int i) { char a[10]; if (i >= 0 && i < 10) { a[i * 3 / 2] = 0; } }
void bad_sizeof_sum(int n) { char a[10]; if (n > 0 && n < sizeof(a) - 2 + 5) { a[n] = 0; } }
void bad_mask_sum(int i) { char a[8]; a[(i & 7 + 1) - 1] = 0; }
void bad_or_mask(int i) { char a[8]; a[i | 15 & 7] = 0; }
void bad_product_of_sum(int i, int j) { char a[10]; if (i >= 0 && i < 4) { a[i + j * 2] = 0; } }
void bad_length_changed(char *s) { char a[10]; int len = strlen(s); if (len < 10) { s[len] = 'x'; len = strlen(s); a[len] = 0; } }
void bad_or_guard(int i) { char a[10]; if (i >= 0 && i < 10 || cond()) { a[i] = 0; } }
static signed char narrow_return(void) { return 200; }
void bad_static_return(void) { char a[256]; a[narrow_return()] = 0; }
static int narrow_local(int v) { signed char c = v; return c; }
void bad_static_helper(void) { char a[256]; a[narrow_local(200)] = 0; }
static int put_param(int i) { char a[10]; a[i] = 0; return 1; }
void call_put_param(void) { put_param(3); if (put_param(50)) { other(); } }

/* Scopes, compound writes and guards that say less than they seem. */
void bad_scope_shadow(int i) { char a[10]; { int i = 3; a[i] = 0; } a[i] = 0; }
void bad_for_shadow(int i) { char a[10]; for (int i = 0; i < 3; i++) { a[i] = 0; } a[i] = 0; }
void bad_array_shadow(int i) { char a[100]; { char a[10]; a[0] = 0; if (i >= 0 && i < 100) { a[i] = 0; } } }
void bad_array_shadow_out(int i) { char a[10]; { char a[100]; a[0] = 0; } if (i >= 0 && i < 100) { a[i] = 0; } }
void bad_if_shadow(int i) { char a[10]; if (cond()) { int i = 2; (void) i; } a[i] = 0; }
void bad_ternary_write(int i) { char a[10]; if (i >= 0 && i < 10) { cond() ? (i = 50) : 0; a[i] = 0; } }
void bad_nested_index(int i) { char a[10]; int m[4]; if (i >= 0 && i < 10) { m[0] = i++; a[i] = 0; } }
void bad_index_effect(int i) { char a[10]; char b[60]; if (i >= 0 && i < 10) { b[i = 50] = 0; a[i] = 0; } }
void bad_arg_effect(int i) { char a[10]; if (i >= 0 && i < 10) { pure(i = 50); a[i] = 0; } }
void bad_ptr_to_ptr_2(void) { char a[10]; int i = 3; int *p = &i; int **q = &p; **q = 50; a[i] = 0; }
void bad_struct_copy_ptr(struct o *p, struct o v) { char a[10]; if (p->n < 10) { *p = v; a[p->n] = 0; } }
void bad_nested_member(struct w *p, struct o v) { char a[10]; if (p->in.n < 10) { p->in = v; a[p->in.n] = 0; } }
void bad_nested_member_ptr(struct w x, struct o *q) { char a[10]; if (x.p->n < 10) { x.p = q; a[x.p->n] = 0; } }
void bad_member_ptr_of_local(struct w x) { char a[10]; if (x.p->n < 10) { other(); a[x.p->n] = 0; } }
void bad_minus_unsigned(unsigned int i) { char a[10]; if (i < 10) { a[i - 1] = 0; } }
void bad_not_guard(int i) { char a[10]; if (!(i >= 0 && i < 10)) { a[i] = 0; } }
void bad_ne_guard(int i) { char a[10]; if (i != 5) { a[i] = 0; } }
void bad_guard_or(int i) { char a[10]; if (i < 0 || i < 10) { a[i] = 0; } }
void bad_early_return_one(int i) { char a[10]; if (i < 0 && i >= 10) { return; } a[i] = 0; }
void bad_else(int i) { char a[10]; if (i >= 0 && i < 10) { other(); } else { a[i] = 0; } }
void bad_unsigned_cmp_neg(int i) { char a[10]; if (i < 10) { a[i] = 0; } }
void bad_unsigned_ge(unsigned int n, int i) { char a[10]; if (i > (int) n && i < 10u) { a[i + 9] = 0; } }
void bad_short_wrap(short s) { char a[10]; if (s >= 0) { s += 32767; if (s < 10) { a[s] = 0; } } }
void bad_uchar_inc_2(void) { char a[256]; unsigned char c = 255; int i; c++; i = c - 1; a[i] = 0; }
void bad_compound_shift(int i) { char a[10]; if (i >= 0 && i < 10) { i <<= 2; a[i] = 0; } }
void bad_compound_mul(int i) { char a[10]; if (i >= 0 && i < 10) { i *= 2; a[i] = 0; } }
void bad_size_down(__SIZE_TYPE__ n) { char a[10]; for (n = 5; n >= 0; n--) { a[n] = 0; } }
void bad_multi_decl(int n) { char a[10]; int i = 3, j = n; a[j] = 0; i = j; }
void bad_multi_decl_effect(void) { char a[10]; int i = 3, j = (i = 50); a[i] = 0; j = i; }
void bad_ptr_decl(int *p) { char a[10]; int i = *p; if (*p >= 0 && *p < 10) { a[i + 9] = 0; } }
void bad_else_if(int i) { char a[10]; if (i < 0) { return; } else if (i > 20) { return; } a[i] = 0; }
void bad_do_once(void) { char a[10]; int i = 9; do { i++; } while (0); a[i] = 0; }
void bad_while_zero_exit(int i) { char a[10]; while (i < 10) { if (cond()) { return; } i += 3; } a[i - 3] = 0; }
void bad_enum(int i) { enum { N = 20 }; char a[10]; if (i >= 0 && i < N) { a[i] = 0; } }
void bad_hex(int i) { char a[10]; if (i >= 0 && i < 0x10) { a[i] = 0; } }
void bad_octal(int i) { char a[10]; if (i >= 0 && i < 014) { a[i] = 0; } }
void bad_char_const(int i) { char a[10]; if (i >= 0 && i < 'z') { a[i] = 0; } }
void bad_switch_fall(int n) { char a[10]; int i = 0; switch (n) { case 1: i = 50; case 2: a[i] = 0; break; default: break; } }
void bad_switch_after(int n) { char a[10]; int i = 0; switch (n) { case 1: i = 50; break; default: i = 1; } a[i] = 0; }
void bad_switch_ret(int n) { char a[10]; int i = 50; switch (n) { case 1: i = 1; break; case 2: return; } a[i] = 0; }
void bad_if_scope(int i) { char a[10]; if (cond()) { int i = 3; a[i] = 0; } else { return; } a[i] = 0; }
void bad_if_array_scope(int i) { char a[10]; if (cond()) { char a[100]; a[0] = 0; } else { return; } if (i >= 0 && i < 100) { a[i] = 0; } }
void bad_loop_scope(int n) { char a[10]; int i = 3; int k; for (k = 0; k < n; k++) { a[i] = 0; i = 50; int i = 3; a[i] = 0; } }
void bad_break_scope(void) { char a[10]; int i = 3; while (cond()) { i = 50; int i = 3; a[i] = 0; break; } a[i] = 0; }
void ok_for_scope(void) { char a[10]; for (int i = 0; i < 10; i++) { a[i] = 0; } for (int i = 0; i < 5; i++) { a[i] = 0; } }
void ok_block_scope(int i) { char a[10]; if (i >= 0 && i < 10) { { int j = 50; (void) j; } a[i] = 0; } }

/* Loops and jumps. */
void bad_for_back(int n) { char a[10]; int i; for (i = 0; i < 10; i++) { a[i] = 0; if (n) { i = -20; } } }
void bad_for_or(int n) { char a[10]; int i; for (i = 0; i < 10 || n; i++) { a[i] = 0; } }
void bad_for_down_wrong(void) { char a[10]; int i; for (i = 0; i < 10; i--) { a[i] = 0; } }
void bad_for_minus_step(void) { char a[10]; int i; for (i = 0; i < 10; i += -20) { a[i] = 0; } }
void bad_for_var_step(int n) { char a[10]; int i; for (i = 0; i < 10; i += n) { a[i] = 0; } }
void bad_for_step_then_set(void) { char a[10]; int i; for (i = 0; i < 10; i++, i = -5) { a[i] = 0; } }
void bad_for_second_counter(int n) { char a[10]; int i; int j = 0; for (i = 0; i < n; i++, j++) { a[j] = 0; } }
void bad_for_short_wrap(void) { char a[32768]; short i; for (i = 0; i <= 32767; i++) { a[i] = 0; } }
void bad_for_schar_wrap(void) { char a[128]; signed char i; for (i = 0; i <= 127; i++) { a[i] = 0; } }
void bad_for_body_call(void) { char a[10]; int i; for (i = 0; i < 10; i++) { a[i] = 0; seti(&i); } }
void bad_for_increment_access(void) { char a[10]; int i; for (i = 0; i < 10; a[i] = 0) { i++; } }
void bad_for_increment_after_body(int n) { char a[10]; int i; int j = 0; for (i = 0; j < 10; a[j] = 0) { j = n; } }
void bad_for_increment_order(void) { char a[10]; int i; for (i = 0; i < 10; i++, a[i] = 0) { other(); } }
void bad_for_continue_value(int n) { char a[10]; int i; for (i = 0; i < 10; i++) { a[i] = 0; if (n) { i = -9; continue; } i = 3; } }
void ok_for_sum(void) { char a[16]; int i; for (i = 0; i < 8; i++) { a[i] = 0; a[8 + i] = 0; } }
void ok_for_inclusive(void) { char a[31]; int i; for (i = 0; i <= 30; i++) { a[i] = 0; } }
void ok_for_increment_access(void) { char a[11]; int i; for (i = 0; i < 10; i++, a[i] = 0) { other(); } }
void bad_comma_step(void) { char a[10]; int i = 9; i++, a[i] = 0; }
void bad_declared_step(void) { char a[10]; int i = 9; int j = i++, k = a[i]; }
void bad_ternary_step(void) { char a[10]; int i = 9; i++ ? a[i] = 0 : 0; }
void bad_and_step(void) { char a[10]; int i = 9; i++ && (a[i] = 0); }
void bad_switch_step(void) { char a[10]; int i = 9; switch (i++) { default: a[i] = 0; } }
void bad_if_step(void) { char a[10]; int i = 9; if (i++, cond()) { a[i] = 0; } }
void bad_for_condition_step(void) { char a[10]; int i; for (i = 9; i++, cond(); ) { a[i] = 0; } }
void ok_comma_step(void) { char a[10]; int i = 8; i++, a[i] = 0; }
void bad_goto_forward(int n) { char a[10]; int i = 3; if (n) { i = 50; goto out; } i = 4; out: a[i] = 0; }
void bad_goto_from_loop(int n) { char a[10]; int i = 3; int k; for (k = 0; k < n; k++) { i = k; if (cond()) { goto out; } } i = 0; out: a[i] = 0; }
void bad_goto_both_ways(int n) { char a[10]; int i = 3; if (n) { goto out; } out: a[i] = 0; i = 50; if (cond()) { goto out; } }
void bad_goto_scope(int n) { char a[10]; int i = 3; { i = 50; if (n) { int i = 3; a[i] = 0; goto out; } } i = 3; out: a[i] = 0; }
void bad_goto_two(int n) { char a[10]; int i = 50; if (n == 1) { goto one; } if (n == 2) { i = 3; goto two; } i = 4; one: other(); two: a[i] = 0; }
void ok_goto_cleanup(void) { char a[2]; int i; int n = 0; for (i = 0; i < 2; i++) { if (cond()) { goto done; } n++; } done: for (i = 0; i < n; i++) { a[i] = 0; } }
void bad_while_late(void) { char a[10]; int i = 0; while (cond()) { a[i] = 0; i++; } }
void bad_while_true(void) { char a[10]; int i = 0; while (1) { a[i] = 0; if (cond()) { break; } i++; } }
void bad_continue_late(int n) { char a[10]; int i = 0; int k = 0; for (i = 0; i < n; i++) { if (cond()) { k = 50; continue; } a[k] = 0; } }
void bad_break_changes_other(void) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { if (cond()) { k = 50; break; } } a[k] = 0; }
void bad_inner_loop(int n) { char a[10]; int i; int j; int k = 0; for (i = 0; i < 3; i++) { for (j = 0; j < n; j++) { k++; } } a[k] = 0; }
void bad_loop_doubles(int n) { char a[10]; int i; int k = 1; for (i = 0; i < n; i++) { a[k] = 0; k = k * 2; } }
void bad_loop_down(void) { char a[10]; int i = 9; while (cond()) { a[i] = 0; i--; } }
void bad_loop_bound_moves(void) { char a[10]; int i; int n = 10; for (i = 0; i < n; i++) { a[i] = 0; n++; } }
void bad_loop_swap(int n) { char a[10]; int i; int x = 0; int y = 50; for (i = 0; i < n; i++) { int t = x; a[x] = 0; x = y; y = t; } }
void bad_duff(int n) { char a[10]; int i = 3; switch (n) { case 0: do { i = 50; case 1: a[i] = 0; } while (cond()); } }
void bad_condition_access(void) { char a[10]; int i = 0; while (a[i] != 0) { i++; } }
void bad_member_counter_loop(struct o b, int n) { char a[10]; int i; if (b.n < 10) { for (i = 0; i < n; i++) { a[b.n] = 0; b.n++; } } }
void ok_loop_down(void) { char a[10]; int i; for (i = 9; i >= 0; i--) { a[i] = 0; } }
void ok_loop_break(void) { char a[10]; int i; for (i = 0; i < 9; i++) { if (cond()) { break; } } a[i] = 0; }
void bad_while_step(void) { char a[10]; int i = 0; while (cond()) { a[i] = 0; i++; } }
void bad_while_lower(unsigned int k) { char a[10]; unsigned int i = 5; while (cond()) { if (i < 10) { a[i - 5] = 0; } i = k; } }
void bad_for_lower(void) { char a[10]; int i; for (i = 0; i < 10; i++) { a[i] = 0; i -= 5; } }
void bad_nested_return(int k) { char a[10]; int i = 3; if (k) { if (cond()) return; i = 50; } a[i] = 0; }
void bad_nested_break(int k) { char a[10]; int i = 3; while (cond()) { if (k) { if (cond()) break; i = 50; } a[i] = 0; } }
void bad_maybe_inc(void) { char a[10]; int i = 0; if (cond()) { cond() && i++; a[i - 1] = 0; } }
void bad_inc_in_rhs(void) { char a[4]; int i = 3; int j = i++; a[i] = (char) j; }
void bad_while_assign(int k) { char a[10]; int i = 0; while (cond()) { a[i] = 0; i = k; } }
void bad_for_assign(int k) { char a[10]; int i = 0; int j; for (j = 0; j < 4; j++) { a[i] = 0; i = k; } }
void bad_for_step_other(int k) { char a[10]; int i = 0; int j; for (j = 0; j < 4; j++, i = k) { a[i] = 0; } }
void bad_after_loop(void) { char a[10]; int i; for (i = 0; i < 10; i++) { } a[i] = 0; }
void bad_after_while(void) { char a[10]; int i = 0; while (i < 10) { i++; } a[i] = 0; }
void bad_after_do(void) { char a[3]; int i = 0; do { i++; } while (i < 3); a[i] = 0; }
void bad_body_step(void) { char a[10]; int i; for (i = 0; i < 10; i++) { i += 5; a[i] = 0; } }
void bad_body_inc(void) { char a[10]; int i; for (i = 0; i < 10;) { i++; a[i] = 0; } }
void bad_do_nested(void) { char a[4]; int d = 0; do { while (cond()) { d++; } a[d] = 0; } while (d < 3); }
void bad_do_step(void) { char a[4]; int d = 0; do { d += 7; a[d] = 0; } while (d < 3); }
void bad_do_continue(void) { char a[4]; int d = 0; do { a[d] = 0; d++; if (cond()) { continue; } } while (cond()); }
void bad_break_value(void) { char a[10]; int i = 0; while (cond()) { if (cond()) { i = 50; break; } i = 3; } a[i] = 0; }
void bad_for_break_value(void) { char a[10]; int i = 0; int j; for (j = 0; j < 4; j++) { i = 50; if (cond()) { break; } i = 3; } a[i] = 0; }
void bad_continue_value(void) { char a[10]; int i = 0; while (cond()) { a[i] = 0; if (cond()) { i = 50; continue; } i = 3; } }
void bad_goto(int i) { char a[10]; if (i >= 0 && i < 10) { again: a[i] = 0; i += 20; if (cond()) goto again; } }
void bad_goto_in(int i) { char a[10]; if (cond()) goto in; if (i >= 0 && i < 10) { in: a[i] = 0; } }
void bad_goto_behind_return(int i) { char a[10]; if (cond()) goto in; return; { in: a[i] = 0; } }
void bad_goto_behind_return_value(void) { char a[10]; int i = 50; if (cond()) goto in; i = 3; return; { in: a[i] = 0; } }
void bad_goto_loop_exit(void) { char a[60]; int i = 50; if (cond()) goto in; for (i = 0; i < 9; i++) { in: other(); } a[i + 20] = 0; }
void bad_goto_out(void) { char a[10]; int i = 3; if (cond()) { i = 50; goto out; } i = 4; out: a[i] = 0; }
void bad_switch(int k, int i) { char a[10]; switch (k) { case 1: i = 3; case 2: a[i] = 0; } }
void bad_switch_nested(int k) { char a[10]; int i = 50; switch (k) { case 1: i = 3; { case 2: a[i] = 0; } } }
void bad_switch_break(int k) { char a[10]; int i = 0; switch (k) { case 1: i = 50; break; case 2: i = 3; break; } a[i] = 0; }
void bad_switch_default(int k, int i) { char a[10]; switch (k) { case 1: i = 3; break; default: break; } a[i] = 0; }

/* The bound changes after the test. */
void bad_increment_write(void) { char a[10]; int i; for (i = 3; cond(); a[i] = 0) { i = 50; } }
void bad_bound_changes(int n) { char a[10]; int i; n = 10; for (i = 0; i < n; i++) { n = 50; a[i] = 0; } }
void bad_bound_alias(void) { char a[10]; int i; int n = 10; int *p = &n; for (i = 0; i < n; i++) { a[i] = 0; *p = 50; } }
void bad_bound_call(void) { char a[10]; int i; int n = 10; for (i = 0; i < n; i++) { a[i] = 0; seti(&n); } }
void bad_bound_member(struct o *p) { char a[10]; unsigned int i; p->n = 10; for (i = 0; i < p->n; i++) { a[i] = 0; other(); } }
void bad_condition_call(int i) { char a[10]; if (i >= 0 && i < 10 && pure((seti(&i), 1))) { a[i] = 0; } }
void bad_condition_global_call(void) { char a[10]; if (g >= 0 && g < 10 && cond()) { a[g] = 0; } }
void bad_ternary_call(void) { char a[10]; if (g >= 0 && g < 10) { a[cond() ? g : 0] = 0; } }
void bad_bit_and_guard(int i, int n) { char a[10]; if (i >= 0 && (i < n & 7)) { a[i] = 0; } }
void bad_condition_writes(int i) { char a[10]; if (i >= 0 && i < 10 && (i = give())) { a[i] = 0; } }
void bad_condition_incs(int i) { char a[10]; if (i >= 0 && i++ < 9 && i++ < 100) { a[i] = 0; } }
void bad_condition_assign(int i) { char a[10]; if (i >= 0 && i < 10 && pure(i = 50)) { a[i] = 0; } }
void bad_chained_assign(int k) { char a[10]; int i = 3; int j; j = i = k; a[i] = (char) j; }
void bad_comma_assign(int k) { char a[10]; int i = 3; k++, i = k; a[i] = 0; }
void bad_embedded_assign(int k) { char a[10]; int i = 3; pure(i = k); a[i] = 0; }
void bad_shift_assign(void) { char a[10]; int i = 3; i <<= 4; a[i] = 0; }
void bad_paren_assign(int k) { char a[10]; int i = 3; (i) = k; a[i] = 0; }
void bad_shadow(int k) { char a[10]; int i = k; { int i = 3; a[i] = 0; } a[i] = 0; }
char shadowed[100];
void bad_shadowed_array(char *shadowed, int n) { char a[10]; if (n >= 0 && n < sizeof(shadowed)) { a[n] = 0; } if (n >= 0 && n < 100) { a[n] = 0; } }
void bad_comma_after(int i) { char a[10]; if (i >= 0 && i < 10) { (i++, a[i] = 0); } }
void bad_and_effect(void) { char a[10]; if (g >= 0 && g < 10) { cond() && (other(), a[g] = 0); } }
void bad_statement_expression(int k) { char a[10]; int i = 3; int r = ({ i = k; 1; }); a[i] = (char) r; }

/* `put_param` is itself the function under test. */

/* Still proved: nothing may change the index. */
void ok_literal(void) { char a[10]; int i = 3; a[i] = 0; }
void ok_for(void) { char a[10]; int i; for (i = 0; i < 10; i++) { a[i] = 0; } }
void ok_for_call(void) { char a[10]; int i; for (i = 0; i < 10; i++) { other(); a[i] = 0; } }
void ok_local_call(int i) { char a[10]; if (i >= 0 && i < 10) { other(); a[i] = (char) pure(i); } }
void ok_local_store(int i, int *p) { char a[10]; if (i >= 0 && i < 10) { *p = 50; a[i] = 0; } }
void ok_other_address(int i) { char a[10]; int j = 1; if (i >= 0 && i < 10) { seti(&j); a[i] = 0; } }
void ok_member_local_call(struct o b) { char a[10]; if (b.n < 10) { other(); a[b.n] = 0; } }
void ok_member_no_event(struct o *p) { char a[10]; if (p->n < 10) { a[p->n] = 0; } }
void ok_exposed_no_event(void) { char a[10]; int i; seti(&i); if (i < 0 || i >= 10) { return; } a[i] = 0; }
void ok_global_no_event(void) { char a[10]; if (g >= 0 && g < 10) { a[g] = 0; } }
void ok_nested_for(void) { char a[10]; int i; int j; for (i = 0; i < 10; i++) { for (j = 0; j < 10; j++) { a[j] = 0; } } }
void ok_while(void) { char a[10]; int i = 0; while (i < 10) { a[i] = 0; i++; } }
void ok_clamp(unsigned int n) { char a[10]; if (n > 9) { n = 9; } a[n] = 0; }
void ok_sizeof(int n) { char a[10]; if (n <= 0 || n >= sizeof(a)) { return; } a[n] = 0; }
void ok_uchar(unsigned char n) { char a[256]; int i = n; a[i] = 0; }
void ok_guard_after_call(void) { char a[10]; int i; if (cond() && g >= 0 && g < 10) { a[g] = 0; } seti(&i); }
void ok_post_inc(void) { char a[10]; int i = 0; a[i++] = 0; a[i++] = 0; a[i] = 0; }
void ok_unsigned_for(void) { char a[10]; unsigned int i; for (i = 1; i < 10; i++) { a[i - 1] = 0; } }
void ok_while_step(void) { char a[10]; int i = 0; while (i < 10) { i++; } a[i - 1] = 0; }
void ok_do_step(void) { char a[4]; int d = 0; do { a[d] = 0; d++; } while (d < 4); }
void ok_counter(int n) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { if (n > i) { a[k] = 0; k++; } } }
void ok_mask(unsigned int n) { char a[16]; a[n & 15] = 0; }
void ok_address_after(int i) { char a[10]; if (i >= 0 && i < 10) { a[i] = 0; } seti(&i); }

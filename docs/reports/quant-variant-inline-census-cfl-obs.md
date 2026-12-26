# Quant Variant `static inline` Header Census — CFL, CMetrics, CTraces, and CProfiles (Card QVI7)

- **Audited Fluent Bit revision:** `da48bebbd878116853252914d9766491449e770f`
- **Source root:** `build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source`
- **Audited header trees:**
  - `lib/cfl/include/cfl/` — **4** signed `int`-returning `static inline` definitions (`cfl_list.h`, `cfl_found.h`); 0 `ssize_t`.
  - `lib/cmetrics/include/cmetrics/` — **26** signed `int`-returning `static inline` definitions (all in `cmt_variant_utils.h`, plus 6 forward decls); 0 `ssize_t`.
  - `lib/ctraces/include/ctraces/` — **27** signed `int`-returning `static inline` definitions (all in `ctr_variant_utils.h`, plus 5 forward decls); 0 `ssize_t`.
  - `lib/cprofiles/include/cprofiles/` — **25** signed `int`-returning `static inline` definitions (all in `cprof_variant_utils.h`, plus 6 forward decls); 0 `ssize_t`.
- **Total audited:** **82** signed `int`-returning `static inline` definitions (0 `ssize_t`; 18 other `static inline` functions returning `void`, `size_t`, `uint64_t`, `double`, or pointers are out of scope).

## Key Cross-Header Findings (Fail-Closed)

1. **Pure thin wrappers (zero intervening statements):** `unpack_cfl_kvlist` (all 3 headers), `unpack_cfl_variant` (all 3 headers), `unpack_cfl_array` (`ctr`, `cprof`), and `unpack_cfl_variant_{array,kvlist}` (`cprof`) directly tail-call their `*_depth(..., 0)` implementation with zero intervening statements.
2. **Header-internal delayed-test site:** `ctr_variant_utils.h:429` (`unpack_cfl_kvlist_depth`) calls `result = cfl_kvlist_insert(internal_kvlist, key_name, key_value);`, executes disjoint cleanup (`free(key_name); key_name = NULL;` at `:431-432`), and then tests `if (result != 0)` at `:434` (cleaning up `key_value` at `:449-451`). This is an **admissible delayed-test site** for `cfl_kvlist_insert`'s `custody(value)` variant.
3. **Cross-header symbol arity divergence (must scope per provider):** Identically named `static inline` symbols have different arities across headers:
   - `unpack_cfl_array`: **3 params** `(reader, result_array, depth)` in `cmt_variant_utils.h:245` vs **2 params** `(reader, result_array)` in `ctr_variant_utils.h:761` and `cprof_variant_utils.h:677`.
   - `unpack_cfl_variant_array` / `unpack_cfl_variant_kvlist`: **3 params** in `cmt_variant_utils.h:643,665` vs **2 params** in `cprof_variant_utils.h:683,689` (named `*_depth` in `ctr_variant_utils.h:665,688`).
4. **Provisional error-path leaks (body-refuted; fail-closed):**
   - `unpack_cfl_array` (`cmt:297-303`) and `unpack_cfl_array_depth` (`ctr:315-321`, `cprof:275-281`) destroy `internal_array` on `cfl_array_append != 0` (`-5`) without destroying `entry_value`.
   - `unpack_cfl_variant_string` (`cmt:473-478`, `cprof:440-444`) and `unpack_cfl_variant_binary` (`cmt:525-530`, `cprof:485-489`) leak `value_data` when `cfl_variant_create_from_reference` returns `NULL` (`-5`); fixed in `ctr:500-503,551-554`.
   - `unpack_cfl_variant_array` / `unpack_cfl_variant_kvlist` (`cmt:657-660,679-682`) and `unpack_cfl_variant_{array,kvlist}_depth` (`cprof:594-597,616-619`) leak `unpacked_array` / `unpacked_kvlist` when `cfl_variant_create_from_*` returns `NULL` (`-3`); fixed in `ctr:679-683,702-706`.
   - These functions still satisfy the **caller-boundary** `out(slot, nonnull)` / `none` contract, but their bodies **must refuse body proof** until the leaks are fixed.

---

## 1. Summary Table of Verified Signed `int`/`ssize_t` `static inline` Functions (82 total)

### 1.1 CFL (`lib/cfl/include/cfl/` — 4 functions, 0 admissible)

| File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|---|---|---|---|
| `cfl_list.h:62` | `int cfl_list_is_empty(struct cfl_list *head)` | None (pointer compare) | None | **Must refuse** — pure scalar predicate (`0`/`1`), no custody/out/written. |
| `cfl_list.h:200` | `int cfl_list_size(struct cfl_list *head)` | None (list loop) | None | **Must refuse** — pure scalar count, no custody/out/written. |
| `cfl_list.h:220` | `int cfl_list_entry_is_orphan(struct cfl_list *entry)` | None (pointer compare) | None | **Must refuse** — pure scalar predicate (`CFL_TRUE`/`CFL_FALSE`). |
| `cfl_found.h:42` | `int cfl_found()` | None (`return 0;`) | None | **Must refuse** — CMake header-probe stub, zero parameters. |

### 1.2 CMetrics (`lib/cmetrics/include/cmetrics/cmt_variant_utils.h` — 26 functions)

| File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|---|---|---|---|
| `cmt_variant_utils.h:67,75,84,92,100,108,116` | `int pack_cfl_variant_{string,binary,boolean,int64,uint64,double,null}(mpack_writer_t *writer, ...)` (7 fns) | `mpack_write_*` | None (`return 0;`) | **Must refuse** — unconditional borrow-only, no conditional custody/out/written. |
| `cmt_variant_utils.h:123,154,182` | `int pack_cfl_variant_{array,kvlist,variant}(mpack_writer_t *writer, ...)` (3 fns; `:182` is `pack_cfl_variant`) | `mpack_start_*`, `pack_cfl_variant*` | Loop/dispatch over borrowed containers | **Must refuse** — unconditional borrow-only (already contracted as borrowed). |
| `cmt_variant_utils.h:228` | `int unpack_cfl_variant_read_tag(mpack_reader_t *reader, mpack_tag_t *tag, mpack_type_t expected_type)` | `mpack_read_tag`, `mpack_reader_error` | Writes `*tag` unconditionally before error/type checks | **Must refuse as conditional** — `*tag` written on all paths; use unconditional `resource_written(tag)`. |
| `cmt_variant_utils.h:245` | `int unpack_cfl_array(mpack_reader_t *reader, struct cfl_array **result_array, size_t depth)` | `cfl_array_create`, `unpack_cfl_variant_depth`, `cfl_array_append` | Allocates `internal_array`; loop; stores `*result_array` only on `0` | **Caller-boundary admissible (`out(result_array, nonnull)`), body-refused** — leaks `entry_value` on `cfl_array_append != 0` (`-5`, `:297-303`); 3-arg arity diverges from `ctr`/`cprof`. |
| `cmt_variant_utils.h:318` | `int unpack_cfl_kvlist_depth(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist, size_t depth)` | `cfl_kvlist_create`, `unpack_cfl_variant_depth`, `cfl_kvlist_insert` | Allocates `internal_kvlist`; frees `internal_kvlist` and `key_value` on `!= 0`; writes `*result_kvlist` iff `0` | **Admissible** — clean `out(result_kvlist, nonnull)` on `eq, 0` / `none` on `ne, 0` (transitive OOM leaks in nested `unpack_cfl_variant_depth` callees). |
| `cmt_variant_utils.h:422` | `int unpack_cfl_kvlist(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist)` | `unpack_cfl_kvlist_depth(..., 0)` | **None** (pure tail-call wrapper) | **Admissible** — `out(result_kvlist, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cmt_variant_utils.h:428,486` | `int unpack_cfl_variant_{string,binary}(mpack_reader_t *reader, struct cfl_variant **value)` (2 fns) | `unpack_cfl_variant_read_tag`, `cfl_sds_create_size`, `cfl_variant_create_from_reference` | Sets `*value` then checks `NULL` (`-5`); sets `type`/`size` | **Caller-boundary admissible (`out(value, nonnull)`), body-refused** — leaks `value_data` and writes `*value = NULL` on `-5` (`:473-478`, `:525-530`). |
| `cmt_variant_utils.h:538,559,580,601,622` | `int unpack_cfl_variant_{boolean,uint64,int64,double,null}(mpack_reader_t *reader, struct cfl_variant **value)` (5 fns) | `unpack_cfl_variant_read_tag`, `cfl_variant_create_from_*` | Stores `*value`, checks `NULL` (`-3`), returns `0` | **Admissible** — clean `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cmt_variant_utils.h:643,665` | `int unpack_cfl_variant_{array,kvlist}(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` (2 fns) | `unpack_cfl_{array,kvlist_depth}`, `cfl_variant_create_from_{array,kvlist}` | Stores `*value`, checks `NULL` (`-3`) | **Caller-boundary admissible (`out(value, nonnull)`), body-refused** — leaks `unpacked_{array,kvlist}` on `-3` (`:657-660`, `:679-682`); 3-arg arity diverges from `cprof`. |
| `cmt_variant_utils.h:687` | `int unpack_cfl_variant_depth(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` | `mpack_peek_tag`, `unpack_cfl_variant_*` | Tag-type dispatch | **Admissible (boundary)** — `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0` (body transitively hits `cmt` OOM leaks). |
| `cmt_variant_utils.h:737` | `int unpack_cfl_variant(mpack_reader_t *reader, struct cfl_variant **value)` | `unpack_cfl_variant_depth(..., 0)` | **None** (pure tail-call wrapper) | **Admissible (boundary)** — `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |

### 1.3 CTraces (`lib/ctraces/include/ctraces/ctr_variant_utils.h` — 27 functions)

| File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|---|---|---|---|
| `ctr_variant_utils.h:66,74,83,91,99,107,115,146,174` | `int pack_cfl_variant_{string,binary,boolean,int64,uint64,double,array,kvlist}` & `pack_cfl_variant` (9 fns) | `mpack_write_*`, `pack_cfl_variant*` | Borrow-only packing | **Must refuse** — unconditional borrow-only. |
| `ctr_variant_utils.h:221` | `int unpack_cfl_variant_read_tag(mpack_reader_t *reader, mpack_tag_t *tag, mpack_type_t expected_type)` | `mpack_read_tag` | Unconditional `*tag` write before error checks | **Must refuse as conditional** — use unconditional `resource_written(tag)`. |
| `ctr_variant_utils.h:250` | `int unpack_cfl_variant_check_length(mpack_reader_t *reader, size_t length)` | `mpack_reader_flag_error` | Bounds check on `reader->end - reader->data` | **Must refuse** — pure bounds guard (`0`/`-1`), no custody/out/written. |
| `ctr_variant_utils.h:262` | `int unpack_cfl_array_depth(mpack_reader_t *reader, struct cfl_array **result_array, size_t depth)` | `cfl_array_create`, `unpack_cfl_variant_depth`, `cfl_array_append` | Allocates `internal_array`; stores `*result_array` iff `0` | **Caller-boundary admissible (`out(result_array, nonnull)`), body-refused** — leaks `entry_value` on `cfl_array_append != 0` (`-5`, `:315-321`). |
| `ctr_variant_utils.h:335` | `int unpack_cfl_kvlist_depth(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist, size_t depth)` | `cfl_kvlist_create`, `unpack_cfl_variant_depth`, `cfl_kvlist_insert` | **Delayed test at `:429-434`:** `free(key_name); key_name = NULL;` (disjoint from `key_value`) before `if (result != 0)`; frees all on error | **Admissible** — clean `out(result_kvlist, nonnull)` on `eq, 0` / `none` on `ne, 0`; internal `:429` call site is an admissible delayed-test site for `cfl_kvlist_insert`. |
| `ctr_variant_utils.h:460,511` | `int unpack_cfl_variant_{string,binary}(mpack_reader_t *reader, struct cfl_variant **value)` (2 fns) | `unpack_cfl_variant_read_tag`, `cfl_sds_create_size`, `cfl_variant_create_from_reference` | Destroys `value_data` on `*value == NULL` (`-5`); sets `type`/`size` | **Admissible** — clean `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `ctr_variant_utils.h:562,583,604,625,646` | `int unpack_cfl_variant_{boolean,uint64,int64,double,null}(mpack_reader_t *reader, struct cfl_variant **value)` (5 fns) | `unpack_cfl_variant_read_tag`, `cfl_variant_create_from_*` | Stores `*value`, checks `NULL` (`-3`), returns `0` | **Admissible** — clean `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `ctr_variant_utils.h:665,688` | `int unpack_cfl_variant_{array,kvlist}_depth(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` (2 fns) | `unpack_cfl_{array,kvlist}_depth`, `cfl_variant_create_from_{array,kvlist}` | Destroys `unpacked_{array,kvlist}` on `*value == NULL` (`-3`) | **Admissible** — clean `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0` (`array_depth` transitively calls leaky `unpack_cfl_array_depth`). |
| `ctr_variant_utils.h:711` | `int unpack_cfl_variant_depth(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` | `mpack_peek_tag`, `unpack_cfl_variant_*` | Tag-type dispatch | **Admissible (boundary)** — `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `ctr_variant_utils.h:761` | `int unpack_cfl_array(mpack_reader_t *reader, struct cfl_array **result_array)` | `unpack_cfl_array_depth(..., 0)` | **None** (pure tail-call wrapper) | **Caller-boundary admissible (`out(result_array, nonnull)`), body-refused** — wraps leaky `unpack_cfl_array_depth`; 2-arg arity. |
| `ctr_variant_utils.h:767,773` | `int unpack_cfl_kvlist(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist)` & `int unpack_cfl_variant(mpack_reader_t *reader, struct cfl_variant **value)` (2 fns) | `unpack_cfl_{kvlist,variant}_depth(..., 0)` | **None** (pure tail-call wrappers) | **Admissible** — `out(slot, nonnull)` on `eq, 0` / `none` on `ne, 0`. |

### 1.4 CProfiles (`lib/cprofiles/include/cprofiles/cprof_variant_utils.h` — 25 functions)

| File:Line | Signature | Wrapped Callee(s) | Intervening Statements | Classification (Fail-Closed) |
|---|---|---|---|---|
| `cprof_variant_utils.h:67,75,84,92,100,108,139,167` | `int pack_cfl_variant_{string,binary,boolean,int64,double,array,kvlist}` & `pack_cfl_variant` (8 fns) | `mpack_write_*`, `pack_cfl_variant*` | Borrow-only packing | **Must refuse** — unconditional borrow-only. |
| `cprof_variant_utils.h:207` | `int unpack_cfl_variant_read_tag(mpack_reader_t *reader, mpack_tag_t *tag, mpack_type_t expected_type)` | `mpack_read_tag` | Unconditional `*tag` write before error checks | **Must refuse as conditional** — use unconditional `resource_written(tag)`. |
| `cprof_variant_utils.h:224` | `int unpack_cfl_array_depth(mpack_reader_t *reader, struct cfl_array **result_array, size_t depth)` | `cfl_array_create`, `unpack_cfl_variant_depth`, `cfl_array_append` | Allocates `internal_array`; stores `*result_array` iff `0` | **Caller-boundary admissible (`out(result_array, nonnull)`), body-refused** — leaks `entry_value` on `cfl_array_append != 0` (`-5`, `:275-281`). |
| `cprof_variant_utils.h:297` | `int unpack_cfl_kvlist_depth(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist, size_t depth)` | `cfl_kvlist_create`, `unpack_cfl_variant_depth`, `cfl_kvlist_insert` | Frees `internal_kvlist` and `key_value` on `!= 0`; writes `*result_kvlist` iff `0` | **Admissible** — clean `out(result_kvlist, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cprof_variant_utils.h:400` | `int unpack_cfl_kvlist(mpack_reader_t *reader, struct cfl_kvlist **result_kvlist)` | `unpack_cfl_kvlist_depth(..., 0)` | **None** (pure tail-call wrapper) | **Admissible** — `out(result_kvlist, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cprof_variant_utils.h:406,451` | `int unpack_cfl_variant_{string,binary}(mpack_reader_t *reader, struct cfl_variant **value)` (2 fns) | `unpack_cfl_variant_read_tag`, `cfl_sds_create_size`, `cfl_variant_create_from_reference` | Sets `*value`, checks `NULL` (`-5`), sets `type` | **Caller-boundary admissible (`out(value, nonnull)`), body-refused** — leaks `value_data` on `-5` (`:441-444`, `:486-489`). |
| `cprof_variant_utils.h:496,517,538,559` | `int unpack_cfl_variant_{boolean,uint64,int64,double}(mpack_reader_t *reader, struct cfl_variant **value)` (4 fns) | `unpack_cfl_variant_read_tag`, `cfl_variant_create_from_*` | Stores `*value`, checks `NULL` (`-3`), returns `0` | **Admissible** — clean `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cprof_variant_utils.h:580,602` | `int unpack_cfl_variant_{array,kvlist}_depth(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` (2 fns) | `unpack_cfl_{array,kvlist}_depth`, `cfl_variant_create_from_{array,kvlist}` | Stores `*value`, checks `NULL` (`-3`) | **Caller-boundary admissible (`out(value, nonnull)`), body-refused** — leaks `unpacked_{array,kvlist}` on `-3` (`:594-597`, `:616-619`). |
| `cprof_variant_utils.h:624` | `int unpack_cfl_variant_depth(mpack_reader_t *reader, struct cfl_variant **value, size_t depth)` | `mpack_peek_tag`, `unpack_cfl_variant_*` | Tag-type dispatch | **Admissible (boundary)** — `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cprof_variant_utils.h:671` | `int unpack_cfl_variant(mpack_reader_t *reader, struct cfl_variant **value)` | `unpack_cfl_variant_depth(..., 0)` | **None** (pure tail-call wrapper) | **Admissible (boundary)** — `out(value, nonnull)` on `eq, 0` / `none` on `ne, 0`. |
| `cprof_variant_utils.h:677,683,689` | `int unpack_cfl_array(reader, result_array)`, `int unpack_cfl_variant_{array,kvlist}(reader, value)` (3 fns) | `unpack_cfl_{array,variant_array,variant_kvlist}_depth(..., 0)` | **None** (pure tail-call wrappers) | **Caller-boundary admissible (`out(slot, nonnull)`), body-refused** — wrap leaky `*_depth` helpers; 2-arg arity diverges from `cmt`. |

---

## 2. Ready-to-Use `quant variant` and `trait ...: quant_variant` Contract Snippets

All snippets follow §C04.13.2a and §C04.23 strictly fail-closed: exact pairwise-disjoint `i32` partitions (`eq, 0` vs `ne, 0`), `resource_return_none()`, all non-subject parameters unconditionally `resource_borrowed`, and per-provider scoping for arity-divergent symbols.

### 2.1 Reusable Custody Trait (`trait ...: quant_variant`, §C04.23)

All `unpack_cfl_*` functions share one two-arm out-slot disposition. Keeping `subject: formal;` required (no default) enforces `QT009` if any `impl` omits the formal parameter name; keeping `success_op`, `success_code`, `success_fragment`, and `failure_fragment` closed (non-`#overwritable`) prevents silent relaxation.

```qv
module contract;

trait CflUnpackOutNonnull: quant_variant {
    subject: formal;
    success_op: op = eq;
    success_code: int = 0;
    success_fragment: fragment = out(nonnull);
    failure_fragment: fragment = none;
};

impl CflUnpackOutNonnull for unpack_cfl_kvlist {
    subject = result_kvlist;
};

impl CflUnpackOutNonnull for unpack_cfl_kvlist_depth {
    subject = result_kvlist;
};

impl CflUnpackOutNonnull for unpack_cfl_variant {
    subject = value;
};

impl CflUnpackOutNonnull for unpack_cfl_variant_depth {
    subject = value;
};

extern fn unpack_cfl_kvlist(reader: ptr<mut, u8>,
                            result_kvlist: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
    quant #via CflUnpackOutNonnull;
};

extern fn unpack_cfl_kvlist_depth(reader: ptr<mut, u8>,
                                  result_kvlist: ptr<mut, ptr<mut, u8>>,
                                  depth: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(depth);
    ensures normal resource_return_none();
    quant #via CflUnpackOutNonnull;
};

extern fn unpack_cfl_variant(reader: ptr<mut, u8>,
                             value: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
    quant #via CflUnpackOutNonnull;
};

extern fn unpack_cfl_variant_depth(reader: ptr<mut, u8>,
                                   value: ptr<mut, ptr<mut, u8>>,
                                   depth: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(depth);
    ensures normal resource_return_none();
    quant #via CflUnpackOutNonnull;
};
```

The same trait binds the clean scalar unpackers (`unpack_cfl_variant_{boolean,uint64,int64,double}` in all three providers; `unpack_cfl_variant_null` in `cmetrics`/`ctraces`; and `unpack_cfl_variant_{string,binary,array_depth,kvlist_depth}` in `ctraces`) with `impl CflUnpackOutNonnull for <fn> { subject = value; };`.

### 2.2 Elaborated Inline `quant variant { ... };` Form (Direct C-Gateway Snippets)

#### Public Entry Points (`unpack_cfl_kvlist`, `unpack_cfl_variant` — all three providers)

```qv
extern fn unpack_cfl_kvlist(reader: ptr<mut, u8>,
                            result_kvlist: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries out(result_kvlist, nonnull);
        on_return(ne, 0) carries none;
    };
};

extern fn unpack_cfl_variant(reader: ptr<mut, u8>,
                             value: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries out(value, nonnull);
        on_return(ne, 0) carries none;
    };
};
```

#### Header-Internal Delayed-Test Callee (`cfl_kvlist_insert` — enables `ctr_variant_utils.h:429`)

In `ctr_variant_utils.h:429-434`, `unpack_cfl_kvlist_depth` frees `key_name` between `result = cfl_kvlist_insert(internal_kvlist, key_name, key_value);` and `if (result != 0)`. Upgrading `cfl_kvlist_insert` (currently in `providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv:815`) with an inline `quant variant` discharges that delayed test while keeping `key_value` sealed across `free(key_name)`:

```qv
extern fn cfl_kvlist_insert(list: ptr<mut, u8>,
                            key: ptr<mut, u8>,
                            value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries none;
        on_return(ne, 0) carries custody(value);
    };
};
```

#### Non-Conditional Companion (`unpack_cfl_variant_read_tag` — NOT `quant variant`)

Because `*tag = mpack_read_tag(reader);` executes unconditionally before checking `mpack_reader_error(reader)` or `expected_type`, model it with plain unconditional `resource_written(tag)` rather than a `quant variant`:

```qv
extern fn unpack_cfl_variant_read_tag(reader: ptr<mut, u8>,
                                      tag: ptr<mut, u8>,
                                      expected_type: u32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_borrowed(tag);
    ensures normal resource_written(tag);
    ensures normal resource_borrowed(expected_type);
    ensures normal resource_return_none();
};
```

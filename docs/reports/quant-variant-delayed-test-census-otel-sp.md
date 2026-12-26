# Quant-Variant Delayed-Test Return-Code Census (OTel, Stream Processor, CMetrics/CTraces/CProfiles)

- **Card:** QV9
- **Audited Fluent Bit tree:** `da48bebbd878116853252914d9766491449e770f` (`build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source`)
- **Scope:** `src/opentelemetry/*.c` (9 files), `src/stream_processor/flb_sp.c`, `lib/cmetrics/src/cmt_decode_opentelemetry.c`, `lib/ctraces/src/ctr_decode_opentelemetry.c`, `lib/cprofiles/src/cprof_decode_opentelemetry.c`.
- **Criterion:** Call sites matching `ret = callee(...); <intervening stmts>; if (ret ...)` where `callee` returns signed `int` with conditional custody (`resource_consumed`/`resource_owned`), conditional out-slot (`resource_out`/`resource_borrowed`), or return-correlated write (`resource_written`) semantics.

---

## 1. Summary Table of Verified Delayed-Test Call Sites (12 sites)

| # | Site (`file:line`) | Caller | Callee | Intervening Statement Kind | Branch Condition | Delayed-Test Disposition |
|---|---|---|---|---|---|---|
| 1 | `src/opentelemetry/flb_opentelemetry_utils.c:85` | `otlp_json_bytes_decode` | `flb_base64_decode` | Disjoint cleanup (`flb_free(normalized);` at `:87`) | `if (ret != 0)` (`:89`) | **Admissible** (`&decoded_size` untouched) |
| 2 | `src/opentelemetry/flb_opentelemetry_logs_json.c:358` | `json_base64_decode` | `flb_base64_decode` | Disjoint cleanup (`flb_free(normalized);` at `:360`) | `if (result != 0)` (`:361`) | **Admissible** (`output_size` untouched; formal ptr) |
| 3 | `src/stream_processor/flb_sp.c:799` | `exp_string_to_number` | `string_to_number` | Early-exit guard (`if (ret == -1) { return; }` at `:800-802`) | `if (ret == FLB_STR_FLOAT)` (`:805`) / `else if (ret == FLB_STR_INT)` (`:810`) | **Admissible** (`ret`, `i`, `d` unmutated across guard) |
| 4 | `src/stream_processor/flb_sp.c:2131` | `flb_sp_do` | `sp_process_data` | Early-exit guard (`if (ret == -1) continue;` at `:2136-2140`) + `if/else` CFG merge with `sp_process_data_aggr` | `if (ret == 0)` (`:2143`) | **Must remain refused** (`ret` merges across `if/else` with another callee) |
| 5 | `lib/cmetrics/src/cmt_decode_opentelemetry.c:2329` | `cmt_decode_opentelemetry_create_with_options` | `decode_service_request` | Disjoint cleanup (`...free_unpacked(service_request, NULL);` at `:2333`) + `if (service_request != NULL)` CFG merge | `if (result != CMT_DECODE_OPENTELEMETRY_SUCCESS)` (`:2336`) | **Must remain refused** (straight-line witness broken by `if` merge with pre-init error value) |
| 6 | `lib/cprofiles/src/cprof_decode_opentelemetry.c:808` | `cprof_decode_opentelemetry_create` | `decode_service_request` | Sibling `else` reassignment (`result = CPROF_DECODE_OPENTELEMETRY_ALLOCATION_ERROR;` at `:811`), `...free_unpacked(...)` (`:814`), and `if` CFG merge | `if (result == CPROF_DECODE_OPENTELEMETRY_SUCCESS)` (`:817`) | **Must remain refused** (`result` reassigned on sibling path + CFG merge) |
| 7 | `lib/ctraces/src/ctr_decode_opentelemetry.c:213` | `convert_array_value` | `ctr_attributes_set_array` | `switch` `break;` (`:214`) + **subject-wrapper free** (`free(ctr_arr_val);` at `:226`) | `if (result == -2)` (`:227`) | **Must remain refused** (intervening `free` touches subject container; non-discriminating test) |
| 8 | `lib/ctraces/src/ctr_decode_opentelemetry.c:217` | `convert_array_value` | `cfl_array_append_array` | `switch` `break;` (`:218`) + **subject-wrapper free** (`free(ctr_arr_val);` at `:226`) | `if (result == -2)` (`:227`) | **Must remain refused** (same as #7; leaks `cfl_arr` on `-1`) |
| 9 | `lib/ctraces/src/ctr_decode_opentelemetry.c:221` | `convert_array_value` | `cfl_kvlist_insert_array` | `switch` `break;` (`:222`) + **subject-wrapper free** (`free(ctr_arr_val);` at `:226`) | `if (result == -2)` (`:227`) | **Must remain refused** (same as #7; leaks `cfl_arr` on `-1`) |
| 10 | `lib/ctraces/src/ctr_decode_opentelemetry.c:289` | `convert_kvlist_value` | `ctr_attributes_set_kvlist` | `switch` `break;` (`:290`) + **subject-wrapper free** (`free(ctr_kvlist_val);` at `:302`) | `if (result == -2)` (`:304`) | **Must remain refused** (intervening `free` touches subject container; non-discriminating test) |
| 11 | `lib/ctraces/src/ctr_decode_opentelemetry.c:293` | `convert_kvlist_value` | `cfl_array_append_kvlist` | `switch` `break;` (`:294`) + **subject-wrapper free** (`free(ctr_kvlist_val);` at `:302`) | `if (result == -2)` (`:304`) | **Must remain refused** (same as #10; leaks `cfl_kvlist` on `-1`) |
| 12 | `lib/ctraces/src/ctr_decode_opentelemetry.c:297` | `convert_kvlist_value` | `cfl_kvlist_insert_kvlist` | `switch` `break;` (`:298`) + **subject-wrapper free** (`free(ctr_kvlist_val);` at `:302`) | `if (result == -2)` (`:304`) | **Must remain refused** (same as #10; leaks `cfl_kvlist` on `-1`) |

### Audited Non-Conditional Controls (Excluded from Table)

- **`otel_cfl_insert_kvlist`** (`flb_opentelemetry_logs_proto.c:1338, 1485, 1488`) and **`json_cfl_insert_kvlist`** (`flb_opentelemetry_logs_json.c:1066, 1191, 1249`): intervening `otlp = NULL;` / `resource_kv = NULL;` / `scope_kv = NULL;` touch the subject variable, but both callees **unconditionally** destroy `value` on failure (`flb_opentelemetry_logs_proto.c:1044-1062`, `flb_opentelemetry_logs_json.c:260-276`), so they are plain `resource_consumed(value, nullable)` rather than conditional custody. (If a callee had conditional custody, nulling the subject before testing `ret` would leak on error and must be refused.)
- **`cmt_cat`** (`flb_opentelemetry_otlp_proto.c:1462`, intervening `cmt_destroy(context);`) and **`ctr_span_set_status`** (`flb_opentelemetry_traces.c:479`, intervening `flb_sds_destroy(message);`): both borrow their arguments unconditionally (`resource_metrics.qv:151`, `ctr_span.qv:167`).
- **`cmt_decode_msgpack_create`** (`flb_opentelemetry_otlp_json.c:3372, 3440`) and **`ctr_decode_msgpack_create`** (`flb_opentelemetry_otlp_json.c:3995, 4063`): tested immediately in the `while ((ret = callee(...)) == 0)` header; the later `if (ret != ...)` only discriminates post-loop error codes.

---

## 2. Ready-to-Use Inline `quant variant { ... };` Contract Snippets

Each snippet is strictly fail-closed: arms form an exact, pairwise-disjoint integer partition matching C04.13 / C04.13.3 semantics, and every site where an intervening statement mutates/frees the subject or merges CFG paths without a single-definition witness must remain refused (`Unknown`).

### 2.1 `flb_base64_decode` (Sites #1, #2 — Admissible)

Source: `src/flb_base64.c:155-239`. Writes `*olen` on `0` (and `FLB_BASE64_ERR_BUFFER_TOO_SMALL`), leaves `*olen` unwritten on `FLB_BASE64_ERR_INVALID_CHARACTER`. Currently `providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_base64.qv:5-18` omits `resource_written(olen)`.

```qv
extern fn flb_base64_decode(dst: ptr<mut, u8>,
                            dlen: usize,
                            olen: ptr<mut, u8>,
                            src: ptr<const, u8>,
                            slen: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(dlen);
    ensures normal resource_borrowed(olen);
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(slen);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_written(olen);
        };
        on_return(ne, 0) {
            ensures normal resource_borrowed(olen);
        };
    };
};
```

### 2.2 `string_to_number` (Site #3 — Admissible across early-exit guard)

Source: `src/stream_processor/flb_sp.c:287-340` (`FLB_STR_INT = 1`, `FLB_STR_FLOAT = 2`, error = `-1`). Writes `*i` iff returning `1`, `*d` iff returning `2`, neither on any other return.

```qv
extern fn string_to_number(str: ptr<const, u8>,
                           len: i32,
                           i: ptr<mut, u8>,
                           d: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(str);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(i);
    ensures normal resource_borrowed(d);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 1) {
            ensures normal resource_written(i);
        };
        on_return(eq, 2) {
            ensures normal resource_written(d);
        };
        on_return(lt, 1) {
            ensures normal resource_borrowed(i);
            ensures normal resource_borrowed(d);
        };
        on_return(gt, 2) {
            ensures normal resource_borrowed(i);
            ensures normal resource_borrowed(d);
        };
    };
};
```

### 2.3 `sp_process_data` (Site #4 — Must remain refused at `:2143` due to `if/else` CFG merge)

Source: `src/stream_processor/flb_sp.c:1621-1875`. Allocates `*out_buf` and writes `*out_size` iff returning `records > 0`; leaves both unwritten on `0` (no records) and `-1` (error). At `flb_sp.c:2143`, `ret` merges with `sp_process_data_aggr`, so delayed-test admission **must refuse** there unless the `ret <= 0` test is kept inside the `else` branch.

```qv
extern fn sp_process_data(tag: ptr<const, u8>,
                          tag_len: i32,
                          buf_data: ptr<const, u8>,
                          buf_size: usize,
                          out_buf: ptr<mut, ptr<mut, u8>>,
                          out_size: ptr<mut, u8>,
                          task: ptr<mut, u8>,
                          sp: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(tag);
    ensures normal resource_borrowed(tag_len);
    ensures normal resource_borrowed(buf_data);
    ensures normal resource_borrowed(buf_size);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(sp);
    ensures normal resource_return_none();
    quant variant {
        on_return(gt, 0) {
            ensures normal resource_out(out_buf, nonnull);
            ensures normal resource_written(out_size);
        };
        on_return(le, 0) {
            ensures normal resource_borrowed(out_buf);
        };
    };
};
```

### 2.4 `decode_service_request` in CMetrics & CProfiles (Sites #5, #6 — Must remain refused across CFG merges)

Sources: `lib/cmetrics/src/cmt_decode_opentelemetry.c:2251-2281` and `lib/cprofiles/src/cprof_decode_opentelemetry.c:750-771`. Both borrow all parameters (no ownership transfer of `service_request`, `context_list`, or `context`; partial population on error is cleaned up by the caller). Because neither changes custody or initializes an out-slot, a `quant variant` block should **not** be fabricated with spurious custody effects; furthermore, both call sites merge `result` across an `if (service_request != NULL)` branch (and Site #6 reassigns `result` in the `else` arm), so straight-line delayed-test tracking must remain refused.

### 2.5 `ctr_attributes_set_{array,kvlist}`, `cfl_array_append_{array,kvlist}`, `cfl_kvlist_insert_{array,kvlist}` (Sites #7–#12 — Must remain refused)

Sources: pinned in `providers/quirin-provider-ctraces/contracts/ctraces/context_lifetime.qv:296-315` (`nonnull`) and `providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv:429-447, 936-952` (`nullable`).

> **Fail-closed refusal note (Sites #7–#12):** Even with these `quant variant` blocks, `convert_array_value` (`:213-227`) and `convert_kvlist_value` (`:289-304`) **must remain refused**: (1) `free(ctr_arr_val)` / `free(ctr_kvlist_val)` touches/destroys the wrapper holding the subject pointer before `result` is tested, and (2) `if (result == -2)` does not separate `0` (consumed) from `-1` (caller-owned), leaving an actual error-path leak of `cfl_arr` / `cfl_kvlist` when the callee returns `-1`.

```qv
extern fn ctr_attributes_set_array(attr: ptr<mut, u8>,
                                   key: ptr<mut, u8>,
                                   value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(attr);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nonnull);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nonnull);
        };
    };
};

extern fn ctr_attributes_set_kvlist(attr: ptr<mut, u8>,
                                    key: ptr<mut, u8>,
                                    value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(attr);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nonnull);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nonnull);
        };
    };
};

extern fn cfl_array_append_array(array: ptr<mut, u8>,
                                 value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(array);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nullable);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nullable);
        };
    };
};

extern fn cfl_array_append_kvlist(array: ptr<mut, u8>,
                                  value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(array);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nullable);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nullable);
        };
    };
};

extern fn cfl_kvlist_insert_array(list: ptr<mut, u8>,
                                  key: ptr<mut, u8>,
                                  value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nullable);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nullable);
        };
    };
};

extern fn cfl_kvlist_insert_kvlist(list: ptr<mut, u8>,
                                   key: ptr<mut, u8>,
                                   value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) {
            ensures normal resource_consumed(value, nullable);
        };
        on_return(ne, 0) {
            ensures normal resource_owned(value, nullable);
        };
    };
};
```

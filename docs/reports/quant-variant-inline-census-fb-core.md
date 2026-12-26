# Quant Variant Inline Header Census — Fluent Bit Core Headers (Card QVI4)

**Audited source revision:** Fluent Bit `da48bebbd878116853252914d9766491449e770f`
**Source root:** `build/cycle19/clang/da48bebbd878116853252914d9766491449e770f/fluent-bit-clang-source/fluent-bit-clang-source`
**Audited headers (14):**
- **Signed `int`/`ssize_t` `static inline` functions present (3 headers — 10 functions, all `int`, 0 `ssize_t`):**
  - `include/fluent-bit/flb_sds.h` (113 lines — 3 `int`, plus 4 non-signed `size_t`/`void`)
  - `include/fluent-bit/flb_mp.h` (280 lines — 3 `int`, plus 2 non-signed `uint16_t`/`uint32_t`)
  - `include/fluent-bit/flb_config_map.h` (170 lines — 4 `int`)
- **Only non-`int`/`ssize_t` `static FLB_INLINE` functions (1 header):**
  - `include/fluent-bit/flb_coro.h` (143 lines — 4 `static FLB_INLINE`: `flb_coro_yield`, `flb_coro_destroy`, `flb_coro_resume` returning `void`; `flb_coro_create` returning `struct flb_coro *`)
- **Zero `static inline` / `static FLB_INLINE` definitions (10 headers):**
  - `flb_event.h` (62 lines), `flb_pipe.h` (55 lines), `flb_pack.h` (164 lines), `flb_pack_json.h` (48 lines), `flb_utf8.h` (35 lines), `flb_unescape.h` (27 lines), `flb_base64.h` (106 lines), `flb_hash_table.h` (92 lines), `flb_metrics.h` (101 lines), `flb_thread_storage.h` (80 lines; `FLB_TLS_DEFINE` macro expands only to `void name##_init_func(void)`).

---

## 1. Summary Table of Verified `static inline` Functions Returning Signed `int` / `ssize_t`

| # | File:Line | Signature | Wrapped Callee(s) | Intervening Statements / Body Flow | Classification (Fail-Closed) |
|---|-----------|-----------|-------------------|------------------------------------|------------------------------|
| 1 | `include/fluent-bit/flb_sds.h:53` | `static inline int flb_sds_is_empty(flb_sds_t s)` | `flb_sds_len(s)` | `if (flb_sds_len(s) == 0) return FLB_TRUE; return FLB_FALSE;` | **MUST REFUSE** — pure read-only predicate; no custody, out-slot, or conditional write effect (already plain-borrowed in `sds_lifetime.qv:74`). |
| 2 | `include/fluent-bit/flb_sds.h:80` | `static inline int flb_sds_cmp(flb_sds_t s, const char *str, int len)` | `flb_sds_len(s)`, `strncmp(s, str, len)` | `if (flb_sds_len(s) != len) return -1;` then tail-returns `strncmp(s, str, len)`. | **MUST REFUSE** — pure read-only comparison; no custody, out-slot, or conditional write effect (already plain-borrowed in `sds_lifetime.qv:103`). |
| 3 | `include/fluent-bit/flb_sds.h:89` | `static inline int flb_sds_casecmp(flb_sds_t s, const char *str, int len)` | `flb_sds_len(s)`, `strncasecmp(s, str, len)` | `if (flb_sds_len(s) != len) return -1;` then tail-returns `strncasecmp(s, str, len)`. | **MUST REFUSE** — pure read-only comparison; no custody, out-slot, or conditional write effect (already plain-borrowed in `sds_lifetime.qv:112`). |
| 4 | `include/fluent-bit/flb_mp.h:178` | `static inline int flb_mp_raw_map_header(const unsigned char **cursor, const unsigned char *end, uint32_t *count)` | `flb_mp_raw_be16(p + 1)` (L194), `flb_mp_raw_be32(p + 1)` (L199) | Snapshots `p = *cursor`; checks `p >= end`; decodes fixmap / `0xde` / `0xdf` tag; writes `*count` and advances `*cursor` **only** immediately before `return 0;`; on `-1`, leaves both `*count` and `*cursor` untouched. | **ADMISSIBLE (`written(count)`)** — signed `i32` return (`0` vs `-1`); whole-object `uint32_t` write to `*count` strictly on `eq 0`, `none` on `ne 0`; no allocation or custody transfer. |
| 5 | `include/fluent-bit/flb_mp.h:212` | `static inline int flb_mp_raw_str_header(const unsigned char **cursor, const unsigned char *end, uint32_t *length)` | `flb_mp_raw_be16(p + 1)` (L232), `flb_mp_raw_be32(p + 1)` (L236) | Snapshots `p = *cursor`; checks `p >= end`; decodes fixstr / `0xd9` / `0xda` / `0xdb` into local `len`; checks `(size_t)(end - p) < len` before any output write; writes `*length = len; *cursor = p;` **only** before `return 0;`; on `-1`, leaves both untouched. | **ADMISSIBLE (`written(length)`)** — signed `i32` return (`0` vs `-1`); whole-object `uint32_t` write to `*length` strictly on `eq 0`, `none` on `ne 0`; no allocation or custody transfer. |
| 6 | `include/fluent-bit/flb_mp.h:257` | `static inline int flb_mp_raw_str_header_minimal(const unsigned char **cursor, const unsigned char *end, uint32_t *length)` | `flb_mp_raw_str_header(&p, end, &len)` (L264) | Passes local temporaries `&p` and `&len` to `flb_mp_raw_str_header`, immediately checks `!= 0` → `return -1;`, then checks minimal-encoding bounds on `(*cursor)[0]` and `len` (L268–272) → `return -1;`; writes `*length = len; *cursor = p;` **only** before `return 0;` (L274–277). | **ADMISSIBLE (`written(length)`)** — signed `i32` return (`0` vs `-1`); local staging ensures `*length` and `*cursor` are untouched on any `-1` path (including non-minimal rejection); whole-object write to `*length` strictly on `eq 0`, `none` on `ne 0`. |
| 7 | `include/fluent-bit/flb_config_map.h:102` | `static inline int flb_config_map_mult_type(int type)` | None | Pure integer range checks returning `FLB_CONFIG_MAP_CLIST`, `FLB_CONFIG_MAP_SLIST`, or `-1`. | **MUST REFUSE** — no pointer parameter / subject; pure scalar mapping. |
| 8 | `include/fluent-bit/flb_config_map.h:130` | `static inline int flb_config_map_has_dynamic_env(struct flb_config_map *map)` | None | Bitmask read `(map->flags & FLB_CONFIG_MAP_DYNAMIC_ENV) != 0`. | **MUST REFUSE** — pure read-only predicate; no custody, out-slot, or conditional write effect. |
| 9 | `include/fluent-bit/flb_config_map.h:135` | `static inline int flb_config_map_property_has_dynamic_env(struct flb_config_map *map, const char *name)` | `strcasecmp`, `flb_config_map_has_dynamic_env` | `while (map && map->name)` scan advancing local `map++`; returns flag predicate or `FLB_FALSE`. | **MUST REFUSE** — pure read-only lookup predicate; no custody, out-slot, or conditional write effect. |
| 10 | `include/fluent-bit/flb_config_map.h:149` | `static inline int flb_config_map_property_exists(struct flb_config_map *map, const char *name)` | `strlen`, `strncasecmp`, `strcasecmp` | `while (map && map->name)` scan with prefix or exact match; returns `FLB_TRUE` or `FLB_FALSE`. | **MUST REFUSE** — pure read-only lookup predicate; no custody, out-slot, or conditional write effect. |

**Result:** **3 admissible** `quant variant` candidates (all in `include/fluent-bit/flb_mp.h`, all sharing the `eq 0 -> written(subject)` / `ne 0 -> none` pattern) and **7 must-refuse** functions (all pure predicates, comparisons, or scalar mappings with no custody/out/written semantics).

---

## 2. Ready-to-Use Contract Snippets (Strictly Fail-Closed)

All three admissible functions follow `§C04.13.2a` (inline `quant variant { ... };`) and `§C04.23` (`trait ...: quant_variant`).

> **Fail-closed scope note on `*cursor`:** Each `flb_mp_raw_*_header` function both reads `*cursor` on entry (in/out cursor pointer into the caller's read-only `[p, end)` buffer) and advances `*cursor` on `0` return. Because `*cursor` is an already-initialized interior pointer rather than an owned allocation or uninitialized out-slot, it is modeled as `resource_borrowed(cursor)` (never `out(...)`). The single-subject `quant variant` fragment tracks the uninitialized scalar out-parameter (`count` / `length`) via `written(...)`, with no competing `resource_on_return` clauses (per `quant_variant_loader.rs`, inline `quant variant` blocks cannot be combined with legacy `resource_on_return` clauses). Callers that read `*count`/`*length` before testing the saved return code, or mutate/alias the subject across intervening statements, remain refused (`Unknown`).

### 2.1 Inline `quant variant { ... };` Form (`§C04.13.2a`)

```qv
extern fn flb_mp_raw_map_header(cursor: ptr<mut, ptr<const, u8>>,
                                end: ptr<const, u8>,
                                count: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(count);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries written(count);
        on_return(ne, 0) carries none;
    };
};

extern fn flb_mp_raw_str_header(cursor: ptr<mut, ptr<const, u8>>,
                                end: ptr<const, u8>,
                                length: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(length);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries written(length);
        on_return(ne, 0) carries none;
    };
};

extern fn flb_mp_raw_str_header_minimal(cursor: ptr<mut, ptr<const, u8>>,
                                        end: ptr<const, u8>,
                                        length: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(length);
    ensures normal resource_return_none();
    quant variant {
        on_return(eq, 0) carries written(length);
        on_return(ne, 0) carries none;
    };
};
```

### 2.2 Custody-Trait Form (`trait ...: quant_variant`, `§C04.23` / `§C04.13.2a` item 7)

`subject` is intentionally left **required** (no default) so every `impl` must name its exact output formal explicitly (missing `subject` refuses with `QT009`), while the return-code predicate and fragments remain closed by default (`eq 0 -> written`, `ne 0 -> none`).

```qv
trait FlbMpRawHeaderWritten: quant_variant {
    subject: formal;
    success_op: op = eq;
    success_code: int = 0;
    success_fragment: fragment = written;
    failure_fragment: fragment = none;
};

impl FlbMpRawHeaderWritten for flb_mp_raw_map_header {
    subject = count;
};

impl FlbMpRawHeaderWritten for flb_mp_raw_str_header {
    subject = length;
};

impl FlbMpRawHeaderWritten for flb_mp_raw_str_header_minimal {
    subject = length;
};

extern fn flb_mp_raw_map_header(cursor: ptr<mut, ptr<const, u8>>,
                                end: ptr<const, u8>,
                                count: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(count);
    ensures normal resource_return_none();
    quant #via FlbMpRawHeaderWritten;
};

extern fn flb_mp_raw_str_header(cursor: ptr<mut, ptr<const, u8>>,
                                end: ptr<const, u8>,
                                length: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(length);
    ensures normal resource_return_none();
    quant #via FlbMpRawHeaderWritten;
};

extern fn flb_mp_raw_str_header_minimal(cursor: ptr<mut, ptr<const, u8>>,
                                        end: ptr<const, u8>,
                                        length: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cursor);
    ensures normal resource_borrowed(end);
    ensures normal resource_borrowed(length);
    ensures normal resource_return_none();
    quant #via FlbMpRawHeaderWritten;
};
```

# R134-1 probe notes (`flb_json_mut_strncpy`)

Base: `7d7f585b2` (main). Fluent Bit prepared checkout: `1a9b0d532ff372562f215e69d83555599bbaa06e` (`private/fb-1a9b0d532/fluent-bit-clang-source`).

## Source audit

- **Public declaration:** `include/fluent-bit/flb_json.h:50-52`:
  `struct flb_json_mut_val *flb_json_mut_strncpy(struct flb_json_mut_doc *document, const char *value, size_t length);`
- **Definition at `1a9b0d532`:** `src/flb_json.c:1577-1598`.
  - Lines `1583-1585`: returns `NULL` if `document == NULL || value == NULL`.
  - Lines `1587-1590`: calls `mut_value_create(document, FLB_JSON_MUT_STRING)` (`src/flb_json.c:730-747`), which allocates a `struct flb_json_mut_val` via `flb_calloc`, sets `type`, `owner = document`, prepends it to `document->values`, and returns it (or `NULL` on allocation failure).
  - Lines `1592-1595`: calls `flb_sds_create_len(value, length)` (`src/flb_sds.c:58-76`), which allocates a fresh `flb_sds_t` via `sds_alloc`, copies `length` bytes from `value` via `memcpy` (borrowing `value`, retaining no pointer to `value`), and returns the fresh string or `NULL`.
  - On failure at lines `1593-1595` (`result->data.string == NULL`), `flb_json_mut_strncpy` returns `NULL`; the allocated node remains linked in `document->values` with `data.string == NULL`. `flb_json_mut_doc_destroy` (`src/flb_json.c:1482-1523`, specifically `:1495-1505`) walks `document->values`, calls `flb_sds_destroy(value->data.string)` only when `value->type == FLB_JSON_MUT_STRING && value->data.string != NULL`, and calls `flb_free(value)`. Thus the failure path does not leak, and the contract `resource_return_borrowed_from(document, nullable)` holds unconditionally on every path.
- **Call sites at `1a9b0d532`:** 3 call sites across 2 files:
  - `src/flb_json.c:1643` (`flb_json_mut_arr_add_strncpy`)
  - `src/flb_json.c:1802` (`flb_json_mut_obj_add_strncpy`)
  - `src/opentelemetry/flb_opentelemetry_otlp_json.c:519`
- **Live revisions (`66910c10`, `046accf6`, `6d12f29c`):**
  - All three live checkouts have byte-identical `src/flb_json.c` (`diff -q` exit 0 across all three).
  - `flb_json_mut_strncpy` is defined at `src/flb_json.c:1517-1538` with an identical body, and `flb_json_mut_doc_destroy` is at `src/flb_json.c:1422-1463` with identical cleanup logic.
- **Existing repository state:**
  - `flb_json_mut_strncpy` is not declared anywhere in the repository (`git grep -n flb_json_mut_strncpy` exited 1).
  - `providers/quirin-provider-fluent-bit/contracts/fluent_bit/json_mut.qv` already exists and is already listed in `cycle19-resource-contracts.json`, `providers/quirin-provider-fluent-bit/src/lib.rs`, `providers/contract-load-path.json`, `providers/quirin-provider-fluent-bit/contract-inventory.lock`, and `providers/quirin-provider-fluent-bit/contracts.lock`. No hand-maintained list needs modification.

## Base `7d7f585b2` single-unit probe (`src/flb_json.c`)

Ran `target/release/quirin-audit current` via `gate_slot.py audit` with `--contracts-only --load-path providers/contract-load-path.json --selection private/probe/flb-json-only.json --function-linker private/probe/base/fragments --verbose` (exit 0; report `private/probe/base/resource-diagnostics.json`):

- `fluent-bit-core-throttle/src/flb_json.c`: `verdict=Unknown [Safe=10 Pending=0 Unknown=51 Unsafe=0]` (note: `flb_json_tree_destroy` is Unknown here only because `quirin-provider-yyjson` is a user crate not in `providers/contract-load-path.json`; all 10 non-yyjson Safe functions match `findings.md`).
- `flb_json_mut_arr_add_strncpy`: `Unknown` — `Unsupported { description: "call to uncontracted function `flb_json_mut_strncpy`" }`
- `flb_json_mut_obj_add_strncpy`: `Unknown` — `Unsupported { description: "call to uncontracted function `flb_json_mut_strncpy`" }`
- `flb_json_mut_strncpy`: `Unknown` — `Unsupported { description: "call to uncontracted function `mut_value_create`" }`
- Neither `src/flb_json.c` nor `src/opentelemetry/flb_opentelemetry_otlp_json.c` is in the `system` or `slice` live routes.

# R134-1: `flb_json_mut_strncpy` contract

Batch r134 (`src/flb_json.c` Unknowns), card **R134-1**. Branch
`card/r134-1-json-mut-strncpy`, base `7d7f585b2`. Contract-only card: no
analyser code, gateway rule, or Lean change. Pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`.

## Increment

**R134-1-FLB-JSON-MUT-STRNCPY** (batch r134, card R134-1; [report](../../reports/r134-1-flb-json-mut-strncpy/README.md)). Declares public `flb_json_mut_strncpy` (`include/fluent-bit/flb_json.h:50-52`, `src/flb_json.c:1577-1598`) in the existing `quirin-provider-fluent-bit` module `fluent_bit/json_mut.qv` (7 → 8 declarations, 32 → 37 clauses): all three arguments (`document`, `value`, `length`) borrowed, result `resource_return_borrowed_from(document, nullable)`. Audited at `1a9b0d532`: `mut_value_create` (`src/flb_json.c:730-747`) links the node into `document->values`, `flb_sds_create_len` (`src/flb_sds.c:58-76`) copies `value[0..length]` into a fresh `flb_sds_t` without retaining `value`, and on `flb_sds_create_len` failure (`:1593-1595`) the node stays in `document->values` with `data.string == NULL` and is freed without leak by `flb_json_mut_doc_destroy` (`:1495-1505`). Pinned at `1a9b0d532` (471 pinned, 0 flexible, `+ flb_json_mut_strncpy` only); in force at live revisions `66910c10`, `046accf6`, and `6d12f29c` through the `1a9b0d532` identity. No hand-maintained list changed. Single-unit `src/flb_json.c` measurement (`Safe=10, Unknown=51` before and after under `contract-load-path.json`) shows `flb_json_mut_arr_add_strncpy` and `flb_json_mut_obj_add_strncpy` still report `call to uncontracted function flb_json_mut_strncpy` inside `src/flb_json.c` because Rule 13a (`legacy_slot_move_borrow.rs:1304-1355`) withdraws any `DerivedExtent::Borrowed` declaration inside its defining TU when `borrowed_validated` cannot validate the body (`mut_value_create`, Group B1); external callers (verified on a reduced fixture, and `src/opentelemetry/flb_opentelemetry_otlp_json.c:519`) receive the pinned contract immediately. Prediction: `route system` / `none`, `route slice` / `none`.

## Probe and prediction

- Probe notes: [probe.md](probe.md) (commit `281245678`).
- Prediction: [PREDICTION.md](PREDICTION.md) (commit `8b79c7639`, before the
  semantic commit `29d353361`).
  - Live routes (`system`, `slice`): `none` (neither `src/flb_json.c` nor
    `src/opentelemetry/flb_opentelemetry_otlp_json.c` is in those routes).
  - `src/flb_json.c`: predicted `flb_json_mut_arr_add_strncpy` and
    `flb_json_mut_obj_add_strncpy` to move `Unknown → Safe`, and
    `flb_json_mut_strncpy` to stay `Unknown`.

## What changed and soundness argument

Added `flb_json_mut_strncpy` to
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/json_mut.qv` (commit
`29d353361`), with file:line citations and a `NOT CLAIMED` list in the module
header, and regenerated `providers/quirin-provider-fluent-bit/contracts.lock`
and `providers/quirin-provider-fluent-bit/contract-inventory.lock`:

```qcore
extern fn flb_json_mut_strncpy(document: ptr<mut, u8>,
                               value: ptr<const, u8>,
                               length: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(document);
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(length);
    ensures normal resource_return_borrowed_from(document, nullable);
};
```

### Custody audit (`1a9b0d532ff372562f215e69d83555599bbaa06e`)

1. **Null guard (`src/flb_json.c:1583-1585`):** if `document == NULL || value == NULL`, returns `NULL` with no allocation or mutation.
2. **Node allocation (`src/flb_json.c:1587-1590`, callee `mut_value_create` at `:730-747`):** `mut_value_create` allocates a `struct flb_json_mut_val` via `flb_calloc`, sets `type = FLB_JSON_MUT_STRING` and `owner = document`, and prepends it to `document->values`. On allocation failure it logs `flb_errno()` and returns `NULL`. Ownership of the node belongs to `document`.
3. **String copy (`src/flb_json.c:1592`, callee `flb_sds_create_len` at `src/flb_sds.c:58-76`):** allocates a fresh `flb_sds_t` via `sds_alloc(len)` and copies `len` bytes from `value` via `memcpy`, retaining no pointer to `value`. Thus `value` is strictly borrowed.
4. **Failure path (`src/flb_json.c:1593-1595`):** if `flb_sds_create_len` returns `NULL`, `flb_json_mut_strncpy` returns `NULL`, leaving the freshly allocated node linked in `document->values` with `result->data.string == NULL`. This does **not** change the contract and does **not** leak: `flb_json_mut_doc_destroy` (`src/flb_json.c:1482-1523`, specifically `:1495-1505`) walks `document->values`, calls `flb_sds_destroy(value->data.string)` only when `value->type == FLB_JSON_MUT_STRING && value->data.string != NULL`, and frees every node via `flb_free(value)`.
5. **Success path (`src/flb_json.c:1597`):** returns `result`, which is owned by `document->values` and remains valid until `flb_json_mut_doc_destroy(document)`. Hence `resource_return_borrowed_from(document, nullable)` holds unconditionally on every path.
6. **Hand-maintained lists:** none changed; `fluent_bit/json_mut.qv` was already registered in `providers/quirin-provider-fluent-bit/src/lib.rs`, `cycle19-resource-contracts.json`, and `providers/contract-load-path.json`.

### Rule number and Lean

- Rule number: **none** (contract-only card).
- Lean theorems: **none** (no semantic or gateway change).

## Measurement on `src/flb_json.c` and Rule 13a finding

Measured with `target/release/quirin-audit current` on single-file selection
`private/probe/flb-json-only.json` (`--contracts-only --load-path
providers/contract-load-path.json --function-linker ... --verbose`) before
(`7d7f585b2`, `private/probe/base/resource-diagnostics.json`) and after
(`29d353361`, `private/probe/after/resource-diagnostics.json`):

| Scope | Before (`7d7f585b2`) | After (`29d353361`) | Observed movement |
|---|---|---|---|
| `fluent-bit-core-throttle/src/flb_json.c` (61 fns, `contract-load-path.json`) | `Safe=10, Unknown=51` | `Safe=10, Unknown=51` | 0 moved inside `src/flb_json.c` |
| `flb_json_mut_arr_add_strncpy` | `Unknown` (`call to uncontracted function flb_json_mut_strncpy`) | `Unknown` (`call to uncontracted function flb_json_mut_strncpy`) | Unchanged (withdrawn by Rule 13a) |
| `flb_json_mut_obj_add_strncpy` | `Unknown` (`call to uncontracted function flb_json_mut_strncpy`) | `Unknown` (`call to uncontracted function flb_json_mut_strncpy`) | Unchanged (withdrawn by Rule 13a) |
| `flb_json_mut_strncpy` | `Unknown` (`call to uncontracted function mut_value_create`) | `Unknown` (`call to uncontracted function mut_value_create`) | Unchanged (as predicted) |
| External caller fixture (`private/probe/test_strncpy.c::test_caller`, `extract`+`link-audit`) | N/A | `Safe` | Contract in force outside defining TU |

### Why `src/flb_json.c` did not apply `flb_json_mut_strncpy` (Rule 13a)

The contract **was** loaded (verified in
`private/probe/after/resource-diagnostics.contracts.json`: `fluent_bit/json_mut.qv`
SHA-256 `0942fde5b9c8ffa9cf1d6b1cfd607e7e7dff9bb13659a982362b5ebc14e814a4`) and
**was** pinned in force at `1a9b0d532` (`471 recorded, 0 not in force`).

The reason both callers inside `src/flb_json.c` still report
`call to uncontracted function flb_json_mut_strncpy` is **Rule 13a**
(`SLOT-MOVE-AND-INTERIOR-BORROW`), implemented in
`crates/qcore-c-gateway/src/legacy_slot_move_borrow.rs:1304-1355`
(`slot_move_route::settle`, invoked at `crates/qcore-c-gateway/src/legacy_c.rs:3655`):

- For every declared function whose return mode is
  `ResourceReturnMode::Derived { extent: DerivedExtent::Borrowed, .. }`
  (`resource_return_borrowed_from`), if `defined_body(tokens, name)` finds the
  function's definition in the **same translation unit**, `settle` requires
  `borrowed_validated(&body, base, contracts)` to pass; otherwise it withdraws
  `name` from that unit's contract environment.
- Inside `src/flb_json.c`, `flb_json_mut_strncpy` calls `mut_value_create`
  (Group B1, uncontracted and unsummarized), so `borrowed_validated` returns
  `false` and Rule 13a withdraws `flb_json_mut_strncpy` for `src/flb_json.c`.
- Outside `src/flb_json.c`, `defined_body(tokens, "flb_json_mut_strncpy")` is
  `None`, so Rule 13a does **not** withdraw the declaration: external callers
  (such as `src/opentelemetry/flb_opentelemetry_otlp_json.c:519` and our
  reduced fixture `private/probe/test_strncpy.c::test_caller`, verified `Safe`)
  immediately use the pinned contract.

This is a deliberate fail-closed gateway rule, not a provider-lock or load-path
defect. Per the R134-1 scope (contract only, no gateway edits), Rule 13a is
left unchanged and the same-TU validation dependency on `mut_value_create`
(Group B1) is recorded as a follow-up.

## Pin lock and live-revision checks

- `1a9b0d532ff372562f215e69d83555599bbaa06e`: `471 pinned, 0 flexible`
  (`470 → 471`, `+ flb_json_mut_strncpy` only; 0 existing entries changed).
- All three live checkouts have byte-identical `src/flb_json.c` (`diff -q` exit
  0 across all three), with `flb_json_mut_strncpy` at `src/flb_json.c:1517-1538`
  and `flb_json_mut_doc_destroy` at `:1422-1463` matching `1a9b0d532`
  byte-for-byte.

| Revision | `pin --check` exit | Recorded | In force via another rev | Not in force | Stale | `flb_json_mut_strncpy` status |
|---|---|---|---|---|---|---|
| `1a9b0d532ff372562f215e69d83555599bbaa06e` | 0 | 471 | 0 | 0 | 0 | recorded |
| `66910c10a4d7eafa810b84229cf2dcf7b0f26f97` | 1 | 121 | 324 | 26 | 0 | in force via `1a9b0d532` |
| `046accf6aded7906f66a1baf0202da349e521736` | 1 | 180 | 266 | 25 | 0 | in force via `1a9b0d532` |
| `6d12f29c43b6b84fde91f1f124f53a67cf5be08e` | 1 | 36 | 410 | 25 | 0 | in force via `1a9b0d532` |

(Exits of 1 at the three live revisions are for pre-existing entries already
out of force before this card; `flb_json_mut_strncpy` is in force at all three
through the `1a9b0d532` identity, so no per-revision `--function` entry or
omission is needed.)

## Gate table

Per USER DECISION 2026-12-09 (supervisor rescope), this card does not run
`scripts/gate_scope.py` or the full provider workspace test suite; the one full
landing gate runs on `integrate/r134`. All checks below ran on commit
`29d353361` (and records checks on the records tree):

| Command | Exit | Counts / result | Log / receipt |
|---|---|---|---|
| `gate_slot.py build -- cargo build --release --locked -p qcore-audit` | 0 | release binary built | `private/gate-slot/20261209T110548Z-2798673-build.json` |
| `target/release/quirin-audit pin --source-root .../fb-1a9b0d532/fluent-bit-clang-source --crate quirin-provider-fluent-bit` | 0 | 471 pinned, 0 flexible (`+ flb_json_mut_strncpy`) | stdout |
| `target/release/quirin-audit pin --check --source-root .../fb-1a9b0d532/fluent-bit-clang-source --crate quirin-provider-fluent-bit` | 0 | 471 recorded, 0 not in force, 0 stale | stdout |
| `target/release/quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` | 1, 1, 1 | `flb_json_mut_strncpy` in force at all 3 via `1a9b0d532` | see table above |
| `python3 providers/contracts.py sync` | 0 | 471 pinned fluent-bit; `json_mut.qv` 8 decls / 37 clauses | stdout |
| `gate_slot.py short -- python3 providers/contracts.py check` | 0 | all locks, views, linkage, inventories verified | `private/gate-slot/20261209T134523Z-3182878-short.json` |
| `gate_slot.py short -- cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed, 0 failed, 0 ignored | `private/gate-slot/20261209T134516Z-3182825-short.json` |
| `python3 scripts/apply_amendments.py docs/reports/r134-1-flb-json-mut-strncpy/integration-amendments.json --check` | 0 | valid `quirin-amendments/2` | stdout |
| `python3 scripts/check_report_hygiene.py` | 0 | clean | stdout |

## Files likely to conflict

- `providers/quirin-provider-fluent-bit/contracts.lock` (if any other branch adds Fluent Bit pins)
- `providers/quirin-provider-fluent-bit/contract-inventory.lock` (regenerated by `providers/contracts.py sync`)
- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`)

## Follow-ups

- **Same-TU validation of `flb_json_mut_strncpy` in `src/flb_json.c`:** Rule 13a
  (`legacy_slot_move_borrow.rs:1304-1355`) withdraws `flb_json_mut_strncpy`
  inside `src/flb_json.c` until its body validates under `borrowed_validated`,
  which is blocked on `mut_value_create` (Group B1, intrusive pool-list
  allocator). Once Group B1 is resolved, `flb_json_mut_arr_add_strncpy` and
  `flb_json_mut_obj_add_strncpy` will move `Unknown → Safe`.

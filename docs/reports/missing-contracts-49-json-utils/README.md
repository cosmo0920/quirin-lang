# MISSING-CONTRACTS-49-JSON-UTILS

USER DECISION 2026-12-04: work the queue five rows at a time (this is batch
r131, card R131-49). This card is queue row **#49** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
The base is `79563be2f`, and the contracts are pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. The card changes one provider
contract module only. It changes no analyser code, no rule and no Lean.

## Increment

**MISSING-CONTRACTS-49-JSON-UTILS** (USER DECISION 2026-12-04; queue row #49; [report](../../reports/missing-contracts-49-json-utils/README.md)). The new provider module `quirin-provider-fluent-bit:fluent_bit/pack_json_utils.qv` declares seven of the eight row-49 candidates in resource contract v1. Each is checked against its body in `src/flb_pack.c` / `src/flb_utils.c` at `1a9b0d532`. Six are C04.13 return-code dispositions. On a `0` return the out slot holds a fresh malloc-family buffer, which the caller releases with the declared `flb_free`. On a nonzero return the slot is unwritten. The six are:

- `flb_pack_json` and `flb_pack_json_recs`: yyjson backend, `buffer` nullable, because input that is only whitespace returns `0` with a NULL buffer;
- `flb_pack_json_state`, `flb_msgpack_expand_map` and `flb_utils_read_file`: nonnull;
- `flb_utils_url_split`: four slots, `protocol`/`host` nonnull, `port`/`uri` nullable.

`flb_utils_error` borrows `err`. It may call `exit`, and the declaration keeps the fallthrough edge (C04.3.3).

`flb_utils_set_plugin_string_property` is omitted fail-closed. With a NULL `field_storage` it leaves `new_value` with the caller. Otherwise it destroys the slot's old string when that is non-NULL and stores `new_value`. That is a conditional transfer plus a conditional release through a slot, and v1 has no mode for it (vocabulary follow-up). Its 34 census-unit calls are therefore unchanged.

Call sites were re-measured at `1a9b0d532`: 42/27, 35/4, 16/15, 16/12, 15/4, 7/6, 5/5, 4/4. None is a macro or static inline, and none was already declared. The crate was pinned with 0 flexible (423 pinned, 7 added, insertions only). Six declarations are in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. `flb_utils_read_file` was not in force there (`src/flb_utils.c` differs); its body (`return flb_utils_read_file_offset(path, 0, 0, …)`, plain `fopen`) has the same custody, so it was pinned at each with `--function`. `contracts.py sync`/`check` exit 0. The system-route prediction is `none`. One possible move is named: the static `flb_engine_flush_timer_reset` in `src/flb_engine.c` calls `flb_utils_error`.

## Declarations

| Function | Body (`1a9b0d532`) | Parameters | Result / slot |
|---|---|---|---|
| `flb_pack_json` | `src/flb_pack.c:686-693` → `src/flb_pack_json.c:112-119`, `:28-100` → `src/flb_pack.c:400-524` | all others borrowed | `eq 0`: `resource_out(buffer, nullable)`; `ne 0`: `buffer` borrowed (unwritten) |
| `flb_pack_json_recs` | `src/flb_pack.c:699-704`, same route | all others borrowed | same |
| `flb_pack_json_state` | `src/flb_pack.c:774-844`, `:123-166`, `:528-608` | `state` borrowed (its token array stays with it) | `eq 0`: `resource_out(buffer, nonnull)`; `ne 0`: unwritten |
| `flb_msgpack_expand_map` | `src/flb_pack.c:1820-1894` | `map_data`, `kv_arr` (`msgpack_object_kv **`) borrowed | `eq 0`: `resource_out(out_buf, nonnull)`; `ne 0`: unwritten or written NULL |
| `flb_utils_read_file` | `src/flb_utils.c:2274-2277` → `:2193-2272` | `path` borrowed | `eq 0`: `resource_out(out_buf, nonnull)`; `ne 0`: unwritten |
| `flb_utils_url_split` | `src/flb_utils.c:1604-1740` | `in_url` borrowed | `eq 0`: `out_protocol`, `out_host` nonnull, `out_port`, `out_uri` nullable; `ne 0`: all four unwritten |
| `flb_utils_error` | `src/flb_utils.c:105-194` | `err` borrowed | none |

The module header cites each fact by line. Points the audit settles:

- **Backend.** With `opts == NULL`, `flb_pack_json_ext_internal` selects yyjson
  whenever `FLB_HAVE_YYJSON` is defined, and the audited compile database
  defines it (`FLB_YYJSON=ON`). In `pack_json_to_msgpack_yyjson`, an input
  that is only whitespace leaves the loop before anything is packed. It then
  returns `0` with `*buffer = sbuf.data == NULL`, so the slot is nullable.
  The jsmn route has the same shape with a non-NULL buffer, so nullable is
  sound for either build.
- **Allocators.** Every delivered buffer comes from `realloc`
  (`msgpack_sbuffer_write`), `flb_malloc`/`flb_calloc`, `flb_strdup` or
  Monkey's `mk_mem_alloc`, all of them `malloc` in this build
  (`FLB_JEMALLOC=OFF`, no `MALLOC_JEMALLOC`). Callers release with
  `flb_free`, which is declared as `inherit libc::free`
  (`fluent_bit/resource_memory.qv`). So each owned result has a declared
  release.
- **Several conditional slots.** `flb_utils_url_split` is the first C04.13
  declaration with more than one conditional out slot. C04.13 invariant 2
  admits it (each conditional parameter has one clause per class), and the
  loader accepted it at sync and pin. Rule 72 member-slot admission needs
  exactly one out slot, so a caller passing `&ctx->host` keeps refusing.
  That is fail-closed.
- **`flb_utils_error`.** No pointer is taken, stored or returned. The
  `FLB_HAVE_AWS_ERROR_REPORTER` arms (a global reporter) are not in the
  audited compile database. A possible `exit` is kept as a fallthrough
  edge, which C04.3.3 calls a sound path over-approximation. A
  `resource_no_return` would be wrong, because for `err > 201` the function
  returns.

NOT CLAIMED, as listed in the header: the packed bytes and the scalar out
values; that a slot keeps its old value on a nonzero return; the state's
contents and its token array's custody; that `flb_utils_error` returns; the
liveness and nullability of arguments; the Windows bodies.

## Omission

| Function | Body | Reason |
|---|---|---|
| `flb_utils_set_plugin_string_property` | `src/flb_utils.c:2475-2499` | `field_storage == NULL` logs and returns, and `new_value` stays with the caller. Otherwise, when `*field_storage` is non-NULL it is passed to `flb_sds_destroy`, and then `*field_storage = new_value`. This is a conditional ownership transfer (on the nullness of `field_storage`) plus a release of the slot's old pointee. `resource_consumed(new_value)` would hide a leak on the NULL arm. `resource_slot_moved` cannot name `new_value` as the slot's new pointee. v1 has no mode that states "consume `p` into slot `s`, releasing `*s`". |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt).
[scripts/system_refs.sh](scripts/system_refs.sh) writes
[run/probe-system-refs.txt](run/probe-system-refs.txt), which covers the
census and system units. Figures are calls/files in `src/` and `plugins/`,
with the queue's figures in parentheses:

| Function | `1a9b0d532` | queue |
|---|---|---|
| `flb_pack_json` | 42/27 (the script's 43/28 counts a comment, `src/flb_pack.c:770`) | 42/27 |
| `flb_utils_set_plugin_string_property` | 35/4 | 35/4 |
| `flb_utils_url_split` | 16/15 | 16/15 |
| `flb_pack_json_state` | 16/12 | 16/12 |
| `flb_utils_error` | 15/4 | 15/4 |
| `flb_utils_read_file` | 7/6 | 7/6 |
| `flb_pack_json_recs` | 5/5 | 5/5 |
| `flb_msgpack_expand_map` | 4/4 | 4/4 |

Every candidate has one definition in `src/` and a plain prototype in
`include/fluent-bit/`. None is a macro or static inline, and none was
declared under `providers/*/contracts`.

Census-unit callers: `flb_utils_set_plugin_string_property` only
(`src/flb_output.c` 18, `src/flb_input.c` 14, `src/flb_filter.c` 2), and it
is omitted. System units: `src/flb_engine.c` calls `flb_utils_error` once.

## Measurement

The prediction is in [PREDICTION.md](PREDICTION.md) (`route system` /
`none`, with the one possible `flb_engine_flush_timer_reset` move named).
It was committed (`1403d3c3d`) after the probe (`8410b9ad6`) and before the
semantic commit. As the batch brief requires, this card does not run the
system route, opt-in current or the full-route audits; the integrator
measures the batch. No moved row is claimed, and no Unknown -> Safe move is
claimed.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 423 pinned, 0 flexible. It added the
  seven new entries, and no existing entry changed. The first `contracts.py
  sync` (before the pin) exited 1, asking for the pin, as designed. After
  the pin, `sync` exited 0 and `check` exited 0. `contract-inventory.lock`
  records `fluent_bit/pack_json_utils.qv`.
- Live routes' revisions (USER DECISION 2026-12-05). `pin --check` (read only):

  | Revision | This card's 7 | Crate-wide line (first check) |
  |---|---|---|
  | `66910c10` | 6 in force through `1a9b0d532`; `flb_utils_read_file` not in force (source-changed) | 120 recorded, 285 via another, 18 not in force, 0 stale |
  | `046accf6` | same | 179 recorded, 227 via another, 17 not in force, 0 stale |
  | `6d12f29c` | same | 32 recorded, 374 via another, 17 not in force, 0 stale |

  The other not-in-force entries belong to landed declarations of other
  cards and were left alone (no withdrawals). At all three revisions,
  `flb_utils_read_file` is `return flb_utils_read_file_offset(path, 0, 0,
  out_buf, out_size);` (`src/flb_utils.c:2115-2118`), and its callee
  (`:2120-2188`) is byte-identical across the three: plain `fopen` instead
  of the later `nofollow` switch, and the same failure returns, `flb_calloc`
  check, `free` on a read error and `*out_buf = buf` before `0`. Custody is
  unchanged, so it was pinned with `--function flb_utils_read_file` at each
  revision (exit 0 each). Sync and check were then rerun (0/0), and the
  read-only checks report all seven in force at each revision.
- Hand-maintained lists: `providers/quirin-provider-fluent-bit/src/lib.rs`
  (`CONTRACTS`, sorted before `parser_lua_sp_blob.qv`) and
  `cycle19-resource-contracts.json` (end of the fluent-bit group).
- No host path under `providers/`.

## Files likely to conflict

R131-50 and R131-51 (same crate), and R131-INSTANCE-CONSTRUCTORS, also touch:

- `providers/quirin-provider-fluent-bit/contracts.lock` and
  `contract-inventory.lock`: rerun pin and sync, or take the union of
  entries;
- `providers/quirin-provider-fluent-bit/src/lib.rs` and
  `cycle19-resource-contracts.json`: keep every card's line;
- `providers/contract-load-path.json`;
- `docs/reports/INDEX.md`: regenerate it.

## Follow-ups

- **Slot replacement vocabulary.** `flb_utils_set_plugin_string_property`
  (35 calls, 34 of them in census units) needs a mode that consumes a value
  into a caller slot and releases the slot's old pointee. One possible
  spelling is `resource_slot_replaced(slot, value, nullable)`. It would also
  need a non-NULL premise on `slot`, because the NULL arm keeps `new_value`
  with the caller. Today every caller passes `&ins->field` (a member of an
  instance the caller owns), so rule 72's caller-object premise would also
  have to cover that slot.
- **Multiple-slot member admission.** Rule 72 admits a member out slot only
  for a single-out callee. `flb_utils_url_split` callers that pass
  `&ctx->protocol` and similar stay Unknown.

## Gate

Every command ran through `private/toolchain/env.sh`, and builds ran under
`scripts/gate_slot.py`. Logs are under the worktree's `private/mc49/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 79563be2f --out private/gate` (scoped; head `885bb5cf4`; the working tree equals records commit `b0bc6f55c`, before this table was added) | 0 | 17 steps passed. **Root:** fmt 0; Clippy 0 (4 scoped runs). **Rust suite:** 279 units, 3,541 passed, 0 failed, 10 ignored (2,076 s). **Probes:** 0 / 0. **Python:** 861 tests OK. **Provider packages:** built and verified. **Provider workspace tests:** 190 passed, 0 failed, 1 ignored (27,211 s under contention). **Provider fmt:** 0. **Provider Clippy:** 0 (13,195 s, mostly waiting in the queue). |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` (build slot, before the gate) | 0 | 4 passed (doc-tests 0) |
| `providers/contracts.py sync`: before the pin / after the pin / after the live `--function` pins | 1 / 0 / 0 | The first run asks for the pin, as designed. |
| `providers/contracts.py check`: after the first pin / after the live pins (final module text) | 0 / 0 | |
| `quirin-audit pin` at `1a9b0d532` | 0 | 423 pinned, 0 flexible, 7 added |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` (first run) | 1 / 1 / 1 | This card: 6 in force; `flb_utils_read_file` not in force (source changed). |
| `quirin-audit pin --function flb_utils_read_file` at the three revisions | 0 / 0 / 0 | recorded at each |
| `quirin-audit pin --check` at the three revisions (after) | 1 / 1 / 1 | This card's 7 are in force at each. Crate-wide (recorded / via another revision / not in force): 121 / 285 / 17, 180 / 227 / 16, 33 / 374 / 16; 0 stale. The remaining not-in-force entries belong to other cards' declarations. |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py`, `scripts/build_docs_index.py` | 0 / 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

Logs:

- `private/mc49/`: `build`, `sync1-3`, `pin`, `check`, `check2`, `check-<rev>`, `pinfn-<rev>`, `live2/`, `cratetest` and `gate.log`.
- `private/gate/`: `gate.json` and the per-step logs.

Other required checks:

- **Windows-target Clippy:** not needed. The only Rust change is the `CONTRACTS` entry in `src/lib.rs`.
- **LLP64 scan:** not needed. No test fixture changed.
- **Lean:** no change.

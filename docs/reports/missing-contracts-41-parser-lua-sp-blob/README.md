# MISSING-CONTRACTS-41-PARSER-LUA-SP-BLOB

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r128, rows #37-#41). Queue row **#41** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `99e33064a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (provider contract modules only).

## Increment

**MISSING-CONTRACTS-41-PARSER-LUA-SP-BLOB** (USER DECISION 2026-12-04; queue row #41; [report](README.md)). Three new provider modules named `parser_lua_sp_blob.qv`, one per Fluent Bit source directory (2026-12-04 placement decision), declare ten of the twelve row-41 candidates in resource contract v1, each body read at `1a9b0d532` and each defining unit confirmed in the Linux compile database (`FLB_LUAJIT`, `FLB_SQLDB`, `FLB_STREAM_PROCESSOR` ON): `quirin-provider-fluent-bit:fluent_bit/parser_lua_sp_blob.qv` (`src/`) declares `flb_parser_decoder_list_destroy` and `flb_luajit_destroy` as unconditional releases of a non-NULL argument, and `flb_parser_tm2time_parser`, `flb_parser_time_lookup`, `flb_blob_db_unlock`, `flb_blob_db_file_set_aborted_state` and `flb_blob_db_file_fetch_part_count` as borrow-all (the unlock stays borrow-only like the declared `flb_sqldb_lock`/`unlock` and `flb_lock_release`); `fluent_bit/stream_processor/parser_lua_sp_blob.qv` declares `flb_sp_aggregate_node_destroy` (releases non-NULL `aggr_node`, borrows `cmd`); `fluent_bit/stream_processor/parser/parser_lua_sp_blob.qv` declares `flb_sp_cmd_destroy` (releases non-NULL `cmd`) and `flb_sp_cmd_stream_prop_get` (result borrowed from `cmd`, nullable). Omitted fail-closed: `flb_lua_pushmsgpack` (Lua allocation can raise a Lua error, a non-local exit the vocabulary cannot state, and `lua_getglobal` can run an `__index` metamethod) and `flb_lua_tompack` (writes through the caller's `mpack_writer_t`, whose installed `flush` and `error_fn` callbacks have unproven effects). Call sites re-measured at `1a9b0d532` (9/2, 8/1, 7/2, 7/1, 6/2, 6/3, 6/2, 5/1, 4/1, 5/3, 5/5, 5/5; none a macro or static inline). Pinned with 0 flexible (378 pinned); `contracts.py sync`/`check` exit 0. Not measured by this card (batch brief: the fluent-bit-system route stalls on this host; the integrator measures the batch once): no moved row and no Unknown -> Safe is claimed; the prediction (no system row can move: no system unit names any candidate) rests on the probe.

## Declarations

| Function | Module (source directory) | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|---|
| `flb_parser_tm2time_parser` | `fluent_bit/parser_lua_sp_blob.qv` (`src/`) | `src/flb_parser.c:685-696` | `src`, `parser` borrowed | none (`time_t`) |
| `flb_parser_time_lookup` | same | `src/flb_parser.c:1907-2073` | all six borrowed | none |
| `flb_parser_decoder_list_destroy` | same | `src/flb_parser_decoder.c:747-777` | `resource_released(list, nonnull)` | none |
| `flb_luajit_destroy` | same | `src/flb_luajit.c:76-81` | `resource_released(lj, nonnull)` | none |
| `flb_blob_db_unlock` | same | `src/flb_blob_db.c:341-346` | `context` borrowed | none |
| `flb_blob_db_file_set_aborted_state` | same | `src/flb_blob_db.c:464-495` | `context`, `id`, `state` borrowed | none |
| `flb_blob_db_file_fetch_part_count` | same | `src/flb_blob_db.c:1369-1398` | `context`, `file_id` borrowed | none |
| `flb_sp_aggregate_node_destroy` | `fluent_bit/stream_processor/parser_lua_sp_blob.qv` (`src/stream_processor/`) | `src/stream_processor/flb_sp.c:589-623` | `cmd` borrowed; `resource_released(aggr_node, nonnull)` | none |
| `flb_sp_cmd_destroy` | `fluent_bit/stream_processor/parser/parser_lua_sp_blob.qv` (`src/stream_processor/parser/`) | `src/stream_processor/parser/flb_sp_parser.c:54-97` | `resource_released(cmd, nonnull)` | none |
| `flb_sp_cmd_stream_prop_get` | same | `src/stream_processor/parser/flb_sp_parser.c:494-517` | `cmd`, `key` borrowed | `resource_return_borrowed_from(cmd, nullable)` |

Custody notes (each module header cites every fact by file:line and lists
what is NOT CLAIMED):

- The four releases free their argument on every path with no guard (each
  dereferences it first), so `nonnull`. Every interior they free (decoder
  rules and keys; aggregate strings, group-by numbers and the fixed static
  `aggregate_func_destroy` table's per-key data; command keys, group-by keys,
  properties, conditions, `tmp_subkeys`) belongs to the released object.
  `flb_sp_aggregate_node_destroy` calls only that fixed static table, not a
  plugin callback. `flb_luajit_destroy`'s `lua_close` runs the state's own Lua
  finalizers over objects inside `lj->state`; their script-defined effects are
  recorded as NOT CLAIMED.
- `flb_sp_cmd_stream_prop_get` returns `prop->val` of a property node held in
  `cmd->stream_props` (freed by `flb_sp_cmd_destroy`), or `NULL`.
- The blob-DB helpers only bind, step and reset interior prepared statements
  between `flb_sqldb_lock(context->db)` and `flb_sqldb_unlock(context->db)`;
  `flb_blob_db_unlock` returns `flb_lock_release(&context->global_lock, ...)`.
  Rows 13 and 20 declared `flb_sqldb_lock`/`unlock` and `flb_lock_release`
  borrow-only (a lock state change is not a resource custody change); this
  stays consistent. `flb_blob_db_lock` is not a row-41 candidate and is not
  declared.
- The parser time helpers take `const struct flb_tm *` / `struct flb_tm *`,
  `struct flb_parser *` and `double *`: no pass-by-value struct. `time_t` is
  spelled `i64`, as in `quirin-provider-libc:libc/time.qv`.

## Omissions

| Function | Reason (fail-closed) |
|---|---|
| `flb_lua_pushmsgpack` (`src/flb_lua.c:244-340`) | Every array/map/string arm allocates on the Lua heap (`lua_createtable`, `lua_pushlstring`, `flb_lua_setmetatable` at `:69-88`), which raises a Lua memory error (a `longjmp` through LuaJIT's error path) on failure, and the NIL arm's `lua_getglobal` (`:255`) can run an `__index` metamethod of the globals table. The vocabulary has no non-local-exit form (contract spec C04 on `resource_no_return`: non-local exits are not given ordinary call semantics), so an ordinary declaration would mismodel the call. |
| `flb_lua_tompack` (`src/flb_lua.c:686-773`) | Writes through the caller's `mpack_writer_t`; mpack invokes the writer's installed `flush` callback (`lib/mpack-amalgamation-1.1.1/src/mpack/mpack.c:1333`, `:1464`, `:1534`) and `error_fn` (`:1322-1323`; `mpack.h:3360` documents that an error handler may `longjmp`): callbacks with unproven effects. It also recurses through `lua_tomap_mpack`/`try_to_convert_data_type_mpack`. |

Row 25's landed `flb_lua_tomsgpack` (borrow-all, `fluent_bit/mp_chunk_record_pack.qv`)
has the same shape over a `msgpack_packer` callback; re-auditing it is outside
this card and is listed as a follow-up.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_sp_aggregate_node_destroy` 9/2 (10/2), `flb_lua_tompack` 8/1 (9/1),
`flb_parser_decoder_list_destroy` 7/2 (8/2), `flb_blob_db_unlock` 7/1 (8/2),
`flb_lua_pushmsgpack` 6/2 (7/2), `flb_sp_cmd_stream_prop_get` 6/3 (7/3),
`flb_sp_cmd_destroy` 6/2 (7/2), `flb_blob_db_file_set_aborted_state` 5/1
(7/2), `flb_blob_db_file_fetch_part_count` 4/1 (6/1), `flb_luajit_destroy`
5/3 (6/3), `flb_parser_tm2time_parser` 5/5 (6/6), `flb_parser_time_lookup`
5/5 (6/6). No candidate is a macro or a static inline; every defining unit is
in the prepared Linux `compile_commands.json`, compiled with
`-DFLB_HAVE_LUAJIT -DFLB_HAVE_SQLDB -DFLB_HAVE_STREAM_PROCESSOR`. The two
blob-DB state helpers also have `#else` stubs (`src/flb_blob_db.c:1437`,
`:1557`) that the build does not compile. None was declared under
`providers/*/contracts` before (rows 24 and 25 declared only
`flb_sp_cmd_key_del` and `flb_lua_tomsgpack`).

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`144c44ca8`) before the semantic commit. The probe
([scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt)) finds no candidate in
any of the eight fluent-bit-system units; the only family references are
`flb_sp_do` (`src/flb_input_chunk.c:3458`) and `flb_sp_fd_event`,
`flb_sp_create`, `flb_sp_destroy` (`src/flb_engine.c`), none declared here.

**Not measured by this card**, per the batch brief: the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and the
integrator measures the batch once; opt-in current is likewise left to the
integrator. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear: only in units calling the ten (`src/stream_processor/*.c`,
`src/stream_processor/parser/flb_sp_parser.c`, `src/flb_parser*.c`,
`src/flb_luajit.c`, `src/flb_blob_db.c`, `plugins/out_s3/s3.c`,
`plugins/filter_lua/lua.c`, `plugins/processor_fts/fts_runtime.c`). The four
releases can also expose a real double release or use after release of a
caller.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 378 pinned, 0 flexible (368 before),
  the ten new entries added, no existing entry changed (the lock diff is
  insertions only). The first pin attempt, before `contracts.py sync` had
  written the load path, refused with QI014 (unlisted modules), as designed.
- `python3 providers/contracts.py sync` before the pin: exit 1 asking for the
  pin, as designed; after the pin, `sync` and `check`: see the gate table.
  `contract-inventory.lock`: `fluent_bit/parser_lua_sp_blob.qv` 7
  declarations / 30 clauses, `fluent_bit/stream_processor/parser_lua_sp_blob.qv`
  1 / 4, `fluent_bit/stream_processor/parser/parser_lua_sp_blob.qv` 2 / 7; all
  ten load into the `functions` table. The crate's `src/lib.rs` `CONTRACTS`
  table and the root `cycle19-resource-contracts.json` list the three modules
  by hand.
- No host path in `providers/`.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (sorted
insertions; resolve by union, then re-run pin and sync), `docs/reports/INDEX.md`
and `docs/reports/README.md` (regenerate) and the queue row #41 line of
`missing-contracts-queue.md`. The other four r128 cards add modules in the
same crate. No hook point in any analyser crate.

## Follow-ups

- Re-audit row 25's `flb_lua_tomsgpack` (declared borrow-all) against the
  reasons this card omits `flb_lua_tompack`: it writes through a
  `msgpack_packer` whose callback is caller-installed and runs Lua API calls
  that may raise. Not changed here (outside this row; a withdrawal is an
  integrator decision).
- Observed, outside custody: `flb_parser_time_lookup` leaks its local
  `time_buf` on the two zone-lookup failure arms (`src/flb_parser.c:1975`,
  `:1980`) when the time string exceeds 63 bytes; `flb_sp_cmd_destroy` frees
  the stream properties only when `stream_name` is set.

## Gate

Every command through `private/toolchain/env.sh`, builds and tests under
`scripts/gate_slot.py`; logs under the worktree's `private/mc41/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 99e33064a` (scoped; run on `fa3a269fa`) | 0 | 17 steps passed: fmt, clippy, `rust-suite` (279 units, 3,536 passed, 0 failed, 10 ignored), both reevaluation probes, Python (861 tests), provider package build/verify, provider workspace tests (190 passed, 1 ignored), provider fmt and clippy |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 + 0 passed |
| `providers/contracts.py sync` (after the pin) / `check` (after the pin and again after the gate) | 0 / 0 / 0 | |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | the index regenerated; the two generators changed no file |

No Rust code changed (the `src/lib.rs` `CONTRACTS` entries aside), so no
Windows-target Clippy; no test fixture changed, so no LLP64 scan. No Lean
change.

## Pins at the live routes' revisions

USER DECISION 2026-12-05 ("Pin at audited revisions"). `quirin-audit pin
--source-root <tree> --check --crate quirin-provider-fluent-bit` (read only;
logs `private/mc41/pin-check-*.log`) at each live route's revision:

| Revision (route) | Crate summary (exit 1: other modules' declarations not in force) | This card's ten |
|---|---|---|
| `66910c10` (corpus / twelve-home) | 82 recorded, 248 in force through another revision, 48 not in force, 0 stale | 10 of 10 in force through the `1a9b0d532` identity |
| `046accf6` (system) | 147 recorded, 190 in force through another revision, 41 not in force, 0 stale | 10 of 10 in force through the `1a9b0d532` identity |
| `6d12f29c` (slice) | 0 recorded, 337 in force through another revision, 41 not in force, 0 stale | 10 of 10 in force through the `1a9b0d532` identity |

Every declaration's audited sites match the reviewed `1a9b0d532` identity at
all three revisions, so no `--function` pin was needed, no revision-specific
omission arises and `contracts.lock` is unchanged by this step.

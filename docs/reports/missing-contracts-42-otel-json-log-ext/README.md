# MISSING-CONTRACTS-42-OTEL-JSON-LOG-EXT

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r129). Queue row **#42** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `10716d0c9`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (provider contract modules only).

## Increment

**MISSING-CONTRACTS-42-OTEL-JSON-LOG-EXT** (USER DECISION 2026-12-04; queue row #42; [report](README.md)). The row's candidates span two Fluent Bit source directories, so per the 2026-12-04 placement decision two new provider modules share the base name: `quirin-provider-fluent-bit:fluent_bit/otel_json_log_ext.qv` (`src/flb_log.c`, `src/flb_json.c`) and `fluent_bit/opentelemetry/otel_json_log_ext.qv` (`src/opentelemetry/`). They declare all eight row-42 candidates in resource contract v1, each body read at `1a9b0d532`: `flb_log_cache_destroy`, `flb_log_metrics_destroy` and `flb_opentelemetry_logs_json_cfl_destroy` each release a nullable argument (a leading NULL guard, then the argument is freed on every non-NULL path with only its own members); `flb_json_mut_obj_add_int` borrows every argument (the value node is owned by `document`, as the declared `flb_json_mut_obj_add_uint`); `flb_otel_utils_find_map_entry_by_key` is read-only; `flb_otel_utils_json_payload_append_converted_value` copies `object` into `encoder` through the msgpack packer and retains no pointer to it; `flb_otel_utils_clone_kvlist_from_otlp_json_array` inserts deep copies into `target` (strings and bytes with `referenced` false, keys copied, a failed insert's variant destroyed by the helper); `flb_otel_utils_json_payload_get_wrapped_value` delivers through `value` an interior pointer of `wrapper`, written only on its success path, declared as a nullable derived out slot (`resource_out_derived(value, wrapper, nullable)`, C04.16). No candidate is omitted. Call sites re-measured at `1a9b0d532`: 159/6, 8/1, 7/2, 6/2, 6/2, 5/4, 5/1, 5/2; none is a macro or static inline. Pinned with 0 flexible (413 pinned, 8 added, insertions only); `contracts.py sync`/`check` exit 0. At the live routes' revisions (`66910c10`, `046accf6`, `6d12f29c`) five declarations are in force through the `1a9b0d532` identity; `get_wrapped_value` and `clone_kvlist_from_otlp_json_array` changed source but not custody and are pinned there with `--function`; `flb_opentelemetry_logs_json_cfl_destroy` does not exist there (revision-specific omission, withheld). Not measured by this card (batch brief: the fluent-bit-system route stalls on this host, and the integrator measures the batch once), so no moved row and no Unknown -> Safe is claimed. The prediction (no system row can move, because no system unit names a row-42 candidate) rests on the probe.

## Declarations

| Function | Module | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|---|
| `flb_log_cache_destroy` | `fluent_bit/otel_json_log_ext.qv` | `src/flb_log.c:612-629` | `resource_released(cache, nullable)` | none |
| `flb_log_metrics_destroy` | `fluent_bit/otel_json_log_ext.qv` | `src/flb_log.c:916-925` | `resource_released(metrics, nullable)` | none |
| `flb_json_mut_obj_add_int` | `fluent_bit/otel_json_log_ext.qv` | `src/flb_json.c:1716-1735`, `:730-747`, `:1869-1880` | all borrowed | none |
| `flb_otel_utils_find_map_entry_by_key` | `fluent_bit/opentelemetry/otel_json_log_ext.qv` | `src/opentelemetry/flb_opentelemetry_utils.c:100-145` | all borrowed | none |
| `flb_otel_utils_json_payload_get_wrapped_value` | `fluent_bit/opentelemetry/otel_json_log_ext.qv` | `flb_opentelemetry_utils.c:147-282` | all borrowed; `resource_out_derived(value, wrapper, nullable)` | none |
| `flb_otel_utils_json_payload_append_converted_value` | `fluent_bit/opentelemetry/otel_json_log_ext.qv` | `flb_opentelemetry_utils.c:284-363`, `:365-711`, `src/flb_log_event_encoder_primitives.c:35-160` | all borrowed | none |
| `flb_otel_utils_clone_kvlist_from_otlp_json_array` | `fluent_bit/opentelemetry/otel_json_log_ext.qv` | `flb_opentelemetry_utils.c:1217-1256`, `:829-874`, `:921-1215`; `lib/cfl/src/cfl_kvlist.c:439-496` | all borrowed | none |
| `flb_opentelemetry_logs_json_cfl_destroy` | `fluent_bit/opentelemetry/otel_json_log_ext.qv` | `src/opentelemetry/flb_opentelemetry_logs_json.c:1499-1509` | `resource_released(result, nullable)` | none |

Borrow and ownership of the `flb_otel_utils_*` family, as the row asked:

- **`get_wrapped_value`** is the only one that hands a pointer back. `*value`
  is `&map->ptr[0].val` of `wrapper`'s one-entry map (`:166`) or of that
  value's own `values` map (`:239`, `:248`): member reads from `wrapper`, no
  allocation. It is written only on the success path and only when `value`
  is non-NULL (`:273-274`); every error path returns with `*value` untouched,
  which C04.16 admits ("or leave `*endptr` untouched"). Declared as a
  nullable derived out slot, so a caller cannot release the delivered pointer
  (refusal, Unknown), releasing `wrapper`'s base invalidates it, and a slot
  already holding a tracked identity refuses (`out-derived-undecided`). In
  `flb_opentelemetry_utils.c` itself the declaration is withdrawn by rule 13a
  (the body tests `value`), so it stands only in caller units.
- **`append_converted_value`** recurses through the array, map, kvlist and
  unwrapped-value converters (`:365-711`). Every value reaches the encoder
  through `flb_log_event_encoder_append_value` (`:35-160` of the primitives),
  which packs it with `msgpack_pack_*`: a copy. The scope begin/commit/
  rollback helpers are static inlines over the encoder's own dynamic field
  (`flb_log_event_encoder_primitives.h:210-310`). The `bytesValue` decode
  buffer is local and freed (`:428`).
- **`clone_kvlist_from_otlp_json_array`** builds fresh variants that copy
  strings and bytes (`referenced` `CFL_FALSE`), and inserts them with
  `cfl_kvlist_insert_s`, which copies the key and never frees the value. The
  entry helper destroys its own variant when the insert fails (`:865-869`).
  `target` gains only entries it owns and no pointer into the msgpack input.
- **`find_map_entry_by_key`** only reads.

Already declared and not redeclared: `flb_json_mut_obj_add_val`,
`flb_json_mut_obj_add_uint` (`json_mut.qv`), `flb_mp_chunk_cobj_destroy`
(`mp_cobj_json_time.qv`). None of the eight candidates was declared before.

## Omissions

None at `1a9b0d532`: every candidate's custody is unconditional on every
path. Revision-specific: `flb_opentelemetry_logs_json_cfl_destroy` is absent
at `66910c10`, `046accf6` and `6d12f29c` and stays withheld there (see Pin
and provider checks). The two
release-by-NULL-guard destroys free nested members conditionally
(`metrics->cmt` when set, the cache entries in a loop), but those are the
argument's own members. The argument itself is freed on every non-NULL path.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses):
`flb_otel_utils_find_map_entry_by_key` 159/6 (160/6),
`flb_log_metrics_destroy` 8/1 (9/1),
`flb_otel_utils_json_payload_append_converted_value` 7/2 (8/2),
`flb_opentelemetry_logs_json_cfl_destroy` 6/2 (7/2),
`flb_otel_utils_clone_kvlist_from_otlp_json_array` 6/2 (7/3),
`flb_otel_utils_json_payload_get_wrapped_value` 5/4 (6/4),
`flb_json_mut_obj_add_int` 5/1 (6/2), `flb_log_cache_destroy` 5/2 (6/2).
No candidate is a macro or a static inline; each has one definition.
`flb_log_metrics_destroy` has external linkage but no header prototype; all
its callers are in `src/flb_log.c`.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`e922ce60a`) before the semantic commit. The probe
([scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt)) finds no row-42
candidate in any of the eight fluent-bit-system units.

**Not measured by this card.** Per the batch brief, the fluent-bit-system
route stalls on this host over the prepared `1a9b0d532` inputs (r126), and
the integrator measures the batch once. Opt-in current is also left to the
integrator. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed.

Where a move could appear: only in units calling the declared functions
(`src/flb_log.c`, `src/flb_worker.c`, `src/opentelemetry/*.c`,
`plugins/in_opentelemetry/opentelemetry_logs.c`,
`plugins/out_opentelemetry/opentelemetry_logs.c`).

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0. 413 pinned, 0 flexible (405 before).
  The eight new entries were added, and no existing entry changed: the lock
  diff is insertions only.
- `python3 providers/contracts.py sync`: exit 1 before the pin (asking for
  it, as designed), exit 0 after. `contracts.py check`: exit 0. In
  `contract-inventory.lock`, `get_wrapped_value` loads into the `retaining`
  table, the same as the declared `flb_hash_table_get` (also a
  `resource_out_derived` declaration). The other seven load into the
  ordinary `functions` table. The crate's `src/lib.rs` `CONTRACTS` table and
  the root `cycle19-resource-contracts.json` gain the two modules by hand, in
  sorted position (sync writes neither).
- No host path was added under `providers/`.
- Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited
  revisions"): `quirin-audit pin --source-root <tree> --check --crate
  quirin-provider-fluent-bit` (read only) at `66910c10` (corpus/twelve-home),
  `046accf6` (system) and `6d12f29c` (slice).
  - Before the function pins: 19 / 18 / 18 not in force. That is the
    batch base's 16 / 15 / 15 plus three new entries at each revision.
  - Five of the new declarations (`flb_log_cache_destroy`,
    `flb_log_metrics_destroy`, `flb_json_mut_obj_add_int`,
    `flb_otel_utils_find_map_entry_by_key`,
    `flb_otel_utils_json_payload_append_converted_value`) are in force at
    every revision through the `1a9b0d532` identity.
  - `flb_otel_utils_json_payload_get_wrapped_value` (source changed).
    `src/opentelemetry/flb_opentelemetry_utils.c` is byte-identical across
    the three live trees, and the body is at `:77-211`. The only difference
    from `1a9b0d532` is that `bytesValue` accepts only a `BIN` value (no
    `STR`). `*value` is still `kv_value`, derived from `wrapper`, and is
    written only on success when `value` is non-NULL. Custody is unchanged,
    so it was pinned with `--function` at each revision.
  - `flb_otel_utils_clone_kvlist_from_otlp_json_array` (source changed):
    `:1133-1155`, helpers at `:793-1131`. The loop returns `-1` at the first
    invalid element instead of skipping it, and there is no `flb_warn`.
    Strings and bytes are still copied (`CFL_FALSE`, `:874-876`,
    `:912-914`, `:1104-1111`). `cfl_variant.c` is byte-identical to
    `1a9b0d532`, and the live `cfl_kvlist_insert_s` still copies the key and
    never frees the value. Entries inserted before an early `-1` stay owned
    by `target`. Custody is unchanged, so it was pinned with `--function` at
    each revision.
  - `flb_opentelemetry_logs_json_cfl_destroy` does not exist at any live
    revision: `flb_opentelemetry_logs_json.c` is absent there. This is a
    revision-specific omission, and the entry stays withheld at those
    revisions.
  - After the function pins: 17 / 16 / 16 not in force. Of this card's
    entries, only `flb_opentelemetry_logs_json_cfl_destroy` is among them.
    Each check exits 1 because of the other modules' known entries (r128
    table). The lock diff is still insertions only: identities were added
    and nothing was removed.
  - Logs: `private/mc42/pincheck-*.log` (before), `pinfn-*.log` (pins),
    `pincheck2-*.log` (after).

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json` and `cycle19-resource-contracts.json`.
These are sorted insertions or generated; resolve them by re-running pin and
sync. Also `docs/reports/INDEX.md` and `docs/reports/README.md` (regenerate)
and the row #42 line of `missing-contracts-queue.md`. No hook point in any
analyser crate.

## Follow-ups

None registered: row #42 has no matrix follow-up. The one revision-specific
omission is recorded in the queue row and resolves itself when the live
routes move to a revision that has `flb_opentelemetry_logs_json.c`.

## Gate

Every command ran through `private/toolchain/env.sh`, with builds and tests
under `scripts/gate_slot.py`. Logs are under the worktree's `private/mc42/`
and `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 10716d0c9 --out private/gate` (scoped). It started on `841ba5719`, the semantic commit. The later commits are records only, and the gate was not rerun for them | 0 | 17 steps passed: fmt, clippy (5 targets), `rust-suite` 279 units / 3,540 passed / 0 failed / 10 ignored (43 selected test targets, incl. `neighbours`), both re-evaluation probes, Python 861 tests, provider package build/verify, provider workspace tests 190 passed / 1 ignored (19,784 s under contention), provider fmt, provider clippy |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 + 0 passed |
| `providers/contracts.py check` | 0 | |
| `quirin-audit pin --check` at `66910c10`, `046accf6`, `6d12f29c` (after the function pins) | 1 each | 17 / 16 / 16 not in force. Of this card's entries, only the absent `flb_opentelemetry_logs_json_cfl_destroy` is among them; the rest are other modules' known entries |
| `scripts/check_report_hygiene.py` | 0 | |
| `apply_amendments.py integration-amendments.json --check` | 0 | |
| `build_docs_index.py`, `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | the index rewrote `docs/reports/INDEX.md` and `docs/reports/README.md` (committed); the generators changed no file |

No Rust code changed apart from the `src/lib.rs` `CONTRACTS` entries, so
Windows-target Clippy was not run. No test fixture changed, so no LLP64 scan
was needed. No Lean change, and no `#view_of`, so `views --check` was not
required.

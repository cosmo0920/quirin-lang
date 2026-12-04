# MISSING-CONTRACTS-35-MP-COBJ-PACK-EXT

USER DECISION 2026-12-04 (work the remaining missing-contract rows five at a
time; batch r127, cards #32-#36). Queue row **#35** of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `27f1d9c55`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-35-MP-COBJ-PACK-EXT** (USER DECISION 2026-12-04; queue row #35; [report](README.md)). New provider module `quirin-provider-fluent-bit:fluent_bit/mp_cobj_pack_ext.qv` declares seven of the nine row-35 candidates in resource contract v1, each body read at `1a9b0d532` (all defined directly in `src/`: `flb_mp.c`, `flb_pack.c`): `flb_mp_chunk_cobj_count_log_records`, `flb_pack_to_json_format_type`, `flb_pack_to_json_date_type`, `flb_pack_time_now`, `flb_msgpack_to_json` (writes at most `json_size` bytes into the caller's buffer, stores nothing) and `flb_pack_print` borrow every argument; `flb_mp_accessor_destroy` releases `mpa` (`resource_released(mpa, nullable)`: NULL guard, then an unconditional `flb_free(mpa)` after freeing its record-accessor list and matches). Omitted fail-closed: `flb_mp_chunk_cobj_record_destroy` (its record release decrements a pool block's reference count or frees the record, decided by `record->storage_block`, member frees are conditional on `owns_group_*`, and row 25 declares that record borrowed from its chunk) and `flb_mp_chunk_cobj_create` (stores `log_encoder`/`log_decoder` in a nullable result; a C04.14.2 `result` holder requires a non-null result and plain `resource_borrowed` would forget the retention). Call sites re-measured at `1a9b0d532` (9/2, 8/4, 8/8, 8/8, 7/4, 7/6, 6/6, 5/3, 5/4 in the row's order; none a macro or static inline). Pinned with 0 flexible (336 pinned, 7 added, none changed); `contracts.py sync`/`check` exit 0. No system unit calls any candidate, so the prediction is that no fluent-bit-system row moves; the route and opt-in current were not run by the card (left to the integrator's batch measurement) and no moved row or Unknown -> Safe is claimed.

## Module placement

Every candidate is defined directly in `src/` (`src/flb_mp.c` or
`src/flb_pack.c`; see the `defined:` lines of
[run/probe-call-sites.txt](run/probe-call-sites.txt)), so under the batch's
source-directory placement rule the module stays at
`providers/quirin-provider-fluent-bit/contracts/fluent_bit/mp_cobj_pack_ext.qv`;
no nested module is needed.

## Declarations

| Function | Source dir | Body (`1a9b0d532`) | Parameters | Result |
|---|---|---|---|---|
| `flb_mp_chunk_cobj_count_log_records` | `src/` | `src/flb_mp.c:2689-2717` | `chunk_cobj` borrowed (NULL returns 0) | none |
| `flb_mp_accessor_destroy` | `src/` | `src/flb_mp.c:2053-2075` | `mpa` `resource_released(mpa, nullable)` | none |
| `flb_pack_to_json_format_type` | `src/` | `src/flb_pack.c:1389-1411` | `str` borrowed | none |
| `flb_pack_to_json_date_type` | `src/` | `src/flb_pack.c:1414-1435` | `str` borrowed | none |
| `flb_pack_time_now` | `src/` | `src/flb_pack.c:1809-1818` | `pck` borrowed | none |
| `flb_msgpack_to_json` | `src/` | `src/flb_pack.c:1309-1316`, `:1283-1297`, `:1140-1276` | `json_str`, `json_size`, `obj`, `escape_unicode` borrowed | none |
| `flb_pack_print` | `src/` | `src/flb_pack.c:907-926`, `:864-905` | `data`, `bytes` borrowed | none |

Custody notes, each cited in the module header:

- `flb_mp_accessor_destroy` returns early on NULL, then frees every
  `flb_mp_accessor_ra` entry and its record accessor, `mpa->matches` when set,
  and `mpa` itself unconditionally: no refcount, no member condition on the
  release of `mpa`. Its constructor `flb_mp_accessor_create` stays undeclared,
  so a caller that creates an accessor remains uncontracted there; the release
  declaration alone cannot make such a row Safe.
- `flb_msgpack_to_json` writes at most `json_size` bytes, NUL-terminated, into
  the caller's buffer (the static `msgpack_to_json_buf` refuses a NULL
  `json_str`/`obj`); the scratch `frames` array of `msgpack2json` is
  allocated and freed inside the call on every path. Nothing is stored.
- `flb_pack_time_now` forwards `pck` to `flb_time_append_to_msgpack`, already
  declared borrowing `pk` (`mp_cobj_json_time.qv`); consistent.
- Rows 12 (`mp_cobj_json_time.qv`: `flb_mp_chunk_cobj_destroy` releases the
  chunk, nullable) and 25 (`mp_chunk_record_pack.qv`:
  `flb_mp_chunk_record_create` returns a record borrowed from `chunk_cobj`,
  `flb_mp_chunk_cobj_record_next` an out record derived from it) are not
  redeclared; nothing here contradicts them.

NOT CLAIMED: that a released accessor came from `flb_mp_accessor_create`;
that `json_size` matches the buffer's capacity (bounds are outside the
resource vocabulary); nullability beyond the guards cited.

## Omissions (fail-closed)

- **`flb_mp_chunk_cobj_record_destroy`** (`src/flb_mp.c:3133-3185`, read
  whole). It unlinks `record` from the list and calls
  `record_storage_release` (`:2496-2504`): when `record->storage_block` is set
  it only decrements the pool block's reference count and frees the block at
  zero (`record_block_release`, `:2488-2494`), otherwise it frees the record.
  Member objects are destroyed under `owns_group_metadata` /
  `owns_group_attributes` conditions (`:3172-3179`), and `chunk_cobj` may be
  NULL (the processor plugins pass NULL). A refcounted release decided by a
  member, and declaring `record` released would also contradict row 25's
  `flb_mp_chunk_record_create`, which returns the record borrowed from
  `chunk_cobj`; declaring it borrowed would hide a real free. Omitted.
- **`flb_mp_chunk_cobj_create`** (`src/flb_mp.c:2547-2573`). The fresh
  `flb_calloc` object is released by the already declared
  `flb_mp_chunk_cobj_destroy`, but the body stores `log_encoder` and
  `log_decoder` unowned in it (`:2566-2567`; the destroy never frees them).
  That is a retention by the result (C04.14.2), which requires
  `resource_return_owned(nonnull)`; the result is nullable (mismatched codecs
  `:2555-2557`, allocation failure `:2559-2563`). Declaring the codecs plain
  `resource_borrowed` would forget the retention, which C04.14 forbids.
  Omitted until the vocabulary admits a nullable `result` holder.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(queue figures from `046accf6` in parentheses), definitions and prototypes
excluded:
`flb_mp_chunk_cobj_count_log_records` 9/2 (10/3),
`flb_mp_chunk_cobj_record_destroy` 8/4 (9/4),
`flb_pack_to_json_format_type` 8/8 (9/9), `flb_pack_to_json_date_type` 8/8
(9/9), `flb_pack_time_now` 7/4 (8/5), `flb_mp_chunk_cobj_create` 7/6 (8/6),
`flb_msgpack_to_json` 6/6 (7/7), `flb_mp_accessor_destroy` 5/3 (6/3),
`flb_pack_print` 5/4 (6/5). No candidate is a macro or a static inline, and
none was declared under `providers/*/contracts` before this card.
[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): none of the eight
fluent-bit-system units calls any candidate.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`6c2ba5294`) before the semantic commit.

Not measured by this card, per the batch brief: the fluent-bit-system route
stalls on this host over the prepared `1a9b0d532` inputs (r126) and the
integrator measures the batch once; opt-in current is likewise the
integrator's. Pinned routes (`quirin-audit measure --declared`) cannot run on
this host. No moved row and no Unknown -> Safe move is claimed. Where a move
could appear: only in units calling the seven declared functions
(`src/flb_processor.c`, `src/flb_mp.c`, `src/flb_chunk_trace.c`,
`src/aws/flb_aws_aggregation.c`, `src/multiline/`,
`src/stream_processor/flb_sp.c` and the calling plugins).

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  quirin-provider-fluent-bit`: exit 0, 336 pinned, 0 flexible (329 before),
  the seven new entries added, no existing entry changed (the lock diff has
  no removed line).
- `python3 providers/contracts.py sync` then `check`: exit 0 (the first sync,
  before the pin, exits 1 asking for the pin, as designed). Every declaration
  loads into the `functions` table (`contract-inventory.lock`: module
  `fluent_bit/mp_cobj_pack_ext.qv`, 7 declarations, 25 clauses). The
  module's `src/lib.rs` index entry is added by hand in sorted position (sync
  does not write it; `index_is_exactly_the_contract_tree` checks it).
- No host path in the `providers/` diff.

## Files likely to conflict

`providers/quirin-provider-fluent-bit/{contracts.lock,contract-inventory.lock,src/lib.rs}`,
`providers/contract-load-path.json`, `cycle19-resource-contracts.json` (one
sorted insertion each, or generated: resolve by re-running pin and sync),
`docs/reports/INDEX.md` and `docs/reports/README.md` (regenerate with
`scripts/build_docs_index.py`), and the queue row #35
line of `missing-contracts-queue.md`. No hook point in any analyser crate.

## Follow-ups

- `flb_mp_chunk_cobj_create`: declarable once a nullable `result` holder is
  admitted by C04.14.2 (or as `resource_retained_by(..., result)` with a
  non-null proof); not registered as a matrix follow-up by this card.
- `flb_mp_chunk_cobj_record_destroy`: needs a vocabulary for pool-block
  reference release of a record borrowed from its chunk.
- `flb_mp_accessor_create` (undeclared constructor of the released accessor;
  `flb_ra_create` per pattern, failure paths destroy `mpa`) is a candidate for
  a later row.

## Gate

Every command through `private/toolchain/env.sh`, heavy steps under
`scripts/gate_slot.py`; logs under the worktree's `private/mc35/` and
`private/gate/`.

Scoped gate: `scripts/gate_scope.py --base 27f1d9c55 --out <worktree>/private/gate`
at `902439190` (module commit, before the manifest selection), exit 1
(`private/gate/gate.json`):

| Step | Exit | Counts |
|---|---|---|
| submodules, fmt, clippy (7 packages + gateway/contract/verification targets) | 0 | |
| rust suite (7 packages, 43 targets) | 101 | 3,529 passed, 7 failed, 10 ignored |
| `reevaluation_probe`, `reevaluation_followup` | 0, 0 | |
| python suite | 1 | 861 tests, 1 failure |
| provider package build, verify-all, verify `qcore.libevent` | 0, 0, 0 | |
| provider workspace tests | 0 | 190 passed, 1 ignored |
| provider fmt, provider clippy | 0, 0 | |

The seven Rust failures were one cause: the module was not yet selected in
`cycle19-resource-contracts.json`, so the manifest's resource-view module
count (117) and v1 declaration count (980) trailed the locks' (118, 987)
(`contract_loader` ×3, `provider_selection` ×2, `neighbours`,
`prod_contracts`: `the_modules_under_test_are_the_production_ones`). The
Python failure was `test_real_repository_passes_hygiene_and_index_checks`
(stale `docs/reports/INDEX.md`, the report not yet indexed). Fixed by
`2d9a1d453` (manifest selection, as every prior row did) and the regenerated
index; then rerun at `2d9a1d453` (logs `private/mc35/rerun-*.log`):

| Step | Exit | Counts |
|---|---|---|
| `cargo test -p qcore-compiler --test contract_loader --test qcore_contract_corpus --test contract_view_census` | 0 | 11 + 2 + 6 passed |
| `cargo test -p qcore-c-gateway --test neighbours --test prod_contracts` | 0 | 20 + 14 passed |
| `cargo test -p qcore-audit --test provider_selection --test source_contract_config` | 0 | 17 + 12 passed |
| `cargo test --manifest-path providers/Cargo.toml -p quirin-provider-fluent-bit --locked --offline` | 0 | 4 passed (at `902439190`; the earlier run before the module was committed failed `index_is_exactly_the_contract_tree`, which reads tracked files only) |
| `providers/contracts.py sync`, `check` | 0, 0 | |
| `scripts/build_docs_index.py`, `scripts/check_report_hygiene.py` | 0, 0 | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0, 0 | no file changed |
| python suite (rerun after the docs commit) | 0 | 861 tests OK |

The scoped gate was not rerun whole (about six hours on the shared host);
the rerun covers every failing target plus the provider checks. No Rust
source other than the generated `src/lib.rs` index changed, so Windows-target
Clippy is not needed; no test fixture changed, so no LLP64 scan.
Not run, per the batch brief: the full gate, the fluent-bit-system route,
opt-in current, and `quirin-audit measure --declared` (cannot run on this
host).

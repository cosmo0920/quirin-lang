# MISSING-CONTRACTS-CHUNKIO-PROJECTIONS

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r129). The ChunkIO bullet of "Existing detailed `.qv` models not yet projected
to `resource_view`" in
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `10716d0c9`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule change,
no Lean change, no existing model module moved or edited.

## Increment

**MISSING-CONTRACTS-CHUNKIO-PROJECTIONS** (USER DECISION 2026-12-04; batch r129, the ChunkIO bullet of "Existing detailed `.qv` models not yet projected to `resource_view`"; [report](README.md)). New provider module `qcore-provider-chunkio:chunkio/resource_lifecycle.qv` projects five functions that already have detailed models, each a `resource_contract_v1` declaration carrying `quant #view_of` its model (no model moved or edited), body read at `1a9b0d532`: `cio_memfs_close` (`chunkio/memory_backend.qv`; frees only the chunk-owned backend and its fields, never `ch`) and `cio_chunk_counter_total_add`/`_sub`/`_up_add`/`_up_sub` (`chunkio/counters.qv`; one `size_t` field of `ctx` written) borrow every argument and return no custody; none reaches `cio_options.log_cb`. Omitted fail-closed: `cio_chunk_delete` (its model declares one `chunk` parameter; the C function is `(ctx, st, name)` and logs), `cio_stream_delete` (frees every chunk linked to the stream, owned `cio_chunk_open` results a borrow cannot state; logs) and `cio_chunk_is_locked` (its model types the chunk `const`, the C parameter is not; the relation check refused the C-typed view). `quirin-audit views --sync` adds five `lifecycle_profiles` relations (58 -> 63); pinned with 0 flexible (43 -> 48, insertions only); all five in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity. Against the r128 lifecycle census the projections reach only the corpus route's vendored `cio_chunk.c` (C1 `cio_chunk_open`, C7 `cio_chunk_close`); the system and slice selections call none of them. The prediction (no fluent-bit-system row moves) rests on the probe; the integrator measures the batch.

## Declarations

New module `qcore-provider-chunkio:chunkio/resource_lifecycle.qv` (every
candidate is defined under `lib/chunkio/src/`, so it sits beside
`chunkio/resource_content.qv`, the precedent). Each declaration carries
`quant #view_of` its existing model; `quirin-audit views --sync` added the
five `lifecycle_profiles` relations to `providers/contract-views.lock` (54 ->
59 multi-module functions, 58 -> 63 checked relations), and the relation check
(signature agreement, parameter by parameter and result) passes.

| Function | Body (`1a9b0d532`) | Model (`#view_of`) | Parameters | Result |
|---|---|---|---|---|
| `cio_memfs_close` | `lib/chunkio/src/cio_memfs.c:71-83` | `chunkio/memory_backend.qv` | `ch` borrowed | none |
| `cio_chunk_counter_total_add` | `lib/chunkio/src/cio_chunk.c:724-728` | `chunkio/counters.qv` | `ctx` borrowed | none (`usize`) |
| `cio_chunk_counter_total_sub` | `cio_chunk.c:731-735` | `chunkio/counters.qv` | `ctx` borrowed | none (`usize`) |
| `cio_chunk_counter_total_up_add` | `cio_chunk.c:738-742` | `chunkio/counters.qv` | `ctx` borrowed | none (`usize`) |
| `cio_chunk_counter_total_up_sub` | `cio_chunk.c:745-749` | `chunkio/counters.qv` | `ctx` borrowed | none (`usize`) |

Entailment, read against each model and body:

- `cio_memfs_close` returns at once when `ch->backend` is NULL, otherwise
  frees the backend's `name`, `buf_data`, `meta_data` and the backend itself.
  It never frees or stores `ch`. The model says the same (`root_preserved`;
  the borrowed chunk remains live; released fields only under a nonnull
  backend). The freed backend is chunk-owned: `cio_chunk_open` stores the
  `cio_memfs_open` result into `ch->backend` (`cio_chunk.c:86`, `:96`) and
  no caller holds it, so these are interior member frees of a borrowed
  argument (the `flb_crypto_cleanup` practice of row 40). Its only caller is
  `cio_chunk_close` (`cio_chunk.c:126`), which frees `ch` right after.
- The four counters write one `size_t` field of `ctx` and return its new
  value; the model's `only_selected_field_written` and `delta` say this.
- None of the five bodies calls `cio_log_*`, so none can reach
  `cio_options.log_cb` and no `resource_callback_member_invoked` clause is
  owed (the r128 census finding).

The module header lists what is NOT CLAIMED: nullability (`ch` and `ctx` are
dereferenced unconditionally); that `ch->backend` is reset (it dangles after
`cio_memfs_close`); unsigned wrap of the counters (the model carries the
bounds as entry premises; the C does not check); the counter values; thread
safety (unsynchronised read-modify-writes); the Windows bodies.

## Omissions

| Function | Model | Reason |
|---|---|---|
| `cio_chunk_delete` | `chunkio/chunk_destructor.qv` | The model declares one parameter (`chunk: borrow<'call, mut, Chunk>`) and describes deleting a live chunk's backing content. The C function at every revision read (`1a9b0d532` `cio_chunk.c:141-179`; the vendored `66910c10` bytes `:140`) is `int cio_chunk_delete(struct cio_ctx *ctx, struct cio_stream *st, const char *name)`: a by-name file delete through `cio_file_delete`, and it calls `cio_log_error` (so may reach `cio_options.log_cb`) on its argument checks (`:146-158`). No projection can be entailed by a model of a different signature, and the relation check refuses an arity disagreement. |
| `cio_stream_delete` | `chunkio/stream_destructor.qv` | Borrows `st`, but closes every chunk linked to it on every path (`cio_stream.c:207-210`, `cio_chunk_close(ch, CIO_TRUE)`, which frees each chunk). Those chunks are the owned results of `cio_chunk_open` (declared `resource_return_owned(nullable)` in `chunkio/resource_open_close.qv`) that callers hold; `resource_borrowed(st)` cannot state their release (container custody), and the model is silent on it too (it says only that the stream object remains live). It also reaches `cio_options.log_cb` (`cio_log_error`/`cio_log_debug`, `:217-228`). Its one call site is `src/flb_fstore.c:407`. |
| `cio_chunk_is_locked` | `chunkio/lock_state.qv` | A pure read of `ch->lock` (`cio_chunk.c:512-515`), but the model types the parameter `borrow<'call, const, Chunk>` while the C parameter is `struct cio_chunk *`. The relation check refused the view written to the C type (`ptr<mut,_>` against the model's `ptr<const,_>`), and a `ptr<const, u8>` view would misstate the C prototype. The model is not edited by this card (brief), so the projection is omitted until the model's parameter is corrected. |

## Chunk-lifecycle steps put in force, by live route

Against the r128 census
([census.md](../fb-plugin-chunk-lifecycle-audit/census.md#chunk-lifecycle)):

| Census step | Declaration | Calling function (ChunkIO) | corpus `66910c10` | system `046accf6` | slice `6d12f29c` |
|---|---|---|---|---|---|
| C1 create | `cio_chunk_counter_total_add` | `cio_chunk_open` (`cio_chunk.c:99`) | in force, LIVE_66910 | not reached | not reached |
| C7 release / destroy | `cio_memfs_close`, `cio_chunk_counter_total_sub` | `cio_chunk_close` (`cio_chunk.c:126`, `:138`) | in force, LIVE_66910 | not reached | not reached |
| C8 ChunkIO up/down | `cio_chunk_counter_total_up_add` / `_up_sub` | static `mmap_file` / `munmap_file` (`cio_file.c:775`, `:594`), under `cio_file_up/down` | not reached (`cio_file.c` is not a corpus unit) | not reached | not reached |

"Not reached" means the route analyses no unit that calls the function: the
system selection's eight units and the slice's thirteen units call none of
the five (probe), and the pinned corpus's ChunkIO bytes are `cio_chunk.c`,
`cio_error.c` and `cio_memfs.c` only. On the corpus route the two
`cio_chunk.c` functions above lose these callees as undeclared blockers; this
is per-unit custody (routes (a) to (c)), not the nine composition legs of
route (d), which run only from tests and which the census leaves outstanding.
The omitted `cio_chunk_is_locked` is the only candidate a system unit calls
(`input_chunk_get`, `flb_input_chunk.c:2801`), so the system route gains
nothing from this card.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(calls/files over `src/`, `plugins/` and `lib/chunkio/src/`, definitions and
prototypes excluded): `cio_chunk_delete` 1/1 (`cio_scan.c`),
`cio_stream_delete` 1/1 (`flb_fstore.c`), `cio_memfs_close` 1/1,
`cio_chunk_is_locked` 2/2 (`flb_input_chunk.c`, `cio_chunk.c`), each counter
1/1. The queue gave no per-function figures for this bullet. Every candidate
is a real function (definition in `lib/chunkio/src/`, prototype in
`lib/chunkio/include/chunkio/`), not a macro or static inline. Each was
declared under `providers/*/contracts` only in its detailed model, never in
`resource_contract_v1`.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`98732e8c4`) before the semantic commit. It named six
declarations; `cio_chunk_is_locked` was then omitted (the relation check
refused it), which only strengthens `none`: the system route's one call site
is that function.

**Not measured by this card.** Per the batch brief the fluent-bit-system
route, opt-in current and full-route audits are not run here; the integrator
measures the batch once. Pinned routes (`quirin-audit measure --declared`)
cannot run on this host. No moved row and no Unknown -> Safe move is claimed.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  qcore-provider-chunkio`: exit 0, 48 pinned, 0 flexible (43 before), the
  five new entries added, lock diff insertions only (no existing entry
  changed). A first pin, before `cio_chunk_is_locked` was dropped, had
  written six; that lock was restored from the base and re-pinned. The very
  first attempt refused with QI014 until `contracts.py sync` had regenerated
  `providers/contract-load-path.json`.
- `quirin-audit views --sync`: exit 0, 59 multi-module functions, 63 checked
  relations (the five new pairs `lifecycle_profiles`, source `declared`);
  `views --check`: exit 0. The first `views --sync` refused
  `cio_chunk_is_locked` (parameter 0: model `ptr<const,_>`, view
  `ptr<mut,_>`), which is the omission above.
- `python3 providers/contracts.py sync`, then `check`: exit 0 each (`private/mccio/sync1.log`, `check1.log`).
  `contract-inventory.lock`: module `chunkio/resource_lifecycle.qv`, 5
  declarations, 20 clauses. The first sync (before the pin) exited 1 asking
  for the pin, as designed.
- Live routes' revisions (USER DECISION 2026-12-05). `quirin-audit pin
  --source-root <tree> --check --crate qcore-provider-chunkio` (read only)
  at each revision ([scripts/live_check.sh](scripts/live_check.sh); logs
  `private/mccio/check-{66910c10,046accf6,6d12f29c}.log`):

  | Revision | Route | This card's 5 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 5 in force through the `1a9b0d532` identity | 11 recorded, 37 via another revision, 0 not in force, 0 stale |
  | `046accf6` | system | 5 in force through the `1a9b0d532` identity | 21 recorded, 27 via another, 0 not in force, 0 stale |
  | `6d12f29c` | slice | 5 in force through the `1a9b0d532` identity | 3 recorded, 45 via another, 0 not in force, 0 stale |

  Each check exits 1 as designed (an entry not recorded at that revision);
  nothing is out of force, so no `--function` pin was needed and the lock is
  unchanged by this step.
- The module is listed by hand in `providers/qcore-provider-chunkio/contracts.json`
  (sorted) and at the end of the ChunkIO block of
  `cycle19-resource-contracts.json` (that block is not sorted), in the module
  commit `f189bedd3`. No host path under `providers/`.

## Files likely to conflict

`providers/contract-views.lock` (the r129 #46 projection card also adds
`#view_of` relations: resolve by rerunning `quirin-audit views --sync` on the
merged tree), `providers/contract-load-path.json` (regenerate with
`contracts.py sync`), `cycle19-resource-contracts.json` (one hand line at the
end of the ChunkIO block; keep every card's line),
`providers/qcore-provider-chunkio/{contracts.json,contracts.lock,contract-inventory.lock}`
(no other r129 card touches ChunkIO), `docs/reports/INDEX.md` (regenerate) and
the ChunkIO bullet of `missing-contracts-queue.md`.

## Follow-ups

- `chunkio/chunk_destructor.qv` models `cio_chunk_delete` with one `chunk`
  parameter; the C function takes `(ctx, st, name)`. The model needs
  correcting (a user decision on the model module) before any projection.
- `chunkio/lock_state.qv` types `cio_chunk_is_locked`'s parameter `const`;
  the C parameter is not. Correcting it to `mut` (as CONTRACT-VIEW-PROJECTION-CHECK
  corrected `cio_chunk_close`'s `bool`) would let the borrow-only projection
  land; it would also remove the one system-route blocker this bullet could
  touch (`input_chunk_get` keeps others).
- `chunkio/stream_destructor.qv` does not say that `cio_stream_delete` closes
  every linked chunk; the vocabulary has no clause for a release of
  container-owned elements, so it stays unprojected.
- The landed `cio_stream_destroy` projection (`chunkio/resource_destructor.qv`,
  `resource_released(stream, nullable)`) likewise does not state the chunks it
  closes (`cio_stream.c:180-192`). Recorded for the user, not withdrawn (no
  withdrawals in this batch).

## Gate

Every command through `private/toolchain/env.sh`, builds under
`scripts/gate_slot.py`; logs under the worktree's `private/mccio/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 10716d0c9 --out private/gate` (scoped; started on the module commit `f189bedd3`; the records commit `1e57918be`, docs only, landed while it ran) | 0 | 17 steps passed; rust-suite 280 units, 3,544 passed, 0 failed, 10 ignored (1,445 s; includes `contract_views`, `neighbours`, `prod_contracts`); Python 861 tests OK (176 s); fmt and Clippy (root) 0; probes 0; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (14,055 s); provider fmt 0, provider Clippy 0 (6,571 s) |
| `cargo test --manifest-path providers/Cargo.toml -p qcore-provider-chunkio --locked --offline` | 0 | 1 passed |
| `quirin-audit pin --crate qcore-provider-chunkio` at `1a9b0d532` | 0 | 48 pinned, 0 flexible (+5, insertions only) |
| `quirin-audit views --sync` / `--check` | 0 / 0 | 59 multi-module functions, 63 checked relations |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | as designed (entries not recorded at that revision); this card's 5 in force at each, 0 not in force, 0 stale |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md`, `README.md` regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

No Rust code changed, so no Windows-target Clippy; no test fixture changed,
so no LLP64 scan. The fluent-bit-system route, opt-in current and pinned
routes were not run (batch brief). No Lean change.

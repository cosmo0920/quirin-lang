# R130-CIO-MODELS

USER DECISION 2026-12-06 (batch r130, decision 2): correct the two ChunkIO
models card MISSING-CONTRACTS-CHUNKIO-PROJECTIONS (r129) found wrong and add
the projections they unlock, **conditional on behaviour parity**. Base
`9e1ef771a`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`. No analyser code, no rule, no
Lean change.

Outcome: `cio_chunk_delete` lands (parity holds). The `cio_chunk_is_locked`
correction is **withheld**: it moved two referring test verdicts, so by the
brief it is not landed; the diff and options are below.

## Increment

**R130-CIO-MODELS** (USER DECISION 2026-12-06, decision 2, conditional on behaviour parity; batch r130; [report](README.md)). `qcore-provider-chunkio:chunkio/chunk_destructor.qv` now models `cio_chunk_delete` with its C signature `(ctx, st, name)` (it declared one `chunk` parameter): the chunk liveness premise becomes the stream's, `backing_content_is_deleted` narrows to `named_backing_file_is_unlinked_on_success`, `chunk_object_remains_live` becomes `context_and_stream_remain_live`, and `delete_only_is_not_object_destruction`, `live_chunks == old(live_chunks)` and `effects { io }` are kept. `chunkio/resource_lifecycle.qv` adds its `resource_view` projection (`quant #view_of chunkio/chunk_destructor.qv`; body read at `1a9b0d532`): `ctx`, `st` and `name` borrowed, `resource_callback_member_invoked(ctx, cio_options.log_cb, ctx, _, _, _, _)` for the `cio_log_error` calls on its argument checks and in `cio_file_delete`, no custody result. Pinned with 0 flexible (48 -> 49, one insertion), in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity; `views --sync` 79 -> 80 relations. Behaviour parity: the standard `current` route on the four 046accf6 units that call or define either function (same binary, same database) publishes identical unit and function verdicts and diagnostics before and after, and every test that loads the two models passes. The `cio_chunk_is_locked` correction (`chunkio/lock_state.qv`, `borrow<'call, const, Chunk>` -> `mut`) is withheld: `const` is the chunk-source checker's checked no-write claim, and dropping it moved two referring test verdicts (a writing body Unknown -> Safe); the model and the omission of its projection are unchanged, options recorded for the user.

## What changed

**`chunkio/chunk_destructor.qv`, `cio_chunk_delete`** (the model). The C
function (`lib/chunkio/src/cio_chunk.c:141-179`, prototype
`include/chunkio/cio_chunk.h:63`, same signature at all four revisions,
[run/probe-call-sites.txt](run/probe-call-sites.txt)):

- refuses a NULL `st`, a NULL or empty `name`, and (without
  `CIO_HAVE_BACKEND_FILESYSTEM`) a filesystem stream, each with
  `cio_log_error(ctx, ...)` and `CIO_ERROR`;
- for a filesystem stream returns `cio_file_delete(ctx, st, name)`
  (`cio_file.c:1073-1095`): `cio_file_native_filename_check`, a path
  composed into a local `malloc` (`cio_file_unix.c:355-388`), `unlink`
  (`cio_file_native_delete_by_path`, `:454-467`), `free(path)`;
- returns `CIO_ERROR` for a memory stream.

No chunk object is opened, closed, freed or stored; nothing of `ctx`, `st`
or `name` is freed or retained.

| Earlier claim | Now | Why |
|---|---|---|
| `chunk: borrow<'call, mut, Chunk>` | `ctx: borrow<'call, mut, ChunkContext>`, `stream: borrow<'call, mut, ChunkStream>`, `name: ptr<const, u8>` | The C signature |
| `#r024`: the chunk is live | `#stream_live`: the stream is live | There is no chunk argument |
| `backing_content_is_deleted` | `named_backing_file_is_unlinked_on_success` | The error paths and a memory stream delete nothing |
| `chunk_object_remains_live` | `context_and_stream_remain_live` | No chunk argument; neither argument object is released |
| `delete_only_is_not_object_destruction` | kept | Holds (pinned by `qcore_contract_corpus`) |
| `live_chunks == old(live_chunks)` | kept | No chunk is opened or closed |
| `effects { io }` | kept | `unlink`, logging |

Clause count unchanged (5). The model's language has no callback vocabulary;
the projection carries it. Lean: no Lean definition mentions `cio_chunk_delete`
(`ContractViewProjection.lean` covers `cio_chunk_close` only;
`ChunkLifecycleCoverage`'s `deleteOnly` is an evidence role, not this model),
so no Lean change is owed.

**`chunkio/resource_lifecycle.qv`, the projection.**

```
extern fn cio_chunk_delete(ctx: ptr<mut, u8>, st: ptr<mut, u8>, name: ptr<const, u8>) -> i32
  resource_borrowed(ctx), resource_borrowed(st), resource_borrowed(name),
  resource_callback_member_invoked(ctx, cio_options.log_cb, ctx, _, _, _, _),
  resource_return_none()
```

The callback clause follows `chunkio/logging.qv`'s `cio_log_print` (the
`cio_log_error` macro expands to it, `cio_log.h:31`): `cio_log_print` calls
`ctx`'s `options.log_cb` at most once with `(ctx, level, file, line, buf)`;
here `level`, `file` and `line` are constants and `buf` is
`cio_log_print`'s local, so only `ctx` is a formal. One clause covers the
zero or more calls. `cio_file_native_report_*` expand to `cio_errno()`
(`cio_errno_print`, stderr), not the callback. The loader places the
declaration in the `retaining` table, like `cio_log_print`. The module header
lists what is NOT CLAIMED (nullability: `st`/`name` are checked, `ctx` is
dereferenced on the log path; that any file is deleted; what the callback
does).

## Withheld: `cio_chunk_is_locked` (parity failure)

The correction ([run/both/lock_state-withheld.diff](run/both/lock_state-withheld.diff))
types the chunk `borrow<'call, mut, Chunk>` like the C `struct cio_chunk *`,
following CONTRACT-VIEW-PROJECTION-CHECK's `bool` -> `i32` fix for
`cio_chunk_close`. With it and its projection, the parity selection's
verdicts did not move (the only difference: `input_chunk_get`'s blocker at
`flb_input_chunk.c:2862` changed from an unmodelled branch-condition call to
an unresolved alias of `ic`, still Unknown;
[run/both/summary-diff.txt](run/both/summary-diff.txt)). But two tests that
load `lock_state.qv` changed verdict:

| Test | Base | With the correction |
|---|---|---|
| `quirin-source-analysis` `chunk_contract::tests::const_contract_rejects_even_an_idempotent_c_write` | the writing body `ch->lock = ch->lock; return ch->lock;` is refused ("C source writes through a const QCore borrow") | accepted: a certificate with 4 checked states ([excerpt](run/both/source-analysis-failure.txt)) |
| `qcore-provider-conformance` `source_effect::real_package_proposes_source_effects_without_admitting_false_contracts` (`source_effect.rs:112`) | the real `qcore.chunkio` package answers a writing body under `lock_state.qv` with `Unknown` (QP009) | `Safe` ([excerpt](run/both/conformance-failure.txt)) |

The cause: `lock_state.qv` is not only a model. It is the chunk-source
profile's bound contract (`contract/profiles/fluent-bit/source-contracts.json`),
and the checker (`crates/qcore-contract/src/chunk_contract.rs:324-332`) reads
`const` as a checked claim that the C body writes no field. `mut` drops that
claim, so a body that writes (and restores) the lock now certifies. That is
an Unknown -> Safe move, a stop under the brief. The real
`cio_chunk_is_locked` body only reads, so the pinned route (66910c10, which
this host cannot run) would most likely certify it either way; the moved
verdicts are on mutated bodies, which is exactly what the tests pin.

Options for the user:

1. **Keep the model `const` and project with `ptr<const, u8>`.** The
   source-shape check already accepts a C non-const pointer borrowed `const`
   by a callee that does not write (`contract_views.rs:2492-2497`); the
   lifecycle-profile check compares only the two QCore signatures, which
   would then agree. Cost: the projection's parameter spelling differs from
   the C prototype (r129 declined this as misstating it); needs a check that
   the resource gateway accepts a `const` view of a non-const C formal.
2. **Teach the lifecycle-profile relation that a `borrow const` model
   refines a `ptr<mut>` view** (the rule `c_agrees` already states), so the
   model keeps its no-write claim and the view keeps the C spelling. A Rust
   change in `crates/qcore-contract/src/contract_views.rs` with a Lean
   counterpart in `ContractViewProjection.lean`; its own card.
3. **Correct to `mut` and restate the no-write claim another way** (for
   example frame postconditions for every field, which the bounded profile
   cannot express today), updating the two tests deliberately. A semantic
   weakening of the source certificate; needs a user decision.
4. **Leave it** (status quo): no projection; `input_chunk_get` keeps this
   blocker among its many others.

## Behaviour parity (delivered change)

Routes that load or call the changed function:

| Route | Run | Result |
|---|---|---|
| Standard `current` route, 046accf6, the four units that call or define `cio_chunk_delete`/`cio_chunk_is_locked` (`src/flb_input_chunk.c` x2 configurations, `lib/chunkio/src/cio_chunk.c`, `lib/chunkio/src/cio_scan.c`; [selection](run/selection.json)); database restricted to their 4 entries as r128 did; one binary (`quirin-audit` built at `9e1ef771a`, SHA-256 `80cad74e…`) for both | [scripts/parity_run.sh](scripts/parity_run.sh), [scripts/summarize.py](scripts/summarize.py) | Base and change: 4 units Unknown; 161 functions, 67 Safe / 94 Unknown, 4 not projected. Unit and function verdicts, unit reasons and every function diagnostic identical ([base](run/base-summary.json), [change](run/change-summary.json), [empty diff](run/summary-diff.txt)). The log differs only in the pin count (1062 -> 1063), declarations consulted (118 -> 119: `cio_chunk_delete` now a dependency of `cio_chunk_delete`'s own row and of `cio_scan_stream_files`, both still Unknown) and timings ([run-log-diff.txt](run/run-log-diff.txt)) |
| Tests that load `chunk_destructor.qv` / `lock_state.qv` / `resource_lifecycle.qv`: `qcore-compiler` `qcore_contract_corpus` (11) and `contract_loader` (6); `qcore-contract` `contract_views` (17); `quirin-source-analysis` lib `chunk_` (25); `qcore-verification` `source_effect`, `source_effect_obligations`, `composition_bounds`, `source_effect_helper_target`, `source_effect_mutations` (29); `qcore-provider-conformance` `source_effect` (1); `qcore-provider-chunkio` (1) | `private/cio/tests.sh` | All pass on the change (logs `private/cio/tests-delete/`); all passed on the base (the r129 landing gate on `9e1ef771a`) |
| Pinned corpus route (66910c10, with `source-contracts.json`) | not run | `measure --declared` cannot run on this host (brief). Its vendored `cio_chunk.c` defines `cio_chunk_delete`; no corpus unit calls it |
| Whole fluent-bit-system route | not run | Stalls on this host (brief) |

The 046accf6 units call `cio_chunk_delete` once (`cio_scan.c:115`, inside
`cio_scan_stream_files`, already Unknown for `readdir`, indirect accesses and
aliases). The eight fluent-bit-system units do not call it.

## Call sites

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt):
`cio_chunk_delete` 1/1 at each of `1a9b0d532`, `66910c10`, `046accf6`,
`6d12f29c` (`lib/chunkio/src/cio_scan.c`); `cio_chunk_is_locked` 2/2
(`src/flb_input_chunk.c`, `lib/chunkio/src/cio_chunk.c`). Both are real
functions (definitions in `cio_chunk.c`, prototypes in `cio_chunk.h`), neither
was declared in resource v1 before.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`f9b23d2c5`) before the semantic commit (`058d4a830`). It covered
both projections; withholding `cio_chunk_is_locked` only strengthens `none`
(the system route's one call site was that function). Not measured by this
card: the fluent-bit-system route and pinned routes (brief); the integrator
measures the batch.

## Pin and provider checks

- `quirin-audit pin --source-root <1a9b0d532 checkout> --crate qcore-provider-chunkio`:
  exit 0, 49 pinned, 0 flexible (48 before); one insertion
  (`cio_chunk_delete`), no existing entry changed (`private/cio/pin-a.log`).
  The first pin, with `cio_chunk_is_locked` (50 pinned), was discarded by
  restoring the base lock before re-pinning.
- `quirin-audit views --sync` / `--check`: exit 0 / 0; 76 multi-module
  functions, 80 relations (`lifecycle_profiles` 40 -> 41).
- `providers/contracts.py sync` (before the pin: exit 1 asking for it, as
  designed; after: exit 0) and `check`: exit 0 (`private/cio/sync-a2.log`,
  `check-a.log`). `contract-inventory.lock`: `resource_lifecycle.qv` 6
  declarations, 27 clauses (5/20 before); `chunk_destructor.qv` digest only.
- Live revisions ([scripts/live_check.sh](scripts/live_check.sh), read only;
  logs `private/cio/live/`): each exits 1 as designed; `cio_chunk_delete` in
  force through the `1a9b0d532` identity at every one.

  | Revision | Crate-wide line |
  |---|---|
  | `66910c10` | 11 recorded, 38 via another revision, 0 not in force, 0 stale |
  | `046accf6` | 21 recorded, 28 via another revision, 0 not in force, 0 stale |
  | `6d12f29c` | 3 recorded, 46 via another revision, 0 not in force, 0 stale |

- No new module, so no hand-maintained list changes. No host path under
  `providers/`.

## Files likely to conflict

`providers/contract-views.lock` (R130-CFL-ARENA and R130-RDKAFKA may add
relations: rerun `quirin-audit views --sync` on the merged tree),
`providers/contract-load-path.json` (not changed here; regenerate with
`contracts.py sync` if another card does), `docs/reports/INDEX.md`
(regenerate), the ChunkIO bullet of `missing-contracts-queue.md`.

## Follow-ups

- `cio_chunk_is_locked`: choose among the options above (user decision).
- `chunkio/stream_destructor.qv` / `cio_stream_delete` and the landed
  `cio_stream_destroy` projection (r129 follow-ups) are unchanged.

## Gate

Logs under the worktree's `private/cio/` and `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 9e1ef771a --out private/gate` (scoped; ran on the tree of `6b8afcf7a`, the change `058d4a830` plus the docs-only records commit; one earlier attempt refused at once because `private/gate` existed, nothing ran) | 0 | 17 steps passed; rust-suite 280 units, 3,544 passed, 0 failed, 10 ignored (797 s; includes `contract_views`, `source_effect*`, `composition_bounds`); Python 861 tests OK (131 s); fmt and Clippy (root, scoped crates) 0; probes 0; provider packages built and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (6,252 s); provider fmt 0, provider Clippy 0 |
| Referring tests (above), delete-only change | 0 each | 90 passed, 0 failed |
| Referring tests with the withheld `lock_state.qv` correction | 101 (source-analysis), 101 (conformance), 0 others | 2 failed (the parity failure) |
| `quirin-audit pin` at `1a9b0d532` | 0 | 49 pinned, 0 flexible |
| `quirin-audit views --sync` / `--check` | 0 / 0 | 80 relations |
| `providers/contracts.py sync` / `check` | 0 / 0 | |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | as designed; 0 not in force, 0 stale |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) | |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md`, `README.md` regenerated | |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed | |

No Rust code or test fixture changed, so no Windows-target Clippy or LLP64
scan. No Lean change.

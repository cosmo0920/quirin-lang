# R135-1: `cio_stats_get`, `cio_stream_get`, and `getpid` contracts

Batch r135 (Fluent Bit input/output control core), card **R135-1**. Branch
`card/r135-1-chunkio-stats-getpid`, base `6ac9abc02`. Contract-only card: no
analyser code, gateway rule, or Lean change. Pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e`.

## Increment

**R135-1-CHUNKIO-STATS-STREAM-GETPID** (batch r135, card R135-1; [report](../../reports/r135-1-chunkio-stats-stream-getpid/README.md)). Declares `cio_stats_get` (`lib/chunkio/include/chunkio/cio_stats.h:37`, `lib/chunkio/src/cio_stats.c:28-63`) and `cio_stream_get` (`lib/chunkio/include/chunkio/cio_stream.h:37`, `lib/chunkio/src/cio_stream.c:98-111`) in existing `qcore-provider-chunkio` module `chunkio/resource_content.qv` (20 → 22 declarations, 83 → 91 clauses) and `getpid` (`/usr/include/unistd.h:650`) in existing `quirin-provider-libc` module `libc/unistd.qv` (30 → 31 declarations, 147 → 150 clauses). Audited at `1a9b0d532`: `cio_stats_get` zeroes `*stats`, traverses `ctx->streams` / `stream->chunks`, and calls `cio_chunk_is_up` → `cio_file_is_up` → pure field macros `cio_file_native_is_open`/`cio_file_native_is_mapped` with no allocations, frees, pointer stores, or `cio_log_*` calls (`resource_borrowed(ctx)`, `resource_borrowed(stats)`, `resource_return_none()`); `cio_stream_get` traverses `ctx->streams`, compares `strcmp(st->name, name)`, and returns a stream node owned by `ctx->streams` or `NULL` with no allocations, frees, pointer stores, or `cio_log_*` calls (`resource_borrowed(ctx)`, `resource_borrowed(name)`, `resource_return_borrowed_from(ctx, nullable)`); `getpid` is a POSIX pure scalar query (`() -> i32`, `resource_return_none()`, `resource_revision(flexible)` per rule 10j). Pinned at `1a9b0d532` (`qcore-provider-chunkio`: 50 → 52 pinned, 0 flexible; `quirin-provider-libc`: 0 pinned, 194 → 195 flexible; 0 existing entries changed); `cio_stats_get` and `cio_stream_get` are verified in force at live revisions `66910c10`, `046accf6`, and `6d12f29c` through the `1a9b0d532` identity (byte-identical sources and headers). No hand-maintained list changed. Scoped 3-file audit at `1a9b0d532` (`src/flb_storage.c`, `plugins/in_tail/tail_file.c`, `src/flb_input_chunk.c`: `Safe=32 → 36`, `Unknown=94 → 90`, `0` regressions) moves **4 functions** `Unknown → Safe`: `flb_storage_chunk_count`, `flb_storage_metrics_update`, `flb_tail_file_name`, and `generate_chunk_name` (the latter moved directly on R135-1 alone once `getpid()` was contracted), and removes `cio_stream_get` / `cio_stats_get` diagnostics from `get_or_create_rejected_stream`, `flb_storage_input_create`, and `metrics_append_general`.

## Probe and prediction

- Probe notes: [probe.md](probe.md) (commit `03f48a9ab`).
- Prediction: [PREDICTION.md](PREDICTION.md) (commit `d3dfb902c`, before semantic commit `8b0151470`).
  - Live routes predicted: `route system` (`flb_storage_chunk_count`, `flb_storage_metrics_update`, `delta Safe +4`), `route tail-pause` (`flb_tail_file_name`, `delta Safe +1`).
  - Scoped 3-file audit predicted: `Safe=32 → 35`, `Unknown=94 → 91` (expected `generate_chunk_name` to wait for R135-5; in fact it moved directly to `Safe` on R135-1 alone, giving `Safe=32 → 36`, `Unknown=94 → 90`).

## What changed and soundness argument

Commit `8b0151470` added three `extern fn` declarations to existing modules that already mirror the corresponding sources (no new modules, no edits to `src/lib.rs`, `src/main.rs`, `providers/contract-load-path.json`, or `cycle19-resource-contracts.json`), and regenerated `contracts.lock`, `contracts.json` (chunkio), and `contract-inventory.lock` via `quirin-audit pin` and `providers/contracts.py sync`:

1. `providers/qcore-provider-chunkio/contracts/chunkio/resource_content.qv` (`20 → 22` declarations, `83 → 91` clauses):

```qcore
extern fn cio_stats_get(ctx: ptr<mut, u8>, stats: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(stats);
    ensures normal resource_return_none();
};

extern fn cio_stream_get(ctx: ptr<mut, u8>, name: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(name);
    ensures normal resource_return_borrowed_from(ctx, nullable);
};
```

2. `providers/quirin-provider-libc/contracts/libc/unistd.qv` (`30 → 31` declarations, `147 → 150` clauses):

```qcore
extern fn getpid() -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_return_none();
};
```

### Custody audit (`1a9b0d532ff372562f215e69d83555599bbaa06e`)

- **`cio_stats_get` (`lib/chunkio/src/cio_stats.c:28-63`):** Zeroes `*stats` via `memset` (`:35`), walks `ctx->streams` (`:38-62`) and `stream->chunks` (`:43-61`), increments scalar fields of `*stats`, and for `CIO_STORE_FS` calls `cio_chunk_is_up(ch)` (`lib/chunkio/src/cio_chunk.c:616-631`) → `cio_file_is_up(ch, cf)` (`lib/chunkio/src/cio_file.c:1721-1731`) → pure field macros `cio_file_native_is_open(cf)` (`cf->fd != -1`) and `cio_file_native_is_mapped(cf)` (`cf->map != NULL`) (`lib/chunkio/include/chunkio/cio_file_native.h:33-34`). Allocates nothing, frees nothing, stores no pointers, and reaches no `cio_log_*` call (`cio_options.log_cb` is never invoked). Both arguments are strictly borrowed; `void` result carries no custody.
- **`cio_stream_get` (`lib/chunkio/src/cio_stream.c:98-111`):** Walks `ctx->streams` (`:103-108`), compares `strcmp(st->name, name) == 0` (`:105`), and returns `st` (`:106`) or `NULL` (`:110`). Allocates nothing, frees nothing, stores no pointers, and reaches no `cio_log_*` call. Both arguments are strictly borrowed; the returned `struct cio_stream *` is owned by `ctx->streams` (valid until stream/context teardown) or `NULL`, so `resource_return_borrowed_from(ctx, nullable)` holds on every path.
- **`getpid` (`/usr/include/unistd.h:650`):** POSIX scalar query (`extern __pid_t getpid (void) __THROW;`, `__pid_t` = `int` = `i32` on x86_64-pc-linux-gnu, matching `setsid` in `libc/unistd.qv:111`). Takes no arguments, allocates/frees/retains nothing (`resource_return_none()`). Flexible under rule 10j (`requires resource_revision(flexible);`, contract spec C06.2), matching every declaration in `quirin-provider-libc`.
- **Fail-closed guard:** `qcore-provider-chunkio` pins body and declaration hashes in `contracts.lock` (format v4); any upstream change to `cio_stats_get` or `cio_stream_get` withdraws the contract automatically.

### Rule number and Lean

- Rule number: **none** (contract-only card).
- Lean theorems: **none** (no semantic or gateway change).

## Measurement on target files (`1a9b0d532`)

Measured with `target/release/quirin-audit current` on `private/probe/r135-1-selection.json` (`--library-providers contract/profiles/fluent-bit/library-providers.json --jobs 4`) on base `6ac9abc02` (`private/probe/base/diag.json`, receipt `private/gate-slot/20261210T051114Z-377489-short.json`) and after `8b0151470` (`private/probe/after/diag.json`, receipt `private/gate-slot/20261210T055222Z-776747-short.json`):

| Unit / Function | Before (`6ac9abc02`) | After (`8b0151470`) | Status / remaining blocker |
|---|---|---|---|
| **3-file total (126 fns)** | `Safe=32 Unknown=94` | `Safe=36 Unknown=90` | **+4 Safe, 0 regressions** |
| `src/flb_storage.c::flb_storage_chunk_count` | `Unknown` | **`Safe`** | Moved (sole blocker `cio_stats_get` cleared) |
| `src/flb_storage.c::flb_storage_metrics_update` | `Unknown` | **`Safe`** | Moved (sole blocker `cio_stats_get` cleared) |
| `plugins/in_tail/tail_file.c::flb_tail_file_name` | `Unknown` | **`Safe`** | Moved (sole blocker nested `getpid` cleared) |
| `src/flb_input_chunk.c::generate_chunk_name` | `Unknown` | **`Safe`** | Moved directly on R135-1 alone (`getpid()` in `snprintf` variadic tail was its sole blocker; `(uint64_t) tm.tm.tv_sec`/`tv_nsec` were already modeled once `getpid` was contracted) |
| `src/flb_storage.c::get_or_create_rejected_stream` | `Unknown` | `Unknown` | Lost `cio_stream_get`; still blocked on `cio_stream_create` (non-goal) and `interior-borrow-ended` on `st` |
| `src/flb_storage.c::flb_storage_input_create` | `Unknown` | `Unknown` | Lost `cio_stream_get`; still blocked on `cio_stream_create`, `interior-borrow-ended` on `stream`, indirect access, `UnknownAlias` |
| `src/flb_storage.c::metrics_append_general` | `Unknown` | `Unknown` | Lost `cio_stats_get`; still blocked on `msgpack_pack_{str,str_body,map,uint64}` |

Live-route measurement is left to the integrator on `integrate/r135`. Expected direct live-route effect of R135-1 alone: **9 rows** (`+6` on `fluent-bit-system`, `+1` on `fluent-bit-tail-pause`, `+1` on `eight-home`, `+1` on `twelve-home`).

## Pin lock and live-revision checks

- `qcore-provider-chunkio`: `50 → 52 pinned, 0 flexible` (`+ cio_stats_get`, `+ cio_stream_get`; 0 existing entries changed).
- `quirin-provider-libc`: `0 pinned, 194 → 195 flexible` (`~ getpid: flexible`; 0 existing entries changed).
- `cio_stats.c`, `cio_stats.h`, `cio_stream.c`, and `cio_stream.h` are byte-identical (`diff -q` exit 0) across `1a9b0d532`, `66910c10`, `046accf6`, and `6d12f29c`.

| Revision | `pin --check` exit | Recorded | In force via another rev | Not in force | Stale | `cio_stats_get` / `cio_stream_get` |
|---|---|---|---|---|---|---|
| `1a9b0d532ff372562f215e69d83555599bbaa06e` | 0 | 52 | 0 | 0 | 0 | recorded |
| `66910c10a4d7eafa810b84229cf2dcf7b0f26f97` | 1 | 11 | 41 | 0 | 0 | in force via `1a9b0d532` |
| `046accf6aded7906f66a1baf0202da349e521736` | 1 | 21 | 31 | 0 | 0 | in force via `1a9b0d532` |
| `6d12f29c43b6b84fde91f1f124f53a67cf5be08e` | 1 | 3 | 49 | 0 | 0 | in force via `1a9b0d532` |

(Exit 1 at the three live revisions is because pre-existing and new entries are in force through another revision's identity rather than having that revision listed explicitly; `0 not in force, 0 stale` at every revision, so no `--function` entry or omission is needed.)

## Gate table

Scoped gate ran on semantic commit `8b0151470` (`scripts/gate_scope.py --base 6ac9abc02 --out private/gate`; never `--full` or `--landing`). Not rerun for the records-only commit.

| Command | Exit | Counts / result | Log / receipt |
|---|---|---|---|
| `gate_slot.py build -- cargo build --release --locked -p qcore-audit` | 0 | release binary built | `private/gate-slot/20261210T050841Z-371172-build.json` |
| `quirin-audit pin --crate qcore-provider-chunkio` (`1a9b0d532`) | 0 | 52 pinned, 0 flexible (`+ cio_stats_get`, `+ cio_stream_get`) | stdout |
| `quirin-audit pin --crate quirin-provider-libc` (`1a9b0d532`) | 0 | 0 pinned, 195 flexible (`~ getpid: flexible`) | stdout |
| `quirin-audit pin --check --crate qcore-provider-chunkio` (`1a9b0d532`, `66910c10`, `046accf6`, `6d12f29c`) | 0, 1, 1, 1 | 0 not in force, 0 stale at all 4 revisions | see table above |
| `gate_slot.py short -- python3 providers/contracts.py sync` | 0 | chunkio 49 files / 108 decls / 880 clauses; libc updated | `private/gate-slot/20261210T051616Z-379647-short.json` |
| `gate_slot.py short -- python3 providers/contracts.py check` | 0 | all locks, views, linkage, inventories verified | `private/gate-slot/20261210T052641Z-480838-short.json` |
| `python3 scripts/gate_scope.py --base 6ac9abc02 --out private/gate` (on `8b0151470`) | 0 | **19/19 steps passed**: `submodules` (1), `fmt`, `clippy` (×7), `rust-suite` (288 units / 295 summaries / 5445 passed / 0 failed / 12 ignored), `probe-reevaluation_probe`, `probe-reevaluation_followup`, `python` (861 tests / 0 skipped), `provider-package-build`, `provider-package-verify-all`, `provider-package-verify`, `provider-test` (66 summaries / 207 passed / 0 failed / 1 ignored), `provider-fmt`, `provider-clippy` | `private/gate/gate.json` |
| `python3 scripts/apply_amendments.py docs/reports/r135-1-chunkio-stats-stream-getpid/integration-amendments.json --check` | 0 | valid `quirin-amendments/2` | stdout |
| `python3 scripts/check_report_hygiene.py` | 0 | clean | stdout |

## Files likely to conflict

- `providers/qcore-provider-chunkio/contracts.lock`, `providers/qcore-provider-chunkio/contract-inventory.lock`, `providers/qcore-provider-chunkio/contracts.json` (only if another branch modifies chunkio contracts; none of R135-2..5 do)
- `providers/quirin-provider-libc/contracts.lock`, `providers/quirin-provider-libc/contract-inventory.lock` (only if another branch modifies libc contracts; none of R135-2..5 do)
- `docs/reports/INDEX.md` (regenerated by `python3 scripts/build_docs_index.py`)

## Follow-ups

- `cio_stream_create` (`lib/chunkio/src/cio_stream.c:113-178`): invokes `cio_options.log_cb` and allocates/links a stream into `ctx->streams`; remains uncontracted (blocks `get_or_create_rejected_stream` and `flb_storage_input_create`).
- `msgpack_pack_{str,str_body,map,uint64}`: remains uncontracted (blocks `metrics_append_general`).
- Note for R135-5: `generate_chunk_name` already moved `Unknown → Safe` on R135-1 alone, so R135-5's expected move count for `generate_chunk_name` is already discharged once R135-1 merges first.

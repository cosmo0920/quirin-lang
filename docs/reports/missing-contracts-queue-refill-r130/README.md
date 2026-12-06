# R130-REFILL: refill the missing-contracts queue

Card R130-REFILL of batch r130 (USER DECISIONS 2026-12-06: after r129 every
numbered row #1-#46 of
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md)
is landed, so the queue is refilled). Base `9e1ef771a`. Records only: no
contract, provider, lock, Rust, Lean or test file changes.

## Increment paragraph

**R130-REFILL** (USER DECISIONS 2026-12-06; [report](../../reports/missing-contracts-queue-refill-r130/README.md)). The missing-contracts queue gets fifteen new rows, #47-#61, measured at Fluent Bit `1a9b0d532` (`src/` + `plugins/`, `*.c`) after main `9e1ef771a`. The measurement script (`scripts/measure_uncontracted.py`) finds the static call sites of every called function with no `resource_contract_v1` declaration on the provider load paths (1,424 declared functions, `quant #view_of` projections included). It blanks comments, literals and preprocessor lines. It excludes macros, `static` functions, header inlines, member calls through function pointers, and functions called only in their defining unit. That leaves 2,836 candidates with 10,714 call sites. Of these, 927 functions (3,130 sites) belong to `quirin-provider-fluent-bit`. Plugin-internal functions (691 / 2,464), bundled libraries with no provider crate (LuaJIT 874 sites, SQLite 525, others) and other-platform externals (517 / 1,646) are not queued. `scripts/rows.py` groups the candidates by family and provider crate and ranks the groups by aggregate call sites: POSIX mutex/thread lifecycle (191), libc stdio/directory/resolver (153), JSON pack and plugin string properties (140), the AWS client generator and credential-provider locks (92), scheduler timer callbacks, plugin proxy and HTTP server endpoints (87), compression/parser/regex (80), the OpenSSL error queue (75), pipe and event channel (69), the mpack reader (64), CFL variant/kvlist builders (58), the downstream worker (48), the librdkafka client (48), CMetrics encoders (44), CTraces builders (43), and unicode/fstore/HA helpers (42). Each row lists calls/files per function and the callers among the eight r128 lifecycle-census units. Functions that a landed row already omitted fail-closed are cited, not re-listed; they are still the top of the raw ranking (`flb_log_event_decoder_destroy` 260/80, `flb_log_event_encoder_destroy` 186/77, `flb_*_set_context`), and r130 cards are working some of them. Held out of the rows as expected omission classes: pass-by-value `msgpack_object` parameters (`msgpack_pack_object` 222/45, which row #1 listed but which is not a header inline, and `flb_ra_get_value_object` 52/17) and thread-local reads (`flb_coro_get`, `flb_context_get`). The queue's header sentence now names the new revision and method. Prediction: `none`; no row can move.

## What changed

- `docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`:
  - The header sentence names the two measurements: rows #1-#46 at `046accf6` (unchanged figures) and rows #47-#61 at `1a9b0d532` with this method.
  - Rows #47-#61 are added in the existing table format.
  - A section, "Not re-listed by the R130 refill", covers the rest: landed omissions, items in flight, expected omission classes, and families without a provider crate.
- This directory:
  - `scripts/measure_uncontracted.py`: the measurement.
  - `scripts/rows.py`: the grouping.
  - `run/summary.json`: totals by crate.
  - `run/rows.md`: the generated rows and lists.
  - `run/digests.txt`: SHA-256 of the full `candidates.tsv`/`sites.tsv`, kept in the worktree-private `private/refill/run7/` (330 KB and 609 KB; not committed).
  - `PREDICTION.md`.

## Method

Commands (Fluent Bit checkout `private/fb-1a9b0d532/fluent-bit-clang-source`
at `1a9b0d532ff372562f215e69d83555599bbaa06e`, read only):

```sh
python3 docs/reports/missing-contracts-queue-refill-r130/scripts/measure_uncontracted.py \
    <fb-1a9b0d532>/fluent-bit-clang-source . private/refill/run7
python3 docs/reports/missing-contracts-queue-refill-r130/scripts/rows.py private/refill/run7
```

- **Declared.** Every `extern fn` whose contract block contains `requires resource_contract_v1` in a module listed in `providers/contract-load-path.json` or `providers/user-crates-load-path.json`. That gives 1,424 names, projections included. A function that has only a non-`resource_view` model stays a candidate. The `non_v1_models` column names that model: such a function is projection work (`flb_pipe_create`, `rd_kafka_topic_name`, `rd_kafka_destroy` in the new rows).
- **Call site.** `name (` in a `src/` or `plugins/` `*.c` file, after comments, string and character literals, and preprocessor lines (with continuations) are blanked. These do not count: a type position (a definition or prototype), a C keyword or type word, and a member call through `.` or `->`. Other sites in the unit that defines the function count, as in rows #1-#46. Definition lines are not counted: #46 recorded `flb_output_new` at 7/7, and its seventh site was the definition (`src/flb_output.c:1221`). Here it is 6/6.
- **Excluded functions.** A name is excluded when:
  - it has no non-`static` definition in `src/`, `include/`, `plugins/` or `lib/` and is a `#define` there (a macro);
  - every definition is `static`, or `inline` in a header (header inlines; msgpack-c's `msgpack_pack_inline_func(_x)` template expands to these);
  - every one of its call sites is in a unit that defines it.
- **Crate.** A function goes to the crate of the directory holding its non-`static` definition, from a fixed table (`src` to fluent-bit, `lib/cfl` to cfl, and so on). `mpack_*` goes to mpack, because vendored copies are also built in cmetrics, ctraces and cprofiles. Externals go to libc, openssl or libcurl when the host's `/usr/include` declares them. A vendored helper that is also built inside a crate-owned library (xxhash, protobuf-c, rbtree, libco) goes to no crate. This classification uses the host's headers and is only a grouping aid. The call counts do not depend on it.
- **Hints, not custody readings.** The script reads each definition for three omission classes: a pass-by-value parameter (a `struct`/`union`, `msgpack_object`, `mpack_tag_t` or `va_list`), a function-pointer parameter, and a thread-local read (`FLB_TLS_GET`/`pthread_getspecific`). A row card still reads every body.
- **Census units.** These are the eight units of the r128 FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT selection ([selection.json](../fb-plugin-chunk-lifecycle-audit/path-gap/selection.json)): `src/flb_input_chunk.c`, `flb_input.c`, `flb_filter.c`, `flb_output.c`, `flb_task.c`, `flb_engine_dispatch.c`, `plugins/in_tail/tail.c`, `lib/chunkio/src/cio_chunk.c`. The r129 cards' `system_refs.sh` probed a different eight-unit set (`sb.c`, `flb_storage.c`, `flb_engine.c`, `flb_scheduler.c` instead of `flb_input.c`, `flb_filter.c`, `tail.c`, `cio_chunk.c`). The script records callers in both sets (`census_units`, `system_units` in `candidates.tsv`). The rows cite the census set, as the brief asks.

## Results

Totals ([run/summary.json](run/summary.json)): 2,836 candidates, 10,714 sites.

| Class | Functions | Sites |
|---|---:|---:|
| `quirin-provider-fluent-bit` | 927 | 3,130 |
| plugin-internal (not queued) | 691 | 2,464 |
| external, unclassified (Windows, macOS, eBPF, libpq, ...) | 517 | 1,646 |
| LuaJIT (no crate) | 66 | 874 |
| `quirin-provider-libc` | 106 | 581 |
| SQLite (no crate) | 24 | 525 |
| `quirin-provider-msgpack` | 10 | 245 |
| `quirin-provider-cfl` | 39 | 200 |
| `quirin-provider-openssl` | 100 | 178 |
| `qcore-provider-cmetrics` | 49 | 110 |
| `qcore-provider-ctraces` | 50 | 101 |
| `quirin-provider-mpack` | 21 | 91 |
| `qcore-provider-librdkafka` | 24 | 69 |
| `qcore-provider-libevent` (monkey) | 17 | 31 |
| `qcore-provider-chunkio` | 15 | 28 |

The new rows (full text in the queue and [run/rows.md](run/rows.md)):

| Row | Family (crate) | Sites / files | Functions |
|---|---|---:|---:|
| #47 | POSIX mutex & thread lifecycle (libc) | 191 / 58 | 10 |
| #48 | libc stdio, directory, resolver & string (libc) | 153 / 43 | 10 |
| #49 | JSON pack, plugin string properties & URL/utils (fluent-bit) | 140 / 71 | 8 |
| #50 | AWS client generator, credential-provider locks & compression (fluent-bit) | 92 / 25 | 9 |
| #51 | Scheduler timer callbacks, plugin proxy, HTTP server endpoints, lock & SQLDB (fluent-bit) | 87 / 44 | 8 |
| #52 | Compression, parser & regex (fluent-bit) | 80 / 49 | 9 |
| #53 | OpenSSL error queue, BIGNUM/RSA & provider loading (openssl) | 75 / 9 | 10 |
| #54 | Pipe & event channel lifecycle (fluent-bit) | 69 / 21 | 6 |
| #55 | mpack reader & tag helpers (mpack) | 64 / 3 | 8 |
| #56 | CFL variant & kvlist builders, SDS & arena options (cfl) | 58 / 24 | 10 |
| #57 | Downstream worker, connection timeouts & network accept (fluent-bit) | 48 / 15 | 10 |
| #58 | librdkafka client configuration, poll & topic lifecycle (librdkafka) | 48 / 6 | 10 |
| #59 | CMetrics encoders/decoders, labels & value getters (cmetrics) | 44 / 22 | 10 |
| #60 | CTraces resource/scope/span builders & OTel codec (ctraces) | 43 / 8 | 10 |
| #61 | Unicode conversion, file read, FStore & upstream HA (fluent-bit) | 42 / 24 | 8 |

The rows' census-unit callers:
- `pthread_mutex_destroy`: `flb_input.c` 8.
- `pthread_mutex_init`: `flb_input.c` 3, `flb_task.c` 1.
- `flb_utils_set_plugin_string_property`: `flb_output.c` 18, `flb_input.c` 14, `flb_filter.c` 2.
- `flb_sched_timer_cb_create`/`_destroy`, `flb_upstream_get_config_map`, `flb_tls_get_config_map` and `flb_pipe_event_channel_create`: `flb_input.c` and `flb_output.c`, one each.
- `flb_pipe_write_all`: `flb_output.c` 2.
- `cmt_histogram_buckets_create_size`: `flb_output.c` 2.
- No other row function is called in a census unit.

Which units the integrator's routes select is not changed by this card.

## Not re-listed

Previously queued functions that are still undeclared are cited in the queue
section, not re-listed. [run/rows.md](run/rows.md) lists every such function with five or more sites and its row. The largest:
- `flb_log_event_decoder_destroy` (260/80, #2/#34);
- `flb_log_event_encoder_destroy` (186/77, #2);
- `flb_*_set_context` (59/52, 58/58, 25/23, #15);
- `flb_sqldb_query` (#10);
- `flb_sched_ctx_get` (#11);
- `flb_ra_translate` (#12);
- `cfl_kvlist_insert_s` and `cfl_variant_create_from_string_s` (#18).

In flight in r130:
- `flb_output_new`/`flb_filter_new` (R130-FLB-NEW-PENDING);
- the six #43 `cfl_*_in` constructors (R130-CFL-ARENA);
- `cio_chunk_is_locked` (R130-CIO-MODELS).

Five more arena constructors share #43's omission class: `cfl_variant_create_from_kvlist_in` 10/4, `_string_s_in` 6/5, `_array_in` 6/4, `_int64_in` 5/5 and `_uint64_in` 5/5. They are not in a row and are left to R130-CFL-ARENA's outcome (follow-up).

## Prediction

[PREDICTION.md](PREDICTION.md): `route system` / `none`. Nothing a route reads
changes.

## Provider and pin checks

None apply: no `providers/` file changed, so no pin, `contracts.py sync`/`check`
or `views --check` step is needed.

## Files likely to conflict

`docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`. The other r130 cards update their own rows: #46 (FLB-NEW-PENDING), #43 (CFL-ARENA), and the ChunkIO and librdkafka bullets (CIO-MODELS, RDKAFKA). This card replaces the header line, adds rows after #46's line, and adds a section before "Existing detailed `.qv` models". The edits are line-disjoint unless another card also edits the header or #46's line. Also `docs/reports/INDEX.md`, which is generated, so rerun `scripts/build_docs_index.py`.

## Follow-ups

- Row #1 says the `msgpack_pack_*` functions are header `inline` wrappers. `msgpack_pack_object` (222/45) is a real function (`lib/msgpack-c/src/objectc.c:39`). It takes `msgpack_object` by value, so it stays a fail-closed omission. Declaring it, and `flb_ra_get_value_object` (52/17), needs vocabulary for by-value struct parameters.
- Families with no provider crate, LuaJIT (874 sites) and SQLite (525) the largest: whether to add crates is a user decision.
- Plugin-internal functions (691 / 2,464) are not queued. The placement rule would put them in `quirin-provider-fluent-bit` under `plugins/<p>/`, but each is called within one plugin.
- The thread-local-getter rule (open since r128) also decides `flb_coro_get`, `flb_context_get` and `flb_engine_shutdown`.
- The five remaining `cfl_*_in` constructors follow R130-CFL-ARENA's outcome.

## Gate

The scoped card gate ran on `40fbecd8a`, the tree with every change and
record. Command: `sh private/toolchain/env.sh python3 scripts/gate_scope.py
--base 9e1ef771a --out private/gate/run2`. Exit 0. The record is
[gate.json](gate.json), and the logs are in the worktree-private
`private/gate/run2/`. The selection reached no crate, Lean module or provider
gate.

| Step | Exit | Counts |
|---|---:|---|
| submodules | 0 | 1 submodule, none moved |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| Python suite (`unittest discover -s scripts/tests`) | 0 | 861 tests, 0 skipped |

The first attempt was refused before any step ran (exit 1): its `--out` named
an existing directory. The later commit adds only this table and `gate.json`
(records only), so the gate was not rerun.

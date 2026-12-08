# MISSING-CONTRACTS-59-CMETRICS-CODEC-LABELS

Batch r133, card R133-59: missing-contracts queue row #59 (CMetrics
encoders/decoders, labels and value getters), crate
`qcore-provider-cmetrics`. Base `035b4637c`. Probe `22a57d2c1`, prediction
`5e97ce6d0`, module `d26c2d802`, records after it. Scoped gate only; the
integrator runs the full gate on `integrate/r133`.

## Increment

The increment paragraph is in
[integration-amendments.json](integration-amendments.json) (schema
`quirin-amendments/2`; `apply_amendments.py --check` exit 0).

## Declarations

One new flat module, `providers/qcore-provider-cmetrics/contracts/cmetrics/resource_codec_labels.qv`:
every candidate is defined in `lib/cmetrics/src/`, the directory the crate's
other modules mirror. Bodies are cited in the module header by file:line at
`1a9b0d532`; the header carries the NOT CLAIMED list.

| Function | Body (`lib/cmetrics/src`) | Parameters | Result |
|---|---|---|---|
| `cmt_encode_text_create` | `cmt_encode_text.c:646-700` | `cmt` borrowed (read only) | `resource_return_owned(nullable)` (CFL SDS), released by `cmt_encode_text_destroy` |
| `cmt_encode_text_destroy` | `cmt_encode_text.c:702-705` | `resource_released(text, nullable)` (`cfl_sds_destroy` is NULL-guarded) | none |
| `cmt_label_add` | `cmetrics.c:203-206` -> `cmt_label.c:63-88` | `cmt`, `key`, `val` borrowed (copied into a context-owned label) | none (`i32`) |
| `cmt_encode_opentelemetry_create` | `cmt_encode_opentelemetry.c:3803-3901` | `cmt` borrowed (encoder context of its own, always destroyed) | `resource_return_owned(nullable)`, released by `cmt_encode_opentelemetry_destroy` |
| `cmt_encode_opentelemetry_destroy` | `cmt_encode_opentelemetry.c:3903-3906` | `resource_released(text, nullable)` | none |
| `cmt_encode_msgpack_create` | `cmt_encode_msgpack.c:589-682` | `cmt`, `out_size` borrowed; `eq 0` `resource_out(out_buf, nonnull)`, `ne 0` `resource_borrowed(out_buf)` | none (`i32`); buffer released by the declared `cmt_encode_msgpack_destroy` |
| `cmt_histogram_buckets_create_size` | `cmt_histogram.c:28-61` | `bkts` (copied), `count` borrowed | `resource_return_owned(nullable)`, released by the declared `cmt_histogram_buckets_destroy` |
| `cmt_counter_get_val` | `cmt_counter.c:163-180` | all borrowed | none (`i32`) |
| `cmt_gauge_get_val` | `cmt_gauge.c:180-198` | all borrowed | none (`i32`) |
| `cmt_decode_prometheus_create` | `cmt_decode_prometheus.c:75-128` | `in_buf`, `in_size`, `opts` borrowed; `eq 0` `resource_out(out_cmt, nonnull)`, `ne 0` `resource_borrowed(out_cmt)` | none (`i32`); context released by the declared `cmt_destroy` |

Points that decided the readings:

- Both SDS encoders grow their buffer through `cfl_sds_cat_safe` /
  `cfl_sds_printf`, which replace it only with a successful reallocation
  (`lib/cfl/src/cfl_sds.c:377-390`), so the returned pointer is the live
  buffer or `NULL` from the initial allocation.
- The OTLP encoder's strings are fresh copies (`fetch_metadata_string_key`
  `:1688-1707`, `initialize_metric` `:2847-2866`, arena copies
  `:2176-2187`); `destroy_opentelemetry_context` (`:3098-3117`) frees only
  the encoder's allocations, never anything reachable from `cmt`.
- `cmt_encode_msgpack_create` writes the slots only on `0`; on a writer
  error the MPack teardown has freed the buffer, and on success it is never
  NULL (`lib/cmetrics/lib/mpack/src/mpack/mpack.c:1090-1117`). A nonzero
  pack result after a clean teardown leaks the buffer inside the callee
  (`:674-676`); the caller's slot is unwritten, so the clause holds (recorded
  as NOT CLAIMED and as a follow-up).
- `cmt_decode_prometheus_create` writes `*out_cmt` exactly when the result
  is `0` and destroys the context otherwise; both early failures return `10`
  (`CMT_DECODE_PROMETHEUS_ALLOCATION_ERROR`) without writing. The Flex
  scanner's default `YY_FATAL_ERROR` terminates the process (no normal
  return), so no clause is stated for that path; it is not a non-local exit
  in the sense of `resource_non_local_exit()` (no return to a caller frame).

## Omissions

None. Every candidate's custody is unconditional on every normal return or
keyed on the `0` status through the landed conditional-out-slot form.

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) writes
[run/probe-call-sites.txt](run/probe-call-sites.txt); the totals equal the
queue row's (44 calls / 22 files).

| Function | Calls/files | Declared |
|---|---|---|
| `cmt_encode_text_create` | 5/5 | yes |
| `cmt_encode_text_destroy` | 5/5 | yes |
| `cmt_label_add` | 5/5 | yes |
| `cmt_encode_opentelemetry_create` | 5/4 | yes |
| `cmt_gauge_get_val` | 5/1 | yes |
| `cmt_encode_msgpack_create` | 4/4 | yes |
| `cmt_encode_opentelemetry_destroy` | 4/4 | yes |
| `cmt_histogram_buckets_create_size` | 4/3 | yes |
| `cmt_counter_get_val` | 4/1 | yes |
| `cmt_decode_prometheus_create` | 3/3 | yes |

Each candidate has one definition in `lib/cmetrics/src/` and a plain
prototype in `lib/cmetrics/include/cmetrics/`: none is a macro or static
inline. None was declared under `providers/*/contracts` on the base.

## Measurement

The prediction is [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`5e97ce6d0`) after the probe (`22a57d2c1`) and before the module
commit (`d26c2d802`). [scripts/system_refs.sh](scripts/system_refs.sh)
writes [run/probe-system-refs.txt](run/probe-system-refs.txt): only
`src/flb_output.c` calls a candidate, `cmt_histogram_buckets_create_size`
twice in `flb_output_init_all` (the census "output 2"), whose results go to
the uncontracted `cmt_histogram_create`. Per the batch brief this card does
not run the system route, opt-in current or the full gate; the integrator
measures the batch on `integrate/r133`. No moved row is claimed.

## Pin and provider checks

- `contracts.py sync` before the pin: exit 1, asking for the pin (as
  designed). The first pin attempt, before that sync listed the module,
  was refused (QI014, exit 2).
- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  qcore-provider-cmetrics`: exit 0, 101 pinned, 0 flexible (91 before); ten
  entries added; the `contracts.lock` diff is insertions only. No existing
  entry changed.
- Live routes' revisions (USER DECISION 2026-12-05), `pin --check` (read
  only), before and after the `--function` pins:

  | Revision | This card's 10 | Crate-wide line (final) | Exit |
  |---|---|---|---|
  | `66910c10` | 9 in force through the `1a9b0d532` identity; `cmt_gauge_get_val` not in force (source-changed), then pinned | 35 recorded, 66 via another revision, 0 not in force, 0 stale | 1 |
  | `046accf6` | the same | 48 recorded, 53 via another, 0 not in force, 0 stale | 1 |
  | `6d12f29c` | the same | 3 recorded, 98 via another, 0 not in force, 0 stale | 1 |

  `cmt_gauge_get_val`'s identity differed only in
  `tests/runtime/in_prometheus_textfile.c` call sites. Its body and its
  callee `cmt_map_metric_get_val` are byte-identical at all three trees, so
  custody is unchanged and it was pinned with `--function
  cmt_gauge_get_val` at each (exit 0, 101 pinned, 0 flexible; insertions
  only). The final checks report only "not recorded" lines.
- `contracts.py sync` after the pins: exit 0; `contract-inventory.lock`
  records the module with 10 declarations and 46 clauses;
  `contract/profiles/cmetrics-counter/source-contracts.json` follows the new
  `contracts.json` digest. `contracts.py check`: exit 0.
- `contracts.json` is regenerated by `sync` in this crate (no hand list);
  `cycle19-resource-contracts.json` was edited by hand (end of the cmetrics
  group). No `#view_of`, so no `views --check`. No host path under
  `providers/`.

Logs: worktree `private/r133-59/` (`build-audit`, `sync-1..3`, `pin-1a9b`,
`pinfn-*`, `check-*`, `check-1`, `gate-scope`, `crate-test`; each with
`.log` and `.exit`) and `private/gate/`.

## Files likely to conflict

R133-60 (ctraces) and the fluent-bit and librdkafka cards are in other
crates. Shared files:

- `providers/contract-load-path.json`: rerun `contracts.py sync`.
- `cycle19-resource-contracts.json`: keep every card's line.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerate.
- `missing-contracts-queue.md`: only the row #59 line.

## Follow-ups

- `cmt_decode_prometheus_destroy` (`cmt_decode_prometheus.c:130-133`, a
  plain `cmt_destroy(cmt)` wrapper) is the release two row-59 callers use
  (`prometheus_textfile.c:292`, `ne_textfile_linux.c:169`) but is not in
  the row; those rows stay Unknown on it until it is declared (released
  nonnull, as `cmt_destroy`).
- `cmt_encode_msgpack_create` leaks its MPack buffer when a pack step fails
  after a clean writer teardown (`cmt_encode_msgpack.c:666-676`): a
  candidate upstream defect to report to CMetrics, not claimed as one here.
- `cmt_histogram_create` stays omitted (row #44); its callers keep the
  blocker, including the three `cmt_histogram_buckets_create_size` callers.

## Gate

Every command ran through `private/toolchain/env.sh`; the build and the gate
ran under `scripts/gate_slot.py`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 035b4637c` (scoped; tree `d26c2d802` plus the then-uncommitted records of `05a2333f5`) | stopped | **Stopped by USER DECISION 2026-12-09** (cards run only provider and `quirin-audit` checks; the full gate runs on the merged r133 tip) after 2 h 31 min, during the Python step. **Finished, all exit 0:** fmt, the five Clippy steps, both reevaluation probes, rust-suite (280 units, 3,561 passed, 0 failed, 10 ignored; 786 s run). Not reached or interrupted: Python, provider packages, provider workspace tests, provider fmt/Clippy |
| `cargo test --manifest-path providers/Cargo.toml -p qcore-provider-cmetrics --locked --offline` | 0 | 1 passed, 0 failed |
| `providers/contracts.py sync` (before pin / after pin / after `--function` pins) / `check` | 1 / 0 / 0 / 0 | before-pin exit asks for the pin, as designed |
| `quirin-audit pin --crate qcore-provider-cmetrics` at `1a9b0d532` | 0 | 101 pinned, 0 flexible, +10, insertions only |
| `quirin-audit pin --function cmt_gauge_get_val` at `66910c10` / `046accf6` / `6d12f29c` | 0 / 0 / 0 | identity recorded beside the others |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | 0 not in force, 0 stale crate-wide |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | passed |
| `scripts/build_docs_index.py` | 0 | 10 index files written |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 / 0 | no file changed |

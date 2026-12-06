# MISSING-CONTRACTS-44-CMETRICS-REMAINDER

USER DECISION 2026-12-04 (work the remaining queue rows five at a time; batch
r129). The remainder of queue row **#44** and the CMetrics bullet of
"Existing detailed `.qv` models not yet projected to `resource_view`" in
[missing-contracts-queue.md](../../plans/fluent-bit-system-coverage/missing-contracts-queue.md).
Base `10716d0c9`. Contracts pinned at Fluent Bit
`1a9b0d532ff372562f215e69d83555599bbaa06e` (`lib/cmetrics`). No analyser
code, no rule change, no Lean change (a provider contract module only).

## Increment

**MISSING-CONTRACTS-44-CMETRICS-REMAINDER** (USER DECISION 2026-12-04; queue row #44 remainder and the CMetrics bullet of "Existing detailed `.qv` models not yet projected"; [report](README.md)). New provider module `qcore-provider-cmetrics:cmetrics/resource_codec_setters.qv` (every body is in `lib/cmetrics/src/` directly, so the module is flat) declares thirteen functions in resource contract v1, each body read at `1a9b0d532`, each borrowing every argument with no result custody: `cmt_decode_opentelemetry_destroy` (NULL-guarded; destroys every `struct cmt` of the caller's list head and never frees the head, as the landed member-releasing `flb_crypto_cleanup`), and twelve `resource_view` projections carrying `quant #view_of` of their existing detailed models (entailed by the models' custody frames): `cmt_metric_set_exp_hist_count`, `cmt_metric_set_exp_hist_sum`, `cmt_metric_hist_count_set`, `cmt_metric_hist_sum_set`, `cmt_metric_hist_set`, `cmt_summary_quantile_set`, `cmt_summary_sum_set`, `cmt_summary_count_set` (`cmetrics/metric_setters.qv`), `cmt_untyped_set`, `cmt_histogram_set_default`, `cmt_summary_set_default`, `cmt_exp_histogram_set_default` (`cmetrics/typed_setters.qv`). `cmt_decode_opentelemetry_create` is omitted fail-closed (it moves the decoded contexts into the caller's list head: ownership transferred into a container v1 cannot name), and `cmt_histogram_create`, re-read, stays omitted (the caller's `buckets` is freed on the later failure paths but not on the early NULL returns). `cmt_map_create`, `cmt_opts_init`, `cmt_opts_exit` and `cmt_metric_set` were already projected, and `metric_values.qv` is already resource v1, so the CMetrics bullet has no remaining function. Call sites re-measured at `1a9b0d532` (Fluent Bit `src/`+`plugins/`: 8/4, 1/1, 1/1, 2/2, 2/2, 1/1, 1/1, 1/1, 1/1, 1/1, 0/0, 2/1, 0/0; none a macro or static inline). Pinned with 0 flexible (91 pinned, 13 added, insertions only); in force at `66910c10`, `046accf6` and `6d12f29c` through the `1a9b0d532` identity with no per-revision pin; `contracts.py sync`/`check` and `quirin-audit views --check` (66 multi-module functions, 70 relations) exit 0. The prediction (no fluent-bit-system row moves: the one system caller of a candidate, `src/flb_output.c`, calls only the omitted `cmt_histogram_create`) rests on the probe; the system route and opt-in current are left to the integrator's batch measurement.

## Declarations

All bodies are in `lib/cmetrics/src/` directly, so the module is flat at
`cmetrics/resource_codec_setters.qv`. Every declaration borrows every
argument (scalars by value, no by-value struct) and returns no custody.

| Function | Body (`1a9b0d532`, `lib/cmetrics/src/`) | `#view_of` | Custody |
|---|---|---|---|
| `cmt_decode_opentelemetry_destroy` | `cmt_decode_opentelemetry.c:2244-2249`, `:2162-2175` | none (new) | `context_list` borrowed: NULL-guarded; every `struct cmt` in the list is unlinked and `cmt_destroy`ed, the list head is never freed and is left empty |
| `cmt_metric_set_exp_hist_count` | `cmt_metric.c:280-283` | `metric_setters.qv` | one atomic store into `metric` |
| `cmt_metric_set_exp_hist_sum` | `cmt_metric.c:285-295` | `metric_setters.qv` | two atomic stores into `metric` |
| `cmt_metric_hist_count_set` | `cmt_metric_histogram.c:108-122`, `:42-55` | `metric_setters.qv` | CAS loop storing scalars |
| `cmt_metric_hist_sum_set` | `cmt_metric_histogram.c:139-152`, `:57-76` | `metric_setters.qv` | CAS loop storing scalars |
| `cmt_metric_hist_set` | `cmt_metric_histogram.c:154-168`, `:25-40` | `metric_setters.qv` | CAS loop storing into `metric->hist_buckets` |
| `cmt_summary_quantile_set` | `cmt_summary.c:217-235` | `metric_setters.qv` | guarded no-op, else CAS loop storing scalars |
| `cmt_summary_sum_set` | `cmt_summary.c:237-249` | `metric_setters.qv` | CAS loop storing scalars |
| `cmt_summary_count_set` | `cmt_summary.c:251-265` | `metric_setters.qv` | CAS loop storing scalars |
| `cmt_untyped_set` | `cmt_untyped.c:100-117` | `typed_setters.qv` | map lookup (borrowed result), `cmt_metric_set`; `0`/`-1` |
| `cmt_histogram_set_default` | `cmt_histogram.c:370-403`, `:302-331` | `typed_setters.qv` | map lookup, map-owned `hist_buckets`, reads `bucket_defaults`; `0`/`-1` |
| `cmt_summary_set_default` | `cmt_summary.c:267-312` | `typed_setters.qv` | map lookup, map-owned `sum_quantiles`, reads `quantile_values`; `0`/`-1` |
| `cmt_exp_histogram_set_default` | `cmt_exp_histogram.c:102-200` | `typed_setters.qv` | map lookup; copies the caller's bucket arrays into fresh arrays freed before a `-1` return or stored into the metric (whose old arrays it frees); `0`/`-1` |

Projection entailment. Each `metric_setters.qv` model carries a
`#custody_frame`: no event of the call releases, transfers or escapes
`metric` or anything nested in it. Each `typed_setters.qv` model carries
`#root_custody` (owner and map), a metric custody condition and, where the
call reads caller arrays, `#active_input_custody`; together they state that
no argument object is released, transferred or escaped. A borrow-all
declaration with no result custody is what these conditions entail. The
`contract_views` check itself verifies signature agreement; the projection
signatures are copied from the models (so `cmt_exp_histogram_set_default`'s
`size_t` counts are spelled `u64`, under the model's `#size_abi` premise).

What the CMetrics bullet named, and where it stands on the base:

- `cmt_map_create`, `cmt_opts_init`, `cmt_opts_exit` and `cmt_metric_set`
  were already projected with `quant #view_of` (`resource_map.qv`,
  `resource_metrics.qv`); `cmt_counter_set` and `cmt_gauge_set` are paired
  through the registry. Unchanged here.
- `cmetrics/metric_values.qv` (the `cmt_metric_get_*` / `cmt_metric_set_*`
  accessors) is itself a `resource_contract_v1` module, not a detailed
  model, so nothing there needs a projection.
- The remaining detailed functions are the eight in `metric_setters.qv` and
  the four in `typed_setters.qv` above; all twelve are projected. The bullet
  has no remaining CMetrics function.

The module header cites each fact and lists what is NOT CLAIMED: the release
of the contexts held by the list passed to `cmt_decode_opentelemetry_destroy`
(container contents); allocations and releases inside a metric or map;
nonnull preconditions of borrowed parameters; array extents and index
ranges, atomic-backend correctness, CAS-loop termination and caller-side
exclusion (premises of the detailed models).

`cmt_decode_opentelemetry_destroy` releases container contents behind a
borrowed head, as the landed `flb_crypto_cleanup` (row 40) and
`flb_oauth2_jwt_destroy` (row 31) release members of a borrowed argument.
Every caller passes the address of a stack `struct cfl_list` that only
`cmt_decode_opentelemetry_create` or `flb_opentelemetry_metrics_json_to_cmt`
filled (`src/wasm/sdk.c:388`, `:415`, `plugins/in_opentelemetry/opentelemetry_prot.c:432-441`,
`plugins/processor_fts/fts_metrics.c:564`, `fts_metric_window.c:281`), and
reaches the contexts only through `cfl_list_entry`, so no tracked resource
aliases a destroyed context.

## Omissions

| Function | Body | Reason |
|---|---|---|
| `cmt_decode_opentelemetry_create` | `cmt_decode_opentelemetry.c:2203-2242` | On success it leaves freshly allocated `struct cmt` contexts linked into the caller's list head; on failure it destroys them (`:2238-2240`). The ownership is transferred into a container the v1 vocabulary cannot name, so a borrow-all declaration would hide the allocations (a missing destroy would read leak-free). Omitted fail-closed. |
| `cmt_histogram_create` | `cmt_histogram.c:209-283` | Re-read at `1a9b0d532`; the queue's reason holds. The caller's `buckets` is left unfreed on the early NULL returns (`:217-241`: argument checks and the `calloc` failure) and stored into `h` on success, but freed through `cmt_histogram_destroy(h)` on the later failures (`:258-279`: bucket order, `cmt_opts_init`, `cmt_map_create`). Conditional ownership transfer; kept omitted. |

## Call sites at `1a9b0d532`

[scripts/count.sh](scripts/count.sh) -> [run/probe-call-sites.txt](run/probe-call-sites.txt)
(Fluent Bit `src/` + `plugins/`, then the count inside `lib/cmetrics/src`;
queue figures from `046accf6` in parentheses where the queue gives one;
definitions and prototypes excluded):

| Function | `src/`+`plugins/` | `lib/cmetrics/src` |
|---|---|---|
| `cmt_decode_opentelemetry_destroy` | 8/4 (8/4) | 0 |
| `cmt_decode_opentelemetry_create` | 3/3 | 0 |
| `cmt_histogram_create` | 6/5 (6/5) | 5 |
| `cmt_metric_set_exp_hist_count` | 1/1 | 2 |
| `cmt_metric_set_exp_hist_sum` | 1/1 | 2 |
| `cmt_metric_hist_count_set` | 2/2 | 4 |
| `cmt_metric_hist_sum_set` | 2/2 | 3 |
| `cmt_metric_hist_set` | 1/1 | 4 |
| `cmt_summary_quantile_set` | 1/1 | 2 |
| `cmt_summary_sum_set` | 1/1 | 2 |
| `cmt_summary_count_set` | 1/1 | 2 |
| `cmt_untyped_set` | 1/1 | 1 |
| `cmt_histogram_set_default` | 0/0 | 1 |
| `cmt_summary_set_default` | 2/1 | 1 |
| `cmt_exp_histogram_set_default` | 0/0 | 0 |

Each is a real function defined in `lib/cmetrics/src` with a public
prototype; none is a macro or static inline (the CAS exchange helpers they
call are static inlines, which is why they are read here, not declared).
None of the thirteen declared functions was declared under
`providers/*/contracts` in `resource_contract_v1` on the base; the twelve
projected ones were declared only in their detailed models.

## Measurement

Prediction: [PREDICTION.md](PREDICTION.md) (`route system` / `none`),
committed (`a1983930c`) before the semantic commit (`e7d74b2f1`).
[scripts/system_refs.sh](scripts/system_refs.sh) ->
[run/probe-system-refs.txt](run/probe-system-refs.txt): of the eight
fluent-bit-system units only `src/flb_output.c` calls a candidate,
`cmt_histogram_create` at `:2229` and `:2245`, which stays omitted. No
declared function is called by a system unit.

**Not measured by this card.** Per the batch brief the fluent-bit-system
route, opt-in current and full-route audits are not run here, and the
integrator measures the batch once. Pinned routes (`quirin-audit measure
--declared`) cannot run on this host. No moved row and no Unknown -> Safe
move is claimed. Where a move could appear on opt-in current: a caller row
blocked only by one of these calls, in `src/opentelemetry/flb_opentelemetry_metrics.c`,
`plugins/processor_cumulative_to_delta/cumulative_to_delta_core.c`,
`plugins/in_node_exporter_metrics/ne_vmstat_linux.c`,
`plugins/in_event_type/event_type.c` and the CMetrics library units. The
callers of `cmt_decode_opentelemetry_destroy` keep the omitted
`cmt_decode_opentelemetry_create` or the undeclared
`flb_opentelemetry_metrics_json_to_cmt` as a blocker.

## Pin and provider checks

- `quirin-audit pin --source-root <prepared 1a9b0d532 checkout> --crate
  qcore-provider-cmetrics`: exit 0, 91 pinned, 0 flexible (78 before). The
  thirteen new entries were added and the `contracts.lock` diff is
  insertions only (377 lines). A first pin ran before the module was in the
  crate's resource view and pinned nothing: the loader refused
  `ptr<mut, u64>` / `ptr<mut, f64>` parameters (the resource-v1 ABI table
  admits only `u8` as a non-pointer pointee), so those four data-array
  parameters are spelled `ptr<mut, u8>`. `contract_views` reads every
  non-pointer pointee as one ABI category, so the projections still agree
  with the models' signatures.
- `python3 providers/contracts.py sync` (first run before the pin exited 1
  asking for it, as designed), then `sync` and `check` after the pin: exit 0
  each. `contract-inventory.lock`: module `cmetrics/resource_codec_setters.qv`,
  13 declarations. `contract/profiles/cmetrics-counter/source-contracts.json`
  follows the digest of `contracts.json`.
- `quirin-audit views --sync`, then `--check`: exit 0, 66 multi-module
  functions and 70 checked relations (54 and 58 on the base: +12 each, all
  `lifecycle_profiles`, source `declared`).
- Live routes' revisions (USER DECISION 2026-12-05, "Pin at audited
  revisions"). I ran `quirin-audit pin --source-root <tree> --check --crate
  qcore-provider-cmetrics` (read only) at each revision:

  | Revision | Route | This card's 13 declarations | Crate-wide line |
  |---|---|---|---|
  | `66910c10` | corpus / twelve-home | 13 in force through the `1a9b0d532` identity, 0 not in force | 34 recorded, 57 in force via another revision, 0 not in force, 0 stale |
  | `046accf6` | system | 13 in force through the `1a9b0d532` identity, 0 not in force | 47 recorded, 44 via another, 0 not in force, 0 stale |
  | `6d12f29c` | slice | 13 in force through the `1a9b0d532` identity, 0 not in force | 2 recorded, 89 via another, 0 not in force, 0 stale |

  Each check exits 1 with nothing out of force (the r128 integration record
  shows the same exit for cmetrics). The audited sites match the identity
  reviewed at `1a9b0d532`, so no `--function` pin was needed and this step
  left the lock unchanged. A first attempt at the three checks ran while
  `contracts.py sync` was rewriting the load path and exited 2 ("declares no
  resource view to pin"). Discarded; the reruns above follow the sync.
  Logs: `private/mc44/check-{66910c10,046accf6,6d12f29c}.log`.
- The module is listed by hand in
  `providers/qcore-provider-cmetrics/contracts.json` and
  `cycle19-resource-contracts.json`, in the module commit (`e7d74b2f1`). No
  host path under `providers/`.

## Files likely to conflict

`providers/qcore-provider-cmetrics/{contracts.json,contracts.lock,contract-inventory.lock}`,
`providers/contract-load-path.json`, `providers/contract-views.lock` and
`cycle19-resource-contracts.json` each take one sorted insertion (or twelve
`multi_module` / relation entries in the views lock). Card R129-46
(fluent-bit/cfl/cmetrics projections) touches the same cmetrics files and the
views lock; if it also projects any of these twelve functions, keep one
declaration (a second view module would make a three-module function).
Resolve the generated files by re-running pin, `contracts.py sync` and
`quirin-audit views --sync`; the hand-edited cycle19 manifest and
`contracts.json` take every batch card's line. Also `docs/reports/INDEX.md`
(regenerate) and the row #44 and CMetrics-bullet lines of
`missing-contracts-queue.md`.

## Follow-ups

- `cmt_decode_opentelemetry_create` stays uncontracted until the vocabulary
  can state ownership moved into a caller-held container (or a caller-side
  model of the decoded list exists). The same holds for
  `flb_opentelemetry_metrics_json_to_cmt`, which fills the same list.
- `cmt_histogram_create` stays uncontracted while its `buckets` transfer is
  conditional. Upstream observation, not a custody fact: on the early NULL
  returns a caller-built `buckets` leaks unless the caller frees it, while on
  the later failures the caller must not free it; the two failure classes
  are indistinguishable to the caller (both return NULL).

## Gate

Every command through `private/toolchain/env.sh`, builds under
`scripts/gate_slot.py`; logs under the worktree's `private/mc44/` and
`private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| `scripts/gate_scope.py --base 10716d0c9` (scoped; tree of `e7d74b2f1`) | 0 | 17 steps passed; rust-suite 279 units, 3,540 passed, 0 failed, 10 ignored (8,540 s; includes `contract_views`, `neighbours`, `prod_contracts` and the qcore-verification binaries that read the cycle19 manifest); Python 861 tests OK; fmt and Clippy (root) 0; probes 0; provider packages built (6,428 s) and verified; provider workspace tests 190 passed, 0 failed, 1 ignored (18,559 s); provider fmt and Clippy 0 |
| `cargo test --manifest-path providers/Cargo.toml -p qcore-provider-cmetrics --locked --offline` | 0 | 1 passed |
| `providers/contracts.py sync` / `check` (after the pin) | 0 / 0 | |
| `quirin-audit views --check` | 0 | 66 multi-module functions, 70 relations |
| `quirin-audit pin --check` at `66910c10` / `046accf6` / `6d12f29c` | 1 / 1 / 1 | this card's 13 in force at each; 0 not in force crate-wide |
| `scripts/apply_amendments.py integration-amendments.json --check` | 0 | valid (would write `wave-48-part13.md`) |
| `scripts/check_report_hygiene.py` | 0 | |
| `scripts/build_docs_index.py` | 0 | `INDEX.md`, `README.md` regenerated |
| `gen_rule_docs.py`, `gen_lean_roots.py` | 0 | no file changed |

The scoped gate ran on the module commit's tree. The records commit after
it (report, queue rows, amendments, report index) changes no input of a
gate step other than the Python suite's report checks, run here
individually, so the gate was not rerun (batch brief).

No Rust code changed, so no Windows-target Clippy; no test fixture changed,
so no LLP64 scan. The fluent-bit-system route, opt-in current and pinned
routes were not run (batch brief). No Lean change.

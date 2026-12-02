# APPEND-REGION-MEMORY: a streaming region span walk

USER DECISION 2026-12-02: "yes, launch the streaming fix card after r118 and
register the split". Base main `0d4824989` (integrate/r118). Discharges
APPEND-REGION-MEMORY, registered by [CI-WHOLE-APPEND-MEMORY](../ci-whole-append-memory/README.md).

## Probe

At base, [`scripts/probe_span_census.rs`](scripts/probe_span_census.rs) was
appended for one run to `tests/unit/ledger_append_region.rs` and run alone
through `scripts/gate_slot.py` under `/usr/bin/time -v`
([census](probe-census.txt)). It peaked at 14.1 GiB holding one span at a
time. The finish reader's span `[44,60)` returns 140,032 chains summing
24.3 M operations (176 B each inline, before their heap), the prefix included
in every chain; the write span `[24,44)` returns 138,336 chains (15.7 M). The
entry span holds 463. The import is small: at most 256 nodes a cut and paths
of at most 223 operations. So the memory is the readers' materialised spans,
as registered. No span of the pinned or the four mutated appends reaches
`SPAN_LIMIT` (2^20); the largest is 140,032.

## Change

* `crates/qcore-c-gateway/src/typed_source_region.rs`:
  `RegionSummary::for_each_span(from, to, limit, visit)`. It does the same
  depth-first enumeration as `span`, with the same renaming, `start` and
  `ended`. It counts the limit exactly as `span` counts pushes and refuses the
  `limit + 1`-th chain with "region span limit exceeded" before `visit` sees
  it. An error from `visit` stops the walk. It holds one operation list,
  extended and cut back per depth (`SpanWalk`), so memory is about one path.
  `span` collects from the visitor and `expand` stays on `span`, so neither
  can drift from it. The old vector walk stays only under `#[cfg(test)]` as
  `span_by_vector`, as the equivalence reference.
* `tests/unit/ledger_append_region.rs`:
  * `whole_entry_rows`, `whole_write_rows` and `whole_finish_rows` fold each
    chain inside the visitor. They have the same order and checks, and since
    no span reaches the limit (Probe), the same first error. The row-for-row
    and mutation tests pass unchanged.
  * New test `the_span_visitor_is_the_vector_walk`: on every span `[from, to)`
    of `set_limits` (525 paths), `protect` (8) and the append's entry prefix
    (463), the visitor yields the vector walk's `SpanPath`s byte for byte, in
    order. At `limit = n - 1` both refuse with the same text, the visitor
    having seen exactly `n - 1` chains; at `limit = n` both succeed. A
    visitor error stops at the first chain.
  * The `WHOLE_APPEND` guard and its six uses are removed.
* `scripts/run_test_binaries.py`: the `qcore-c-gateway::lib::qcore_c_gateway`
  `EXCLUSIVE` entry is removed, with the memory sentence r118 added beside the
  table, since no other entry uses it. The script is byte-identical to its
  pre-r118 text. `timeout-minutes` in CI stays.

No other route calls `span` or `expand`. There is no change to what the
region import admits or refuses, and no rule, contract, profile or Lean
change. `QCore.TypedSourceRegion` names `expand` only as the abstract
enumeration, which is unchanged. No verdict can move, so no route was
measured ([PREDICTION](PREDICTION.md): none on every route).

## Memory

[`scripts/measure.sh`](scripts/measure.sh) runs each test alone
(`--exact --test-threads=1`), then the module at `--test-threads=4`. Each is
one `gate_slot.py audit` job under `/usr/bin/time -v`, all sequential; base
then tip, each from its own debug test binary
([digests](binaries.sha256)). The summary is in [memory.json](memory.json),
from [`scripts/table.py`](scripts/table.py). Every run exited 0.

| Test | Base peak | Base wall | Tip peak | Tip wall |
|---|---|---|---|---|
| `the_whole_append_reads_r88_gate_write_and_finish_rows_row_for_row` | 12.40 GiB | 64.1 s | 0.35 GiB | 27.9 s |
| `a_mutated_whole_append_reads_other_rows` | 13.46 GiB | 109.5 s | 0.37 GiB | 59.6 s |
| `the_node_budget_is_exact` | 0.35 GiB | 26.4 s | 0.35 GiB | 26.3 s |
| `the_verbatim_append_stops_only_at_its_indeterminate_out_parameters` | 0.18 GiB | 9.6 s | 0.18 GiB | 9.7 s |
| `region_expansion_is_the_explicit_enumeration` | 0.09 GiB | 4.6 s | 0.09 GiB | 4.6 s |
| `probe_route_t_refuses_the_whole_append_at_base_in_order` | 0.12 GiB | 1.4 s | 0.13 GiB | 1.4 s |
| `the_region_figures_are_the_lean_ones` | 0.03 GiB | 0.0 s | 0.03 GiB | 0.0 s |
| `the_span_visitor_is_the_vector_walk` (new) | n/a | n/a | 0.11 GiB | 5.3 s |
| module, `--test-threads=4` | 13.46 GiB (7 tests, guarded) | 214.6 s | 0.90 GiB (8 tests, unguarded) | 60.7 s |

The target is met: under 2 GiB a test, and every append test at four threads
together under 4 GiB. So the guard and the `EXCLUSIVE` entry are removed.

## Gate

Scoped card gate on `5be30234c`: `sh private/toolchain/env.sh python3
scripts/gate_scope.py --base 0d4824989 --out private/gate`, exit 0, 7 steps
(raw record `private/gate/gate.json`, kept out of the tree). Results: fmt and
Clippy exit 0; Rust suite 731 units / 777 summaries, 10,734 passed, 0 failed,
25 ignored; both reevaluation examples exit 0; Python 844 tests. The gateway
library unit ran in the parallel phase (`exclusive: false`, 149 s). Lean and
the provider gate were not selected, since nothing under `proof/` or
`providers/` changed. The pinned routes (`quirin-audit measure --declared`)
cannot run on this host, and no route measurement is owed (Change).
Windows-target Clippy (`cargo clippy --workspace --all-targets --target
x86_64-pc-windows-msvc --keep-going -- -D warnings`, `CARGO_TARGET_DIR`
under `private/`, through `gate_slot.py build`) exits 0 with no warnings. The
LLP64 fixture scan over the changed tests exits 0: no C fixture changed.
`check_report_hygiene.py` passes, and `apply_amendments.py --check
--profiles-base 0d4824989` exits 0.

## Follow-ups

* APPEND-REGION-MEMORY: retired.
* PINNED-PRODUCTION-TEST-GROUP stays open. Its text is amended with the costs
  measured here.

# CI: whole-append tests within a runner's memory (integrate/r118)

USER DECISION 2026-12-02: "Still failing on GHA", "land r118 and r119, clean
up", "yes, launch the streaming fix card after r118 and register the split".
Base main `195a99f70`.

## Cause

GitHub CI cancelled the `rust` job ("The operation was canceled.") from
integrate/r109 on: the gateway library tests were SIGKILLed and the runner shut
down. Each whole-append region test peaks at 13-14 GB resident:

| Test | Peak RSS | Time alone |
|---|---|---|
| `the_whole_append_reads_r88_gate_write_and_finish_rows_row_for_row` | 13.0 GB | 69 s |
| `a_mutated_whole_append_reads_other_rows` | 14.1 GB | 114 s |
| `region_expansion_is_the_explicit_enumeration` (control) | 0.1 GB | 5 s |

libtest ran two at once, or one beside another unit, on a 16 GB runner; this
host has more memory, so every landing gate passed. The `indirect-census`
feature is not involved (with it the seven `append_region` tests take the same
115 s).

The memory is the readers': `RegionSummary::span` materializes every chain of a
span (up to `SPAN_LIMIT = 1 << 20`), each with its own copy of the whole
operation list, and `whole_entry_rows`/`whole_write_rows`/`whole_finish_rows`
fold them to a handful of rows. The import's own graph (at most 256 nodes a
cut, prefixes of at most 223 operations) is small.

## Change

* `crates/qcore-c-gateway/tests/unit/ledger_append_region.rs`: a process-wide
  `WHOLE_APPEND` guard held for the whole body of every test that imports the
  append. At four test threads the binary peaks at 14.1 GB (one import), and
  the seven tests pass (214 s).
* `scripts/run_test_binaries.py`: `qcore-c-gateway::lib::qcore_c_gateway` joins
  `EXCLUSIVE` on memory grounds, now stated beside the table.
* `.github/workflows/ci.yml`: `timeout-minutes` on every job without one
  (`rust-lint` 60, `rust` 180, `providers` 120, `windows` 180, `macos` 120),
  well under GitHub's 360-minute default.

No analyser, rule, contract or Lean change; no verdict can move.

## Follow-ups

* APPEND-REGION-MEMORY (registered): stream the span walk so the readers fold
  each chain as it is produced, then remove the guard and the `EXCLUSIVE`
  entry. Launched as a card after this landing.
* PINNED-PRODUCTION-TEST-GROUP (registered): move the tests that run pinned
  production text into their own test group and CI step.

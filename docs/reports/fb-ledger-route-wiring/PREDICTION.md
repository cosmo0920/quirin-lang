# FB-LEDGER-ROUTE-WIRING: prediction

Frozen before any semantic change or tip measurement. Base `0da0e95c9`
(integrate/r101) with r102 (`dcc3dbd8d`, FB-MBL path budget) and r103
(`84780ab6a`, FB-LEDGER-LOOP-SITES) merged on the card branch.

## Probe (at the merged base `305bc1c14`)

* **How routes select properties today.** Every non-custody property is an
  opt-in environment variable naming its output, read by the route's unit
  projection and written once in the route's `finish`:
  `QCORE_BOUNDS_PROPERTY` (rule 11s), `QCORE_NULL_PROPERTY`,
  `QCORE_LOOP_MEASURE_PROPERTY` (rule 44, with rule 48's
  `QCORE_LIST_FINITENESS_PREMISES`), `QCORE_OUTER_PROJECTION` (rule 31).
  Unset, nothing runs and every artifact is byte-identical
  (`crates/qcore-audit/src/projection.rs`, `report.rs`; `current.rs`,
  `no_build.rs` and `pinned_route.rs` call the writers).
* **No route reaches rule 92.** Outside `qcore-c-gateway`'s own
  `ledger_transition.rs`, `ledger_loop.rs` and their unit tests, no crate,
  script or contract names `ledger_transition`, `ledger_loop`,
  `check_ledger_*` or `import_ledger_*` (`rg` over `crates/`, `scripts/`,
  `contract/`, `providers/`). The `mem_buf_limit` readings
  (`protect_rows`, `resume_rows`, the protect and resume vectors) exist only
  in the unit-test module `ledger_transition::tests::mem_buf_limit`.
* **Partial wiring or staleness.** None found. STATUS's row "Loop measures,
  list-length bounds and ledger transitions" says rule 92 is a reading "which
  no route reports yet", true at this base. The matrix entry's discharge
  ("a declared ledger list (field, type maximum, pairing) and a route that
  runs rule 92 over the declared sites and reports each reading beside,
  never inside, custody verdicts, with an identity run showing no custody row
  moves") is current.
* **Direct ledger writes in the pinned source.** `rg` over `src/`,
  `plugins/` and `include/` of Fluent Bit 046accf6 finds exactly four
  functions writing `fs_chunks_size` or `fs_backlog_chunks_size`:
  `flb_input_chunk_output_size_subtract`, `input_chunk_output_size_add`
  (`flb_input_chunk.c:66-92`), `sb_remove_chunk_from_segregated_backlog`
  (`sb.c:213-246`) and `sb_append_chunk_to_segregated_backlog`
  (`sb.c:259-290`).

## What can move

The planned change is a new opt-in property, selected by its own
environment variable and written to its own JSON-lines file after the
route's `finish`; it reads no custody, null or bounds result and writes
none. So no existing row of any measured route can move, with the property
on or off.

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
route slice
none
```

* opt-in current (`--monkey-linked`), base against tip with the ledger
  property off and on: no custody, null or bounds row moves.
* fluent-bit-system, the same.
* Pinned routes (`quirin-audit measure --declared`) cannot run on this host.

## Predicted ledger rows (new output only)

Six declared sites, one row each, on both routes (each site's file is in
both selections; the getter bodies come from the compile database):

* `flb_input_chunk_output_size_subtract`, `input_chunk_output_size_add`:
  Safe (premise-conditioned), as r96's fixtures read them.
* `sb_remove_chunk_from_segregated_backlog`: Safe, r103's six leaving paths.
* `sb_append_chunk_to_segregated_backlog`: likely Unknown. Its real
  `flb_errno()` expands to an `errno` read through a call, which r96's
  fixture replaced by `0`; the exact refusal is reported.
* `flb_input_chunk_protect`: Safe if the real unit's paths give
  `protect_vectors` as the verbatim fixture does; otherwise Unknown with the
  refusal.
* `flb_input_chunk_set_limits` (budget 525): Safe if the real unit gives
  `resume_vectors`; otherwise Unknown.

Any difference between the real units and the verbatim fixtures (record
fields, flags, includes) shows up as an exact refusal, never as Safe.

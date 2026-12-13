# FQ-10: progress inside the sync pre-pass (AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS)

Card **FQ-10** (Batch C, base `bfdd25118`, implementation commit `3ecd05d14`).
Discharges `AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS` (recorded by
`AUDIT-WALL-TIME-MEASURE`, triaged by FT-4 row 22, effort S, area tooling).
Tooling only: no gateway rule, contract, lock, verdict or Lean module changes.

## Increment paragraph

**FQ-10-AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS** (Batch C, base `bfdd25118`,
discharges `AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS`; tooling, no rule or Lean
change; [report](../../reports/fq-10-audit-slot-stall-stops-cpu-bound-prepass/README.md)).
The 10p/10q sync pre-pass ran for hours with no I/O and no progress line, so
`scripts/gate_slot.py`'s 2 h audit stall deadline stopped a working opt-in
`current` run (AUDIT-WALL-TIME-MEASURE: exit 124 at 2 h 10 min). The censuses now
report progress: `qcore_c_gateway::census_progress` is a process-wide note sink
(none installed: no note text is built), the 10q census notes each stage, each
finished C5 test root (`k/n`, name, seconds) and each spawned entry, the
thread-entry census its begin, files read and end, and the pre-pass each
census's begin and end. `route_progress` installs the sink when progress is on
and gains a progress file: `QCORE_AUDIT_PROGRESS_FILE` names a file every
progress event rewrites, with or without the standard-error lines.
`gate_slot.py` exports the file it watches as that variable (`--progress-file`,
else an inherited one, else under a stall timeout `<receipt>.progress`,
removed afterwards), so an audit slot run of `quirin-audit` reports progress
through the pre-pass without `QCORE_AUDIT_PROGRESS`. A command that never
writes the file leaves it absent, which is never progress, so the stall rule is
unchanged for every other job. No verdict, lock or report byte moves; controls
in `crates/quirin-source-analysis/tests/census_progress.rs`,
`crates/qcore-audit/tests/route_progress_file.rs` and
`scripts/tests/test_gate_slot_starvation.py`.

## Check before building

`git log --oneline bfdd25118 --grep AUDIT-SLOT-STALL` finds nothing; the entry
is still in `named_followups` with the text the triage quotes. Its alternative
retirement path, `SYNC-PREPASS-WALL-TIME`, is still open: its callee memo was
reverted from integrate/r126 (`5c22e5461`) and the pre-pass is still long on
the full database. On the base, `route_progress` printed only the sync
pre-pass's `begin` and `end` (`current_route.rs`), and `gate_slot.py`'s monitor
watched `--progress-file` only when the caller gave one, so the finding stood.

## What changed, file by file

- `crates/qcore-c-gateway/src/census_progress.rs` (new): `install(fn(&str))`
  (first sink wins), `installed()`, `note(impl FnOnce() -> String)`; the
  closure runs only when a sink is installed.
- `crates/qcore-c-gateway/src/lib.rs`: declares the module.
- `crates/qcore-c-gateway/src/condvar_census.rs` (`read_program_lifecycle`):
  notes at begin, after the thread-entry program, after the scan, after the
  call graph, after the statement trees, at C5 begin (roots, workers), at
  each C5 root's end (`C5 root done k/n NAME in Xs`, an atomic counter shared
  by the root workers, timed only when a sink is installed), at each spawned
  entry's end, after entries and lifecycle, and at the end. Nothing the
  reading computes is touched.
- `crates/qcore-c-gateway/src/thread_entry_census.rs`
  (`read_program_premised`, both censuses' reader): notes at begin, after the
  per-file read, and at the end.
- `crates/qcore-audit/src/route_progress.rs`: `FILE_VARIABLE`
  (`QCORE_AUDIT_PROGRESS_FILE`); `enable_if` now reads both variables and
  calls the new `enable_with(stderr, file)`; standard-error lines and the file
  are separate sinks (`enabled()` is either); every event rewrites the file
  with its line; `note(text)` for a stage outside a `Phase`'s units; the
  census sink is installed whenever progress is on.
- `crates/qcore-audit/src/sync_prepass.rs`: notes the file count and each
  census's begin and end.
- `scripts/gate_slot.py`: `PROGRESS_FILE_ENV`, `pick_progress_file`; the
  receipt's `limits.progress_file_from` says `flag`, `environment`, `default`
  or `null`; the default file is unlinked before the run (a reused receipt
  path) and after it. Module docstring and `--progress-file` help updated.
- `docs/agents/validation.md` (Gate slots, Deadlines): the progress file's
  sources, its export and what `quirin-audit` writes to it.
- Tests: `crates/quirin-source-analysis/tests/census_progress.rs`,
  `crates/qcore-audit/tests/route_progress_file.rs`, four tests in
  `scripts/tests/test_gate_slot_starvation.py` (`Deadlines`).

No change moves a verdict: the notes and the file are evidence of progress
only and nothing reads them back. The changes under `crates/*/src` add
progress calls and are otherwise behaviour-preserving.

## Controls

- `census_progress.rs`, one test in its own binary (the sink is process-wide):
  with no sink, a 10q census of a one-root fixture records no note (negative
  control); with a sink it records the begin, `thread-entry census: read`,
  `C5 begin, 1 test root(s)`, `C5 root done 1/1 test_one`, the entries stage
  and the end, and its `site_decisions()` equal the no-sink run's.
- `route_progress_file.rs`, one test in its own binary: `enable_with(false,
  None)` leaves progress off, writes no file and installs no sink (negative
  control); `enable_with(false, Some(file))` turns progress on with no
  standard-error lines, installs the sink, and both a route note and a census
  note rewrite the file with their line.
- `test_gate_slot_starvation.py`, synthetic Python children only: under a
  stall timeout the child sees `<receipt>.progress`, the monitor watches it and
  it is gone afterwards; `--progress-file` is exported and kept;
  an inherited `QCORE_AUDIT_PROGRESS_FILE` is adopted (`environment`); the
  `lean` class (no stall timeout) exports none. The existing stall test, a
  spinning tree that never writes the exported default file, is still
  stopped (negative control: an absent file is never progress).

## Measurement

MEASUREMENT_PENDING

## What stays open

- `SYNC-PREPASS-WALL-TIME` (unchanged): the pre-pass is still long; this card
  makes it observable, not short.
- A single C5 root, one file of the thread-entry read, or the statement-tree
  stage that ran longer than the stall timeout would still show no event in
  that window; MEASUREMENT_GAP

## Findings

- None outside scope.

## Files likely to conflict

`scripts/gate_slot.py`, `scripts/tests/test_gate_slot_starvation.py` (other
gate-slot cards), `crates/qcore-c-gateway/src/condvar_census.rs` and
`crates/qcore-c-gateway/src/thread_entry_census.rs` (`SYNC-PREPASS-WALL-TIME`
work), `docs/agents/validation.md` (Gate slots).

## Gate

GATE_TABLE

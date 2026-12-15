# FQ-40: CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED

Base `004c14071`; branch `card/fq-40-checkpoint-phase-one-report-published`.

## Increment

**FQ-40 (2026-12-15).** In checkpoint mode `checkpoint_run::run` composed every
phase straight into the published paths, so when phase one refuted a declaration
and phase two then erred (a changed checkout HEAD, an IO or compose refusal) the
route exited nonzero with phase one's report in place: a report in which callers
of the refuted declaration are not held and may read `Safe`. Each phase now
composes its outputs (the report and its sidecars, the Unknown sidecars, the
bounds rows and `checkpoint-run.json`) into a `.<name>.checkpoint-staging`
directory beside each published path, on the same file system.
`checkpoint_run::two_phases` publishes phase one only when it refutes nothing.
Otherwise phase one's staging is discarded and phase two runs and is published.
A phase that errs drops its staging and publishes nothing. Unit tests force a
phase-two error and assert that no report, sidecar or binding file exists.
Lean: `QCore.CheckpointPublication` (6 audited theorems). No verdict, lock or
pinned expectation moved.

## Check before building

`git log --oneline 004c14071 --grep CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`
returned nothing. At the base, `current_route.rs:746-760` still called
`checkpoint_run::run` twice, and each call composed into
`route.diagnostic_report` (`checkpoint_run.rs:273-282`). The follow-up was
open and its text was accurate.

## What changed

- `crates/qcore-audit/src/checkpoint_run.rs`:
  - `run` returns a `PhaseOutcome` (gateway failures, custody and bounds
    refutations, and the `Staged` outputs). It composes into staging paths
    that `Staging` makes: a file output `P` is staged as
    `<dir>/.<name>.checkpoint-staging/<name>`, so `with_extension` sidecars
    land beside it; a directory output is staged as that directory. A
    staging directory left by an interrupted run is removed first.
  - `two_phases` is the route's phase logic, extracted from
    `current_route.rs`.
  - `Staged::publish` renames every staged entry into place. Outputs move in
    the reverse of their staging order, so the report moves last, and each
    output's sidecars move before the output itself. Dropping an unpublished
    `Staged` or `Staging` removes its staging directories.
- `crates/qcore-audit/src/compose.rs`: `compose_to` takes the bounds rows'
  path explicitly. `compose` reads `QCORE_BOUNDS_PROPERTY` and calls it, so
  `checkpoint compose` and its other callers are unchanged.
- `crates/qcore-audit/src/current_route.rs`: the checkpoint branch calls
  `two_phases` with a closure that installs the empty tables for phase one,
  or phase one's tables for phase two, and runs `checkpoint_run::run`.
- `proof/QCore/CheckpointPublication.lean`, `proof/AuditCheckpointPublication.lean`:
  the new model and its audit. `proof/QCore.lean` was regenerated.
- `docs/agents/rules/10g.md` (and the generated `docs/agents/gateway.md`):
  the rule now states that only the last phase is published.
- `docs/development/audit-checkpoints.md`: documents staged publication.

This is a behaviour change under `crates/*/src`. A successful run still
publishes the same bytes: `checkpoint_cli.rs`'s two-phase bounds test compares
the published second phase byte for byte with the whole run. Only the failure
path changes.

## Theorems (`QCore.CheckpointPublication`)

| Theorem | What it states |
|---|---|
| `phase_one_published_on_error` | Under the earlier route, a refuting phase one followed by a failing phase two left phase one's composition published (the defect). |
| `a_failing_first_phase_publishes_nothing` | If phase one errs, nothing is published. |
| `a_failing_second_phase_publishes_nothing` | If phase one refutes and phase two errs, nothing is published. |
| `a_refuting_first_phase_publishes_the_second` | If phase one refutes, the publication is phase two's composition, or nothing. |
| `a_quiet_first_phase_is_published` | If phase one refutes nothing, it is published. |
| `the_published_composition_is_the_last_phases` | Any published composition is either a quiet phase one or the phase two that followed a refuting phase one. |

The audit axioms are `propext` only. Rust and the Lean model correspond by
review, not by proof (constraint 28).

## Rust binding and controls

Unit tests in `checkpoint_run.rs` drive the real `two_phases`, `Staging` and
`Staged` against real directories:

- `a_failing_second_phase_publishes_no_report` (the follow-up's required
  test): phase one stages a report, a sidecar and a binding file, and refutes
  `pick`. Phase two runs under that table, stages its own outputs, and errs.
  The test asserts the error, that no report, sidecar or binding file exists,
  and that no staging directory remains.
- `a_succeeding_second_phase_publishes_its_own_report` (positive control):
  only phase two's bytes are published.
- `a_single_phase_publishes_and_a_failing_one_does_not`: a quiet phase one is
  published and no second phase runs; a failing phase one leaves an empty
  directory.
- `a_leftover_staging_directory_is_replaced`: a stale staging directory is
  removed, not published, and an earlier run's report is overwritten.

End to end, `tests/checkpoint_cli.rs` (9 tests, Clang present, none skipped)
covers the success path, including
`a_stale_bounds_checkpoint_recomputes_on_environment_or_refutation_change`.
That test runs a real two-phase run and compares its bounds rows and
`.contracts.json` byte for byte with the whole run.

No end-to-end fixture forces a phase-two error, because none can be made
deterministic. Both phases seal to the same `.qo` paths
(`CHECKPOINT-TWO-PHASE-RESUME-NEVER-REUSES`), so phase one cannot be made to
reuse while phase two recomputes, and every IO fault that phase two could hit
is hit by phase one first.

## What stays open

- On an error, a report left at the published path by an *earlier,
  successful* invocation is not removed. The whole-run route behaves the same
  way, since it writes nothing on error. That report is a complete, earlier
  result, not a partial one.
- If a rename fails partway through `Staged::publish`, the outputs already
  moved stay in place. The report is renamed last, so this phase's report
  never appears beside missing sidecars. The error is returned and the run
  exits nonzero. This is not registered as a follow-up, because a rename
  within one directory failing after the staging directory was written is an
  environment fault the route reports.

## Findings

None outside scope.

## Files likely to conflict

`crates/qcore-audit/src/checkpoint_run.rs`,
`crates/qcore-audit/src/current_route.rs` (the checkpoint branch),
`crates/qcore-audit/src/compose.rs`, `docs/agents/rules/10g.md`, and the
generated `docs/agents/gateway.md`, `proof/QCore.lean` and
`docs/reports/INDEX.md` (rerun their generators).

## Gate

Targeted checks before the gate (logs under the worktree's `private/gate-fq40/`):

| Command | Exit | Counts |
|---|---|---|
| `cargo test -p qcore-audit --lib checkpoint_run` | 0 | 5 passed |
| `cargo test -p qcore-audit --test checkpoint_cli --test dump_checkpoint_cli --test library_version_hold_routes --test contract_dependencies_report --test member_prepass_routes --test loop_measure_selection --test rule_switch_entry_points` | 0 | 9+2+8+13+6+3+4 passed |
| `gate_lean.py --module QCore.CheckpointPublication --audit AuditCheckpointPublication.lean` | 0 | 1 build, 1 audit |
| `cargo fmt --all -- --check` | 0 | |
| `cargo clippy -p qcore-audit --all-targets -- -D warnings` | 0 | |
| `cargo clippy -p qcore-audit --all-targets --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |

Scoped gate: `sh private/toolchain/env.sh python3 scripts/gate_scope.py --base
004c14071 --out <worktree>/private/gate` at `694a3b5a6`, never with `--full`
or `--landing`. Logs are in the worktree's `private/gate/`.

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | |
| fmt | 0 | |
| clippy, clippy-qcore-verification, clippy-quirin-audit-plugin-measure | 0 | |
| python | 0 | 933 tests OK |
| lean (whole `check_lean_audits.py`, a proof root changed) | 0 | 664 Lean audits passed |
| rust-suite | not run | stopped by the card after 1 h 04 min in the shared audit queue without starting, as the brief directs; the supervisor runs it on the merged tip |
| post-suite probes | not run | follow the rust-suite |

The scoped gate is therefore incomplete. The tests most directly affected
were run above (the `qcore-audit` lib tests for `checkpoint_run` and seven
integration targets) and all passed.

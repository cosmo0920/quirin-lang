# FQ-47: REFUTED-TABLE-FIXPOINT-UNCHECKED

Base `24d4db098`; branch `card/fq-47-refuted-table-fixpoint-unchecked`; implementation commit `f6409cc57`.

## Increment

**FQ-47 (2026-12-15).** Rule 10g's second phase publishes its own rows, and
those rows carry their own refutations. Nothing checked that they stayed inside
the table the phase applied; the premise "a held call can only make a
refutation undecided, never create one" was stated, not checked. If it failed,
a declaration refuted only in phase two would have kept serving its callers,
possibly as `Safe`. `refuted_contracts::settled` now refuses a completed
published phase whose rows refute a declaration, by name, outside the applied
table. `run_two_phases_with_bounds` returns `Result` and checks every phase
two it runs, including a phase two run for the bounds table alone (which
applies the empty custody table). Every driver propagates the refusal: the
whole-run, per-library and no-build routes and both configured routes in
`lib.rs`. The checkpointed route checks its phase two's composed table too.
The card takes the refusal branch of the discharge, not bounded iteration, so
the run publishes nothing as settled. Lean: `QCore.RefutedContractWithdrawal`
gains `publication` and 5 audited theorems. No verdict, lock or pinned
expectation moved.

## Check before building

`git log --oneline 24d4db098 --grep REFUTED-TABLE-FIXPOINT-UNCHECKED` returned
only the base commit (the matrix carrying the open entry), with no discharge.
At the base, `run_two_phases_with_bounds` returned phase two's results with no
check, the checkpoint branch of `current_route.rs` discarded phase two's table
(`.map(|(failed, _, _)| failed)`), and `RowTally::published` stated the subset
premise in a comment. The follow-up was open and accurate. Its line numbers
were stale.

## What changed

- `crates/qcore-audit/src/refuted_contracts.rs`:
  - `outside_the_table` lists the published declarations the applied table
    lacks.
  - `settled` refuses when that list is not empty, naming the declarations.
  - `run_two_phases` and `run_two_phases_with_bounds` return
    `Result<TwoPhases, String>` and call `settled(&applied,
    &table_of(&phase_two_results))` after a completed phase two. A phase
    stopped at an error is returned unchecked, so the unit's own error is
    what the caller reports.
  - Module docs and `RowTally::published` docs now describe the check.
  - Five new tests; the existing tests are adapted to the `Result`.
- `crates/qcore-audit/src/lib.rs`, `current_route.rs`, `no_build.rs`: each of
  the five driver calls ends in `?`. These are behaviour-preserving whenever
  the premise holds.
- `crates/qcore-audit/src/current_route.rs`, checkpoint branch: keeps phase
  two's composed custody table and calls `refuted_contracts::settled(&found,
  &published)?`.
- `proof/QCore/RefutedContractWithdrawal.lean`,
  `proof/AuditRefutedContractWithdrawal.lean`: the new section and its audit
  lines.
- `docs/agents/rules/10g.md` and the generated `docs/agents/gateway.md`: the
  premise "a held call never creates a refutation" is now checked on every
  run, not stated as an assumption.

## Theorems (`QCore.RefutedContractWithdrawal`)

- `publication applied published` is `settled` when every published name is
  in `applied`, else `refused`. This is the model of `settled`.
- `publication_settled_iff`: settled exactly when published is a subset of
  applied.
- `a_refutation_outside_the_table_refuses`: fail-closed. One published name
  outside the table refuses the run.
- `a_settled_publication_holds_every_published_refutation`: under a settled
  publication, a caller of any published refuted declaration has rank at
  least `Unknown`. It is never `Safe` or `Pending`.
- `a_phase_refuting_less_is_settled`: a phase two that refutes less than it
  applied is accepted. Over-holding only adds Unknowns.
- `an_unsettled_phase_would_have_certified_its_caller` (non-vacuity): the
  caller is `Safe` under the empty table; `publication [] [7]` and
  `publication [8] [8, 7]` refuse; `publication [7] [7]` and
  `publication [7, 8] []` settle.

## Rust binding and controls

The binding is `refuted_contracts::settled`, as `publication`, by the module's
existing pattern of Rust tests (no decision vectors). Its tests mirror the
non-vacuity rows:

- `a_published_refutation_outside_the_applied_table_refuses_the_run`
  (negative): phase two under {f} also refutes `g`, and the run is refused,
  naming `g`.
- `a_settled_phase_two_publishes_and_a_dropped_refutation_is_settled`
  (positive): phase two re-refutes `f`, or refutes nothing, and is
  published.
- `a_stopped_phase_two_keeps_its_own_error`: the unit error passes through,
  unchecked.
- `the_check_is_by_name`: a further clause of a held name is settled; an
  empty applied table with a published refutation refuses. That is the
  bounds-only phase two case.

The bounds-only driver path is not exercised end to end in a unit test. Doing
so would install a global bounds environment (`apply_refutation_table`) shared
with other tests. The check is the same call on that path.

## What stays open

- **`BOUNDS-REFUTED-TABLE-FIXPOINT-UNCHECKED`** (registered): the analogous
  check for the bounds table (rule 14h). A bounds declaration refuted only in
  phase two, outside the bounds table phase two applied, is not checked. It
  was left out of scope because whether phase two can legitimately report
  bounds refutations outside the applied set has not been measured.
- Bounded iteration instead of refusal was not implemented. Refusal satisfies
  the discharge, and no corpus run has been observed to trip it.

## Findings and composition with FQ-40

- At this base, the checkpoint route's phase two has already composed and
  written its outputs when `settled` runs. The refusal makes the run exit
  nonzero, but the files stay on disk. FQ-40
  (`card/fq-40-checkpoint-phase-one-report-published`, not on main) stages
  each phase, which fixes that. **Merge resolution:** take FQ-40's
  `checkpoint_run::two_phases` branch in `current_route.rs`. In
  `two_phases`, before `second.staged.publish()?`, insert
  `crate::refuted_contracts::settled(&refutations, &second.refutations)?;`.
  A refused phase two then drops its staging and publishes nothing.

## Integration fix (FQ11)

Merged onto FQ-40 as the resolution above states. `current_route.rs` keeps
FQ-40's `checkpoint_run::two_phases` checkpoint branch. In `two_phases`,
`crate::refuted_contracts::settled(&refutations, &second.refutations)?` runs
just before `second.staged.publish()?`, so a refused phase two drops its
staging and publishes nothing. Test
`checkpoint_run::tests::an_unsettled_second_phase_publishes_no_report` (modelled
on FQ-40's `a_failing_second_phase_publishes_no_report`): phase one refutes
`f`, phase two applies `{f}` and refutes `g`; the run is refused naming `g`,
and no report, sidecar, binding directory or staging directory remains. Rule
10g keeps FQ-40's publication amendment, then FQ-47's settled-or-refused
amendment.

## Files likely to conflict

`crates/qcore-audit/src/current_route.rs`, checkpoint branch (FQ-40);
`docs/agents/rules/10g.md` and `docs/agents/gateway.md` (FQ-40 also edits
10g; rerun `gen_rule_docs.py`); `docs/reports/INDEX.md` (generated).

## Gate

| Step | Command | Exit | Counts / log |
|---|---|---|---|
| Lean, targeted | `gate_slot.py lean -- gate_lean.py --module QCore.RefutedContractWithdrawal --module QCore.BoundsTransport --audit AuditRefutedContractWithdrawal.lean --audit AuditBoundsTransport.lean` | 0 | 2 targets built, 2 audits passed; `private/fq47/lean.log` |
| Rust, targeted | `gate_slot.py build -- cargo test -p qcore-audit --lib refuted_contracts` | 0 | 9 passed, 0 failed; `private/fq47/unit.log` |
| fmt | `cargo fmt --all -- --check` (after `cargo fmt`) | 0 | — |
| Clippy | `cargo clippy -p qcore-audit --all-targets -- -D warnings` | 0 | `private/fq47/clippy.log` |
| Clippy, Windows target | same with `--target x86_64-pc-windows-msvc` | 0 | `private/fq47/clippy-windows.log` |
| Scoped card gate | `env.sh python3 scripts/gate_scope.py --base 24d4db098 --out private/gate` on `4c91d4d3e` | 0 | 10 steps passed: submodules, fmt, clippy (root, qcore-verification, quirin-audit-plugin-measure), Lean (2 modules, 2 audits), Python (933 tests OK), Rust suite (239 units, 242 summaries; 2897 passed, 0 failed, 9 ignored), both reevaluation probes; `private/gate/`, `private/fq47/gate.log` |

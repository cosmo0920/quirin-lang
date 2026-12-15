# FQ-50 (`CT07-F02-PREMISE-PIN-IS-ERROR-BLIND`): the CT07 leg pins the lease refusal, not `is_err()`

Card **FQ-50** (`CT07-F02-PREMISE-PIN-IS-ERROR-BLIND`, base `24d4db098`,
measured tip `c82867b02`). Source follow-up: STABILITY-REEVAL-4
([report](../stability-reeval-4/README.md)); triaged by
[FT-1](../ft-1-followup-triage/README.md) (`S`, `proof`, no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

`git log --oneline 24d4db098 --grep CT07-F02-PREMISE-PIN-IS-ERROR-BLIND`
returns only `dd95f7d14`, the STABILITY-REEVAL-4 commit that registered the
entry. At the base, the last assertion of
`compiler/tests/ct07_proof_leg.rs::ct07_artifact_is_the_lean_proved_disjoint_halves_shape`
was still `AdmittedCausalOrder::derive(&artifact.observation).is_err()`. The
follow-up was open as stated.

## What changed

- `compiler/tests/ct07_proof_leg.rs` is the only code change. It imports
  `ReferenceTraceError` and `TraceDeriveError`, and the premise pin now does
  three things:
  1. It finds the first event outside the F02 alphabet by its shape. These
     are the `TaskEvent` constructors that `reference_trace` refuses: lease
     open and return, byte write and read, and the three typed-buffer events.
     The pin asserts that this event is the run's first `BufferLeased`. This
     is the Rust instance of constraint 15n's `refusal_is_the_first`: no
     earlier event refuses, so a refusal at this event belongs to the lease.
  2. It asserts that this lease is at index 2, after the allocation and the
     first spawn. The sibling `trace_alphabet_lease_boundary.rs` pins the
     flagship the same way. The index is read from the observation, never
     from the refusal.
  3. It asserts `derive` returns exactly
     `Err(TraceDeriveError::Unsupported(ReferenceTraceError::UnsupportedObservedEvent { index: 2 }))`.
     This is the instance of `refusal_points_at_a_refused_event`. It rules out
     derive's `UnknownChild` pre-check, any relation `Violation`, an
     `UnsupportedOutcome`, and a refusal at any other index.

  The failure message still names `CT07-PROOF-LEG-PATTERN-UNAVAILABLE`.
- Nothing changed under `crates/*/src`, `compiler/src` or `proof/`. No Lean
  theorem was added: the two facts used are 15n's existing, audited theorems
  in `QCore.TaskTraceLeaseBoundary`.

## Measured refusal and non-vacuity

The actual refusal **is** the lease. The unmutated run gives
`derive = Err(Unsupported(UnsupportedObservedEvent { index: 2 }))`, and the
leg's five tests pass.

To check the new pin, a temporary mutation of the observation was inserted
just before the pin. It was selected by an environment variable, run, and
then reverted with `git checkout`. It was **never committed**.

| Mutation | `derive` | Old `is_err()` | New pin |
|---|---|---|---|
| none | `Err(Unsupported(UnsupportedObservedEvent { index: 2 }))` | green | green |
| a child task's `parent` set to `Some(9999)` | `Err(Violation(UnknownChild { child: 1 }))` | **green** | **red**: the `derive` equality fails (left `Violation(UnknownChild { child: 1 })`, right `Unsupported(... index: 2)`) |
| a `BufferByteRead` inserted at index 1 | `Err(Unsupported(UnsupportedObservedEvent { index: 1 }))` | **green** | **red**: first refusing event 1 is not the first lease, now at 3 |

Both mutants are the case the follow-up describes: an unrelated refusal stands
in for the premise and still passes `is_err()`. Both now fail the pin. Log:
`private/logs/ct07-mutation.log` (worktree-private).

## Verdict movement

None. The change only adds test assertions: no lock, vector, digest or
expected outcome moved.

## What stays open

`CT07-PROOF-LEG-F02-PREMISE-PIN` stays open unchanged. It is the deliberate
record that a card growing the F02 alphabet removes this assertion in the
same change. Its text still applies: it names "derive returns Err", which is
now pinned more tightly, not removed.

## Findings

None beyond the discharge. The premise held as recorded.

## Files likely to conflict

`compiler/tests/ct07_proof_leg.rs` (one hunk at the end of
`ct07_artifact_is_the_lean_proved_disjoint_halves_shape`, plus the import),
and the generated `docs/reports/INDEX.md`.

## Gates

| Command | Exit | Notes |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | after `cargo fmt --all` reflowed the import |
| `gate_slot.py short -- cargo test -p qcore-compiler --test ct07_proof_leg` | 0 | 5 passed; log `private/logs/ct07-green.log` |
| temporary mutation run (3 variants, reverted) | as tabled | log `private/logs/ct07-mutation.log` |
| `apply_amendments.py integration-amendments.json --check` | 0 | retires `CT07-F02-PREMISE-PIN-IS-ERROR-BLIND` |
| Windows-target `cargo clippy -p qcore-compiler --test ct07_proof_leg --target x86_64-pc-windows-msvc -- -D warnings` | 0 | log `private/logs/win-clippy.log` |
| scoped gate `gate_scope.py --base 24d4db098` on `a8964701e` | 0 | 6 steps passed. The steps were submodules, fmt, clippy (qcore-audit and qcore-compiler test targets) and Python (933 tests OK). The Rust suite ran 4 targets, 20 passed and 0 failed: `ct07_proof_leg` 5, `proof_leg_digests` 3, `ct_corpus` 8, `rule_switch_entry_points` 4. Lean was not planned, because `proof/` is unchanged. Logs: `private/gate/`. |

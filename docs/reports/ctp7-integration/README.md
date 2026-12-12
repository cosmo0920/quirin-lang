# CTP7-INTEGRATION: integration decisions for the CT15 join-failure transition

This page records what the integrator checked while assembling
`integrate/ctp7`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [CTP-7](../ctp-7-join-failure-transition/README.md) | the reference executor gains a non-returning join failure (`TaskExecutionScript.join_outcomes`, `TaskEvent::JoinFailed`, fail-closed `TaskOutcome::JoinAborted`), F02 gains `ObservedEvent::JoinFailed` with a conservativity proof (`QCore.TaskTraceJoinFailure`), and CT15's proof leg replays the failure through `execute_task_module` | none |

`CT15-PROOF-REFERENCE-TRANSITION-UNMODELED` is retired and CT15 leaves the
partial rows of the CT case-bound proof; the count stays 49/50. The native
`join_failure.h` run stays observation-only (constraint 28). The Lean audit
count moves from 630 to 631.

The card was written by a headless Antigravity (`agy -p`) session from base
`7c20cbb64` and merged with `--no-ff` onto main `7c20cbb64` without
conflicts.

USER DECISIONS 2026-12-12: "Launch a card to model the CT15 join-failure
transition"; "Land it when the gate passes and clean up".

## Decisions

- **Production change accepted as conservative.** The change under
  `crates/qcore-core/src` is additive: an empty `join_outcomes` selects
  success, an unused supplied decision rejects, and `JoinAborted` carries no
  custody and cannot be unpacked as a result. No pinned digest changed
  (`compiler/tests/proof_leg_digests.rs` is untouched, and no digest literal
  is removed by the diff); the Lean conservativity theorems show that traces
  without `JoinFailed` relate exactly as before.
- **Mirror retired after parity.** The test-local state machine in
  `ct15_proof_leg.rs` was deleted only after the executor path reproduced it;
  the side-by-side result is in the card's report (hard invariant 3).
- **Card gate scope.** The card's scoped gate selected full mode on its own
  because `qcore-core` changed; the card passed neither `--full` nor
  `--landing`.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base 7c20cbb64 --full --landing` on `eb9cd768d`.
Seven of 8 steps exit 0 on the first run:

- Rust: 758 units, 11,010 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 631 audits.

Python ran 915 tests with 1 expected failure before these records existed:
the matrix's Lean count (630 against 631 on disk). The matrix was
regenerated with these records and the Python step rerun with
`QUIRIN_LANDING_GATE=1` on the records commit. The provider gate was not
selected (no `providers/` change), so `provider_tests` 223 is carried from
the cg06 landing gate. The [gate record](integration/gate.json) holds the
figures.

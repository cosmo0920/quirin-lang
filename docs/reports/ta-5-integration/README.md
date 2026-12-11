# TA-5-INTEGRATION: integration decisions for test-architecture card 5

This page records what the integrator changed while assembling
`integrate/ta-5`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-5](../test-arch-5-matrix-lean-and-parity/README.md) | the matrix Lean-count test enforces exact equality only when `gate_scope.py --landing` sets `QUIRIN_LANDING_GATE=1`, and the always-true relations otherwise; [pilot parity](../test-arch-pilot-parity/README.md) archived, then the inline verdict assertions of the five TA-2 pilot suites and the hand-copied vector tables of three TA-3 modules retired (net 1,938 lines removed) | none (tests only; 627 Lean audits before and after) |

The card was written by a headless Antigravity (`agy -p`) session from
base `1ed54d354` and ran only its scoped card gate. The batch was rebased
with `--rebase-merges` onto main `289dc51b9` before the landing gate.

USER DECISIONS 2026-12-11: "Launch test-arch card 5 after landing"; "Land
it when the gate passes and clean up"; plan question 4 (exact matrix Lean
count only on landing gates).

## Decisions

- **No integration edits.** The card merged without conflicts, and the
  integrator changed nothing beyond these records.
- **Rebase onto `289dc51b9`.** Main gained one commit (gateway, proof,
  audit and provider locks) after the first landing gate passed on
  `bea8dfd40`. It shares no file with the card. It adds no gateway test file
  that would need a verdict lock, and no Lean audit file. The rebased tip is
  exactly the earlier tip plus main's commit, and the landing gate was rerun
  on it.
- **Supervisor review.** Before the merge, the supervisor checked four
  things:
  - The removed `src/` items are only the hand-copied vector tables and
    the tests that compared them with the Lean text.
  - Each of the six removed Lean theorems has a same-named generated
    replacement under `QCore.Vectors`, which the module's audit checks.
  - The removed test assertions are verdict and diagnostic checks that the
    locks record exactly.
  - Every pilot suite that rechecked certificates still does.

  `ScalarGlobalAndMemberAddr` and `ConstScalarCursor` had no hand-copied
  tables on the base, so the card had nothing to retire there.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base origin/main --full --landing` on `ad4fe0ba1`
(base `289dc51b9`). All 8 steps exit 0:

- Rust: 756 units, 11,000 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 905 tests, run with `QUIRIN_LANDING_GATE=1`.
- Lean: the scoped step built the 3 changed audits, and
  `scripts/check_lean_audits.py` over all modules exits 0 with 627 audits.

The provider gate was not selected (no `providers/` change), so
`provider_tests` 222 is carried from the test-arch landing gate. The
[gate record](integration/gate.json) holds the figures.

## For the user

- **Follow-ups (from the card).**
  - Retire the inline assertions in
    `declared_member_release_and_registry_nested.rs` once its 7-case
    parity is archived.
  - Move cg06's `mergeVectors` (5 rows) to `decision-vectors/1`.
  - Migrate the 303 unlocked gateway suites and the 105 hand-copied
    vector modules when each is next touched.

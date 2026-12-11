# TA-DMRRN-INTEGRATION: integration decisions for the DMRRN inline-assertion retirement

This page records what the integrator changed while assembling
`integrate/ta-dmrrn`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-DMRRN](../test-arch-dmrrn-inline-retire/README.md) | [parity](../test-arch-pilot-parity/README.md) of the 7 locked cases of `declared_member_release_and_registry_nested` archived (0 diffs), then the 3 inline verdict-only test functions and their `status_of` helper retired (net 253 Rust lines removed) | none (tests only) |

The card was written by a headless Antigravity (`agy -p`) session from
base `89fb56c5d` and ran only its scoped card gate. Main did not move, so
the card merged with `--no-ff` without a rebase.

USER DECISIONS 2026-12-11: "Launch a card to retire the DMRRN inline
assertions"; "Land it when the gate passes and clean up".

## Decisions

- **No integration edits.** The card merged without conflicts, and the
  integrator changed nothing beyond these records.
- **Supervisor review.** Before the merge, the supervisor checked:
  - Every removed assertion compared only the case's `AnalysisStatus`.
    The lock pins the same verdict for each of the 7 cases, plus its
    diagnostics and the source and contract hashes.
  - The pointer-to-bool refusal stays pinned as `Unknown` with its
    diagnostic in the lock.
  - `outcome_for_lock` still rechecks every `Safe` certificate, and
    `verdict_lock_matches` still asserts the 7-case count. The
    `QCORE_CLANG` fail-closed check is kept.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base origin/main --full --landing` on `8602754ac`
(base `89fb56c5d`). All 7 steps exit 0:

- Rust: 756 units, 10,997 passed, 0 failed, 25 ignored. That is the TA-5
  landing's 11,000 minus the 3 retired tests.
- fmt, Clippy and both reevaluation examples.
- Python: 905 tests, run with `QUIRIN_LANDING_GATE=1`.

The gate selected no Lean step (no `proof/` change), so the 627 audits are
carried from the TA-5 landing. The provider gate was not selected (no
`providers/` change), so `provider_tests` 222 is carried from the test-arch
landing gate. The [gate record](integration/gate.json) holds the figures.

## For the user

- **Follow-ups.** None for this suite. Migrate the 303 unlocked gateway
  suites and the 105 hand-copied vector modules when each is next touched.

# PR-INTEGRATION: integration decisions for the first partial-row batch

This page records what the integrator changed while assembling
`integrate/pr`, beyond merging the cards, and the landing gate.

## Contents

| Card | Rows | Outcome | Verdict movement |
|---|---|---|---|
| [PR-TASK](../pr-task-partial-rows/README.md) | CT16, CT44, CT47 | all four CT16 scenarios proved; CT44 move and frame-exit refusals and CT47 raw-pointer and write-capture refusals proved; all three stay partial (CT16 has no loan in its artifact; the language has no stack-capturable local or raw pointer type) | none |
| [PR-NATIVE](../pr-native-partial-rows/README.md) | CT09, CT50 | CT09 full: Clang's record layout of the emitted C bound to a Lean field-disjointness theorem; CT50: custody non-confusion under address reuse proved and bound to the native transcript, the reuse itself staying native observation | none |
| [PR-BOUNDARY](../pr-boundary-partial-rows/README.md) | CT24, CT40, CT43, CT45 | all four full for their Reject, refusal or Unknown expected outcomes: split-invariant refusal (CT24) and all-paths fail-closed refusal with the §L21.2 unit join (legacy C) | none |

No change under `crates/*/src` or `compiler/src`; no existing digest moved
(the new pins are separate fingerprint theorems). Lean audits move from 632
to 638. The CT case-bound proof stays 50/50; the partial rows are now CT16,
CT44 and CT47.

Each card was written by a headless Antigravity (`agy -p`) session from base
`6eb6191b3` and ran only its scoped card gate. They merged with `--no-ff`
onto main `6eb6191b3`.

USER DECISIONS 2026-12-12: "We must persue to fill the gap of unproven
custody."; "Launch a card for the remaining partial CT rows"; "Land it when
the gate passes and clean up".

## Decisions

- **One STATUS row.** Each card rewrote the "CT case-bound proof" row
  against the same base text, so only the first could apply. PR-NATIVE's
  edits (drop CT09 from the partial list; CT50's evidence-boundary sentence)
  are applied as written. PR-TASK's and PR-BOUNDARY's row edits are removed
  from their amendments (their ledger operations stay), and
  [this integration's amendment](integration-amendments.json) writes one
  combined row: CT16, CT44 and CT47 partial with their follow-ups; CT09,
  CT50, CT24 and the three C cases full under their stated premises.
- **Supervisor review of the full rows.** Each row made full was checked
  against the case's expected text: CT09 "Accept only after layout/access
  proof" (layout now proved, Clang's report trusted), CT24 "Reject", CT40
  "Not certified", CT43 "Unknown; no whole-program proof", CT45 "Require
  access contract or report unknown", CT50 "Old capability cannot authorize
  new identity". None claims a whole-program C proof.
- **Generated files.** The merges conflicted only in the generated report
  index, regenerated after each merge.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base 6eb6191b3 --full --landing` on `f4c7eb0d2`.
Seven of 8 steps exit 0 on the first run:

- Rust: 759 units, 11,023 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 638 audits.

Python ran 918 tests with 1 expected failure before these records existed:
the matrix's Lean count (632 against 638 on disk). The matrix was
regenerated with these records and Python rerun with
`QUIRIN_LANDING_GATE=1` on the records commit. The provider gate was not
selected (no `providers/` change); `provider_tests` 223 is carried from the
TA-CPCARD landing gate. The [gate record](integration/gate.json) holds the
figures.

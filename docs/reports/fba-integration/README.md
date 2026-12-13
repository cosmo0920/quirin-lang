# FBA-INTEGRATION: FT-4 Batch A, immediate soundness fixes

This page records what the integrator did while assembling `integrate/fba`,
beyond merging the cards, and the landing gate.

## Contents

Five cards from FT-4's "Batch A: immediate soundness and verdict-contract
fixes", each from base `56f0bf31b`:

| Card | Follow-up | Outcome |
|---|---|---|
| [FBA-1](../fba-1-downstream-set-retention/README.md) | `FLB-INPUT-DOWNSTREAM-SET-RETENTION` | Declaration of `flb_input_downstream_set` withdrawn (resource v1 cannot state its conditional retention); no status move over the 13 measured units |
| [FBA-2](../fba-2-callback-obligation-premise/README.md) | `CALLBACK-CANDIDATE-OBLIGATION-PREMISE` | Rule 57: obligation-carrying callback candidates are withdrawn |
| [FBA-3](../fba-3-constructor-registration-store/README.md) | `CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE` | Rule 12n: a constructor's callback-parameter registration joins the run's member closure |
| [FBA-4](../fba-4-published-arm-link-member/README.md) | `LERI-PUBLISHED-ARM-LINK-MEMBER` | Rule 34's published arm checks the publication link member |
| [FBA-5](../fba-5-plain-unlink-member/README.md) | `LERI-PLAIN-UNLINK-MEMBER` | Rule 10f(2)'s plain foreign unlink checks the spelled link member |

Every change is stricter only. No pinned verdict, lock or corpus expectation
moved. New follow-up: `LERI-PRECONDITION-PUBLISHED-MEMBER` (FBA-4).

USER DECISIONS 2026-12-13: "Hey, launch the remaining cards related to
FBA"; "Use Claude subagents for the remaining cards up to 5 cards"; "Land it
when the gate passes and clean up".

## Decisions

- **Merge conflicts.** FBA-4 and FBA-5 both appended to
  `crates/qcore-c-gateway/src/legacy_link_member.rs` (decision vectors and
  their unit-test loop) and to `docs/agents/rules/46.md`. Each side's block is
  independent; the resolution keeps both, in merge order. The Lean module
  `QCore.ElementLinkPremises` merged without conflict and the full Lean audit
  passes. Other conflicts were in generated files only, regenerated.
- **FBA-1's scoped gate** ran every step except the reevaluation probes
  (its `gate_scope` process exited after the Rust suite). The full landing
  gate below runs them.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on the merged tip `ffaad5afd`:

- Rust: 760 units, 11,075 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 653 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 922 tests, one expected failure (the matrix's Lean count, 652 vs
  653), fixed by regenerating the matrix here; the suite is rerun on the
  records tip with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.

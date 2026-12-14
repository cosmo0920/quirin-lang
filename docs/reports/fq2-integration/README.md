# FQ2-INTEGRATION: five named follow-ups (FQ batch 2)

This page records what the integrator did while assembling `integrate/fq2`,
beyond merging the cards, and the landing gate.

## Contents

Five cards merged with `--no-ff` onto main `1e576b48c`:

| Card | Base | Follow-up | Outcome |
|---|---|---|---|
| [FQ-03](../fq-03-member-closure-internal-by-prior-declara/README.md) | `56f0bf31b` | `MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION` | A prior `static` declaration gives internal linkage in the member closure; 615 Fluent Bit units affected, no route row moved |
| [FQ-07](../fq-07-audit-dispatch-window-serialises-heavy-u/README.md) | `56f0bf31b` | `AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS` | Measured: the unit phase at 16 jobs fell from 7,142 s under the old window rule to 3,083 s; reports equal with build-path digests left out; amended to the two old-rule runs that remain |
| [FQ-08](../fq-08-libevent-core-profile-contract-spelling/README.md) | `56f0bf31b` | `LIBEVENT-CORE-PROFILE-CONTRACT-SPELLING` | The libevent-core profile names `libevent_memory.qv`; three follow-ups registered, one a user decision |
| [FQ-09](../fq-09-user-load-path-checker-order/README.md) | `bfdd25118` | `USER-LOAD-PATH-CHECKER-ORDER` | Already discharged by `7cfc81496`; retired |
| [FQ-10](../fq-10-audit-slot-stall-stops-cpu-bound-prepass/README.md) | `bfdd25118` | `AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS` | Census progress notes inside the sync pre-pass; gate_slot watches a progress file by default |

No pinned verdict, lock or corpus expectation moved.

USER DECISIONS 2026-12-13/14: "Launch a card for the remaining named
followups up to 5 cards for the most levaraged way."; "Use Claude subagents
for the remaining cards up to 5 cards"; "Land it when the gate passes and
clean up".

## Decisions

- **Merge conflicts.** Only generated files conflicted (`docs/reports/INDEX.md`,
  `docs/reports/README.md`); each was regenerated. FQ-03's
  `crates/qcore-c-gateway/src/lib.rs` and FQ-10's `docs/agents/rules/12n.md`
  edits merged without conflict.
- **Lean count.** Unchanged at 657; the STATUS row keeps citing the FQ batch 1
  gate.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on the merged tip `dada4dbe9`, all 14 steps exit 0:

- Rust: 766 units, 11,140 passed, 0 failed, 25 ignored.
- Providers: 224 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 657 audits.
- Python: 933 tests OK.
- fmt, Clippy and both reevaluation examples exit 0.

The [gate record](integration/gate.json) holds the figures.

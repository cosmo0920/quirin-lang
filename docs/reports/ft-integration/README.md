# FT-INTEGRATION: the named follow-up triage and its ranked queue

This page records what the integrator did while assembling `integrate/ft`,
beyond merging the cards, and the landing gate.

## Contents

Four records-only cards triaged all 1,169 `named_followups` entries of
`docs/reviews/r0_3/acceptance_matrix.json` on base `d861b75a6`, each owning an
index range, and classified every entry once with evidence:

| Card | Range | Actionable | User-gated | Boundary | Discharged | Superseded | Stale wording |
|---|---|---|---|---|---|---|---|
| [FT-1](../ft-1-followup-triage/README.md) | 0–292 | 205 | 20 | 32 | 19 | 2 | 15 |
| [FT-2](../ft-2-followup-triage/README.md) | 293–585 | 251 | 17 | 10 | 3 | 7 | 5 |
| [FT-3](../ft-3-followup-triage/README.md) | 586–878 | 264 | 18 | 2 | 5 | 3 | 1 |
| [FT-4](../ft-4-followup-triage/README.md) | 879–1168 | 241 | 29 | 3 | 6 | 3 | 8 |
| **Total** | 1,169 | **961** | **84** | **47** | **33** | **15** | **29** |

The cards' amendments retire 48 entries (discharged or superseded, each
citing the landing, file, symbol, test or superseding entry) and correct the
wording of 29 without narrowing their scope. 1,121 entries remain open. No
code, test, proof, provider or STATUS change.

USER DECISIONS 2026-12-13: "Launch a card for the remaining named
followups"; "Land it when the gate passes and clean up".

## The ranked queue

[`queue.json`](queue.json) lists the 961 actionable entries: effort tier S
(398), then M (427), then L (136), interleaved round-robin across the four
cards so that each card's own value ranking (soundness gaps first, then
unblockers and verdict movers) is preserved. Each row carries the effort,
area, the card's one-line next step and its dependencies. Implementation
batches of five draw from its top. The first twenty:

| Rank | Id | Effort | Area | Triaged by |
|---|---|---|---|---|
| 1 | `AUDITALL-TRIPWIRE-CONTROLS-UNCOMMITTED` | S | proof | FT-1 |
| 2 | `CHECKOUT-CRLF-DIGEST-ACCEPTANCE-UNSCOPED` | S | tooling | FT-2 |
| 3 | `CG21-NORETURN-TYPED-ACTUAL-STATEMENTS` | S | gateway | FT-3 |
| 4 | `CALLBACK-CANDIDATE-OBLIGATION-PREMISE` | S | gateway | FT-4 |
| 5 | `BUFFER-UNUSED-BIND-WERROR` | S | runtime | FT-1 |
| 6 | `CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED` | S | tooling | FT-2 |
| 7 | `RETENTION-UNDECIDED-PENDING` | S | gateway | FT-3 |
| 8 | `CONSTRUCTOR-PARAMETER-REGISTRATION-RUN-STORE` | S | gateway | FT-4 |
| 9 | `CALL-FRAMES-FRAME-READER-PREMISE` | S | gateway | FT-1 |
| 10 | `LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED` | S | proof | FT-2 |
| 11 | `ABI-DUPLICATE-TYPEDEF-READING` | S | gateway | FT-3 |
| 12 | `FB-LEDGER-SIGNEDNESS-SITES` | S | gateway | FT-4 |
| 13 | `CALL-FRAMES-NO-SOURCE-FIXTURE` | S | gateway | FT-1 |
| 14 | `REFUTED-TABLE-FIXPOINT-UNCHECKED` | S | tooling | FT-2 |
| 15 | `BORROW-CREATED-INSERTED-CHILD` | S | gateway | FT-3 |
| 16 | `FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT` | S | providers/contracts | FT-4 |
| 17 | `CT07-F02-PREMISE-PIN-IS-ERROR-BLIND` | S | proof | FT-1 |
| 18 | `TRAVERSAL-DERIVED-EXIT-STEPPED-ANY-NO-LEAN` | S | proof | FT-2 |
| 19 | `UNBOUNDED-DEPTH-AST-READERS` | S | gateway | FT-3 |
| 20 | `FLB-INPUT-DOWNSTREAM-SET-RETENTION` | S | providers/contracts | FT-4 |

Each card's report also proposes themed batches of five (FT-4's "Batch A —
Immediate soundness & verdict-contract fixes" is the strongest first batch
by value), and lists its user-gated entries with the decision each needs.

## Decisions

- **Coverage.** Each card's `triage.json` holds exactly its range, once per
  id; together they cover all 1,169 entries, and every amendment stays inside
  its card's range.
- **Supervisor spot checks.** Eight retirements were checked against the
  repository (the 15n wording, `captured_once` in `clang.rs`, commit
  `76928689d`, the OTel `pprofextended` exclusion, the SP5 report, the CT33,
  CT34 and CT46 mappings, the 5b `TrackedBasesAreBound` wording, and that
  eight superseding entries are live). All held; no superseding target is
  itself retired.
- **Generated files.** The merges conflicted only in the generated report
  index, regenerated after each merge.

## Landing gate

The records were committed first, so the full landing gate ran once on the
final records tip: `scripts/gate_scope.py --base d861b75a6 --full --landing`
through `private/toolchain/env.sh` on `6fb0d118e`. All 7 selected steps
exit 0:

- Rust: 760 units, 11,070 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 922 tests, with `QUIRIN_LANDING_GATE=1`.

The Lean and provider gates were not selected (no `proof/` or `providers/`
change); 652 Lean audits and 224 provider tests are carried from the full
gate on `d861b75a6`. The [gate record](integration/gate.json) holds the
figures.

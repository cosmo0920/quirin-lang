# FQ10-INTEGRATION: FQ-40 to FQ-44 and ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING

This page records what the integrator did while assembling `integrate/fq10`,
beyond merging the cards, and the landing gate.

## Contents

Six cards merged with `--no-ff` onto main `a93db4269`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-40](../fq-40-checkpoint-phase-one-report-published/README.md) | `CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED` | Each checkpoint phase stages its outputs; only a completed last phase is published (rule 10g) |
| [FQ-41](../fq-41-retention-undecided-pending/README.md) | `RETENTION-UNDECIDED-PENDING` | A named call-site retention hold is Pending under USER DECISION 2026-10-05; qcore-schemas 32.0.0; integration fix below |
| [FQ-42](../fq-42-call-frames-frame-reader-premise/README.md) | `CALL-FRAMES-FRAME-READER-PREMISE` | Mutation suite over the frame reader's exclusions; block-scope `extern` names leave the frame (fail-closed fix) |
| [FQ-43](../fq-43-loopwindows-lend-class-mapping-unchecked/README.md) | `LOOPWINDOWS-LEND-CLASS-MAPPING-UNCHECKED` | The LoopWindows class table is single-source and covers every `BufferEvent` constructor |
| [FQ-44](../fq-44-abi-duplicate-typedef-reading/README.md) | `ABI-DUPLICATE-TYPEDEF-READING` | Agreeing duplicate typedef recordings compose (rule 12u); `rd_kafka_error_new_v` readable in 58 units |
| [ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING](../abi-typedef-unread-shape-shadowing/README.md) | `ABI-TYPEDEF-UNREAD-SHAPE-SHADOWING` | An unrecognised typedef shape records its names Unresolved (fail-closed); based on FQ-44's tip, merged after it |

USER DECISIONS 2026-12-13/15: "Use Claude subagents for the remaining cards
up to 5 cards"; "Land it when the gate passes and clean up"; "Next 25 from
queue". Amendments were applied in merge order (FQ-44's before the shadowing
card's, which retires the id FQ-44 registers).

## Decisions

- **Hand-resolved merge conflicts** (by a delegated resolver, reviewed here):
  `docs/agents/rules/12t.md` keeps FQ-34's descriptor amendment (main) then
  FQ-41's; every other file auto-merged or was regenerated. qcore-schemas is
  32.0.0 everywhere it is named, and both workspaces' `cargo metadata
  --locked` resolve.
- **Integration fix (FQ10) — FQ-41 × FQ-34.** FQ-41's parser read FQ-34's
  undecided descriptor refusals as named holds: eight locked
  `retention_descriptor` rows and the adversarial case
  `retained-descriptor-constant-zero` moved Unknown → Pending. The user
  decision FQ-41 cites covers a pointer retained in a holder, not a
  descriptor, so the move is outside it. Descriptor refusals now carry their
  own text (`retains descriptor`), which the Pending reader never parses;
  the eight rows stay Unknown (only their diagnostic text re-synced), with a
  Lean form `callSiteDescriptor` and theorem `a_descriptor_refusal_is_unknown`.
  Registered `RETENTION-DESCRIPTOR-UNDECIDED-PENDING` for a user decision.
  CB-4's withheld exit leak stays Unknown (its suite passes unchanged).
- **LLP64.** The scan's one hit, `loader_abi.rs`'s `void *k_alloc(unsigned
  long size)`, predates the batch (unchanged on main); USER DECISION
  2026-12-16 "Fix the unsigned long to __SIZE_TYPE__" — fixed on its own
  branch, landing with the next batch.
- **Lean count.** 682 → 685; the STATUS row now cites this gate, and the
  acceptance matrix was regenerated.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `8826a6f92`:

- Rust: 791 units, 11,407 passed, 0 failed, 25 ignored.
- Providers: 228 passed, 0 failed, 1 ignored; provider fmt, Clippy, package
  build and verify exit 0.
- Lean: 685 audits.
- fmt, Clippy and both reevaluation examples exit 0.
- Python: 933 tests, 1 failure, the expected
  `test_the_derived_facts_are_recomputed_rather_than_carried` (the Lean count
  moved); after the matrix was regenerated on the records commit the suite was
  rerun with `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures.

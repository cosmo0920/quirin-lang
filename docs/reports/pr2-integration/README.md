# PR2-INTEGRATION: integration decisions for the second partial-row batch

This page records what the integrator changed while assembling
`integrate/pr2`, beyond merging the cards, and the landing gate.

## Contents

| Card | Rows | Outcome | Verdict movement |
|---|---|---|---|
| [PR2-CT16](../pr2-ct16-loans/README.md) | CT16 | artifact widened (route c): the parent lends a read share into the worker and regains it after the join on every error path; `CT16_LEAN_TRACE_DIGEST` re-pinned for CT16 only; row full | none for other cases |
| [PR2-LANG](../pr2-lang-stack-and-raw-pointer/README.md) | CT44, CT47 | two language features (spec §L16.4, grammar §G02a): stack-capturable locals `stack<T>` / `borrow<stack<T>>` and raw pointers `ptr<const|mut, T>`; `TransferKind` gains `StackLocal`, `StackBorrow`, `RawPointer`; CT44 and CT47 artifacts widened and their own digests re-pinned; both rows full | none for existing programs |

The CT case-bound proof row is 50/50 with **no partial rows**.
`CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`,
`CTP2-CT44-STACK-CAPTURE-BOUNDARY`, `CTP2-CT47-RAW-POINTER-BOUNDARY` and
`CT47-WRITE-CAPTURE-UNEXERCISED` are retired. Lean audits move from 638 to
639.

USER DECISIONS 2026-12-12: "Launch a card for the remaining partial CT rows",
scoped "CT16 + implement 44/47"; "Land it when the gate passes and clean up".

## Decisions

- **Production change reviewed as additive.** PR2-LANG changes
  `crates/qcore-core`, `crates/qcore-frontend` and `crates/qcore-verification`.
  Existing test expectations moved only where they enumerate kinds or
  forms that grew (17 to 20 transfer kinds, 7 to 9 admitted capture forms, the
  lexical census's spawn/join counts for the seven new CT controls);
  `QCore.Transferability.conservativity_over_prior_seventeen_kinds` proves the
  prior kinds' cells unchanged, and the full Rust suite passed with no other
  expectation edited. The old CT44 and CT47 digests are kept as control
  digests. `of_declared_type(DeclaredTypeTag::Pointer)` stays `Unmodeled`.
- **One STATUS row.** Both cards rewrote the "CT case-bound proof" row
  against the same base text; both row edits are removed from their
  amendments (ledger operations kept) and
  [this integration's amendment](integration-amendments.json) writes one row
  with no partial rows, keeping the stated premises of CT09, CT50, CT24 and
  the legacy-C cases.
- **Generated files.** The merge conflicted only in the generated report
  index, regenerated.

## Landing gate

Main gained a `providers/` commit after the cards' base, so the full landing
gate ran with `--base 55ed2ccf3` to select the provider gate:
`scripts/gate_scope.py --base 55ed2ccf3 --full --landing` through
`private/toolchain/env.sh` on `3168a3ddb`. Thirteen of 14 steps exit 0 on the
first run:

- Rust: 760 units, 11,032 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Lean: 639 audits.
- Providers: build, verify-all, verify, fmt and Clippy exit 0; 223 passed,
  0 failed, 1 ignored.

Python ran 918 tests with 1 expected failure before these records existed:
the matrix's Lean count (638 against 639 on disk). The matrix was
regenerated with these records and Python rerun with
`QUIRIN_LANDING_GATE=1` on the records commit. The
[gate record](integration/gate.json) holds the figures.

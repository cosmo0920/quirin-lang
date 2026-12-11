# TEST-ARCH-INTEGRATION: integration decisions for the test-architecture batch

This page records what the integrator changed while assembling
`integrate/test-arch-1`, beyond merging the cards, and the landing gate.

## Contents

The batch carries the first two cards of the test-architecture plan and the
gate-throughput card. Every card was written by a headless Antigravity
(`agy -p`) session and ran only its scoped card gate. The batch was rebased
with `--rebase-merges` onto main `8c4562cec` before the landing gate.

| Card | Change | Verdict movement |
|---|---|---|
| [TA-1](../test-arch-1-adversarial-corpus/README.md) | shared must-never-be-Safe corpus (22 cases), Safe-by-design pins (4 cases), test-only rule entry-point registry and enrollment meta-test | none (tests only) |
| [TA-4](../test-arch-4-manifest-relations/README.md) | relations derived from owning manifests instead of hardcoded lists and counts at six sites (plan §2.4 rows 1–6) | none (tests only) |
| [GATE-THROUGHPUT](../gate-throughput/README.md) | provider conformance tests reuse one shared package build (`QCORE_PROVIDER_PACKAGES`, `package.py ensure-shared`/`verify-dir`, `inputs_sha256`); `gate_scope.py` runs independent steps in concurrent lanes (`--serial` restores the old order); CI builds the packages once per shard | none |

USER DECISIONS 2026-12-10 and 2026-12-11: JSON data files, standalone
vector files, verdict locks required for new and flipped test files, and the
exact matrix count enforced on landing gates only (plan questions). "Launch
cards 1 and 4 now"; "launch this optimization card for CI and the full
gate"; "Land r135 and run the TA-1 triage"; "Land the test-arch batch".

## Decisions

- **TA-1 open findings.** The card's first probe left four `open-finding`
  cases Safe. A separate triage session found all four sound by design
  (rules 10k(5), 4/4b/62, 62 with 10k(5), and 10n(1)). They moved
  byte-identically into `safe_by_design_pins.json`, which asserts `Safe`,
  and targeted replacements took their place in the adversarial corpus.
  After r135 landed, the card enrolled rules 118–121 and dropped
  `pending_rule_refs`.
- **Rebase onto `8c4562cec`.** Main added `quirin-provider-miniz` while the
  gate ran. The rebase auto-merged `providers/contracts.py` and
  `providers/conformance/tests/packages.rs` (`user_crates` 12); the report
  indexes conflicted and were regenerated with `build_docs_index.py`. TA-4's
  manifest relations pick up the new user crate without edits.
- **`package.py reproduce`.** The new `inputs_sha256` field in
  `packages.json` is computed from the package inputs, so the reproduced
  bytes still match; `reproduce` exits 0 on the merged tip.

## Landing gate

One full landing gate ran on the merged tip, through `gate_scope.py --full --landing` (base `8c4562cec`) and the private toolchain, on `e4a3ae7c6`, in the new lane order. All 13 steps exit 0. Rust: 743 units, 10980 passed, 0 failed, 25 ignored. fmt, Clippy and both reevaluation examples exit 0. Python: 878 tests pass. Provider package build (478 s) and verify exit 0. Provider tests: 222 passed, 1 ignored, in 671 s (5,936 s before GATE-THROUGHPUT). Provider fmt and Clippy exit 0. The batch changes no proof, so the gate planned no Lean step; `check_lean_audits.py` was run separately on the same tip and exits 0 (605 audits, unchanged). `package.py reproduce` exits 0.

An earlier full gate on the pre-rebase tip `a94c52400` (base `4cf544a12`) also passed and is under `private/ta-gates/full-1`; the landing gate is `private/ta-gates/full-2`.

## For the user

- **Gate time.** The first full gate with lanes took about 37 minutes;
  the full gate before this batch took about 2 hours, most of it the
  provider tests rebuilding the packages 14 times.
- **STATUS.md wording.** The CT case-bound proof row now says that the
  45 cases outside it read `unassessed` (no bound theorem yet), not failed,
  and that it is a separate measure from the gateway rules' Lean parity.
  USER DIRECTION 2026-12-11: "we need to edit to update the missing proofs
  status on STATUS.md. This can be easily misunderstood."
- **Follow-ups.**
  - TA-1: the replacement case `out-slot-char-store-poisons-frame` is
    `Unknown` for an earlier reason (an unsupported owned store through
    `*buf`), so it does not reach its intended boundary. A sharper input is
    owed.
  - `contracts.py check` is about 400 s of each package build and is the
    next gate-time target.
  - Test-architecture cards 2 (verdict locks), 3 (single-source vectors) and
    5 (matrix relation and parity retirement) remain.

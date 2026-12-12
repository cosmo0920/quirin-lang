# TA-CPCARD-INTEGRATION: integration decisions for the CellProtocolCloseActual readingVectors migration

This page records what the integrator checked while assembling
`integrate/ta-cpcard`, beyond merging the card, and the landing gate.

## Contents

| Card | Change | Verdict movement |
|---|---|---|
| [TA-CPCA-READING](../test-arch-cpca-reading-vectors/README.md) | `decision-vectors/1` gains a `ctor` kind (enum constructors with arguments, nested, arity-checked); `QCore.CellProtocolCloseActual.readingVectors` (10 rows) moves to `cell_protocol_close_actual.vectors.json`; the hand-copied Lean table and Rust `READING_VECTORS` are retired | none |

Tests and proof data only. Every existing generated Lean module is
byte-identical; the generated `reading_vectors_hold` restates the deleted
theorem over the same `reading` function and the same rows, and adds
`reading_vectors_count`. Parity was archived before the deletion as Part I
of the [pilot parity report](../test-arch-pilot-parity/README.md), with 0
diffs. `close_actual.rs` leaves the legacy allowlist (102 to 101), and
`TA-CPCA-READING-VECTORS` is retired. Lean audits stay at 631.

The card was written by headless Antigravity (`agy -p`) from base
`05c74f310`. Its first session ended early on a refused shell command,
leaving staged, uncommitted work; a second session resumed from it. The card
merged with `--no-ff` onto main `48dd16c47` without conflicts.

USER DECISIONS 2026-12-12: "Launch a card to migrate CellProtocolCloseActual
readingVectors"; "Land it when the gate passes and clean up".

## Landing gate

Main had gained a `providers/` commit since the card's base, so the full
landing gate ran with `--base 05c74f310` to select the provider gate:
`scripts/gate_scope.py --base 05c74f310 --full --landing` through
`private/toolchain/env.sh` on `b919ffa45`. All 14 steps exit 0:

- Rust: 758 units, 11,017 passed, 0 failed, 25 ignored.
- fmt, Clippy and both reevaluation examples.
- Python: 918 tests.
- Lean: the changed audit (`AuditCellProtocolCloseActual.lean`) passed; the
  total of 631 is the card's full `check_lean_audits.py` run on the same
  proof tree.
- Providers: build, verify-all, verify, fmt and Clippy exit 0; 223 passed,
  0 failed, 1 ignored.

The [gate record](integration/gate.json) holds the figures.

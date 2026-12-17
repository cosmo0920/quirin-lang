# FQ20-INTEGRATION: FQ-84, FQ-83, FQ-80, FQ-81, FQ-85 and FQ-82

This page records what the integrator did while assembling `integrate/fq20`,
beyond merging the cards, and the landing gate.

## Contents

Six branches merged with `--no-ff` onto main `79aba7210`, in this order:

| Card | Follow-up | Outcome |
|---|---|---|
| [FQ-84](../fq-84-verifier-host-early-arm-overload/README.md) | `VERIFIER-HOST-EARLY-ARM-OVERLOAD` | The closed-input arm's fixed one-second bound is replaced by bounds over the host's execution record and a causal marker check; amends `STANDALONE-HOST-CLOSED-INPUT-LOAD`; registers `VERIFIER-HOST-EARLY-ARM-VACUOUS-UNDER-LOAD` |
| [FQ-83](../fq-83-connect-sdk-load-path-dependencies/README.md) | `CONNECT-SDK-LOAD-PATH-DEPENDENCIES` | The SDK's `check` and `load-path` name the modules that may state a contract dependency and the `plugin views --write` step; tooling only |
| [FQ-80](../fq-80-std-buffer-extent-refusal-cost/README.md) | `STD-BUFFER-EXTENT-REFUSAL-COST` | An out-of-range extent is refused before any byte storage is materialised, on the buffer and composed string/buffer routes; no verdict moves |
| [FQ-81](../fq-81-w48-qr-extern-route-unread-record-declar/README.md) | `W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION` | Every source route reads a record declaration or refuses it at its own code; six routes now refuse, and the survey cell `extern_move.qr` moves from admitted to `Q026` |
| [FQ-85](../fq-85-w48-qr-extern-target-width-outcome/README.md) | `W48-QR-EXTERN-TARGET-WIDTH-OUTCOME` | A target-width declared outcome without a recorded target is refused at `Q024`; registers `W48-QR-EXTERN-TARGET-WIDTH-ARGUMENT-LITERAL` |
| [FQ-82](../fq-82-w48-return-call-decayed-member/README.md) | `W48-RETURN-CALL-DECAYED-MEMBER` | Rule 12i gains the cast form (a whole call under a result cast); registers `RETURN-CAST-CALL-UNCONTRACTED-ATTRIBUTION` and `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS` |

USER DIRECTION 2026-12-13: "launch one card per remaining named follow-up".

## Decisions

- **Merges.** Every conflict was in an appended list or a generated file:
  appended cases of `adversarial_never_safe.json`, merged by case id (84 on
  main, 88 after), and generated indexes (regenerated). No source conflict.
- **Integration fix `931795146`** (test only). FQ-80's
  `std_buffer_extent_gate` helper declared `type Packet` on its composed
  string/buffer modules too. FQ-81's new unread-record rule correctly refuses
  that declaration on `source.string.v1` (`Q068`), so the positive control
  `the_composed_route_still_admits_an_admitted_extent` was refused once both
  cards merged. The helper now declares the record only on buffer-route
  modules, which read it. No source or verdict change.
- **Amendments.** All six `integration-amendments.json` files applied
  unfiltered in merge order with `--profiles-base origin/main`; no register
  duplicated an id already in the ledger, so nothing was dropped. Six
  follow-ups retired (`VERIFIER-HOST-EARLY-ARM-OVERLOAD`,
  `CONNECT-SDK-LOAD-PATH-DEPENDENCIES`, `STD-BUFFER-EXTENT-REFUSAL-COST`,
  `W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION`,
  `W48-QR-EXTERN-TARGET-WIDTH-OUTCOME`, `W48-RETURN-CALL-DECAYED-MEMBER`),
  four registered (`VERIFIER-HOST-EARLY-ARM-VACUOUS-UNDER-LOAD`,
  `W48-QR-EXTERN-TARGET-WIDTH-ARGUMENT-LITERAL`,
  `RETURN-CAST-CALL-UNCONTRACTED-ATTRIBUTION`,
  `RETURN-CAST-CALL-OWNED-RESULT-ACTUALS`) and one amended in place
  (`STANDALONE-HOST-CLOSED-INPUT-LOAD`); the matrix holds 1,145 follow-ups
  before and 1,143 after. STATUS's registered follow-ups are re-derived as
  `len(named_followups)`, the reading of
  [`rederive.py`](../status-compact/scripts/rederive.py): 1,143.
- **Intended verdict moves.** FQ-82's new controls in
  `literal_decay_readings.rs` read five return-position cast forms
  `Unknown` → `Safe` through rule 12i's cast form, backed by seven audited
  theorems in `QCore.ReturnCallActuals`, 30 decision vectors and four
  never-Safe `return-cast-call-*` adversarial cases; no pinned expectation
  moves. FQ-81 moves the survey cell `extern_move.qr` from admitted to
  `Q026`, toward refusal.
- **Lean count.** Unchanged at 702: the cards extended existing audit files
  (`AuditStdBuffer`, `AuditRouteSelection`, `AuditScalarPositions`,
  `AuditReturnCallActuals`). The STATUS row now cites this gate.
- **Card gates.** FQ-80's card gate never ran its rust-suite step (it stayed
  in the shared slot queue). FQ-81's, FQ-82's and FQ-85's card gates failed
  only on the seven tests broken by `fa88eb594`, fixed on main by
  [FIX-SCALAR-FLAG-LOOP-REPLAY](../fix-scalar-flag-loop-replay/README.md)
  with [fq18](../fq18-integration/README.md). This full gate covers all of
  them, with no failure.

## Landing gate

`scripts/gate_scope.py --base 56f0bf31b --full --landing` through
`private/toolchain/env.sh` on `931795146`:

- Rust: 812 units, 11,657 passed, 0 failed, 27 ignored.
- fmt, Clippy, both reevaluation examples and the submodule check exit 0.
- Lean: 702 audits.
- Provider fmt, Clippy, package build, verify-all and verify exit 0.
- Provider tests: 237 passed, 0 failed, 1 ignored.
- Python: 938 tests OK. Rerun on the records commit with
  `QUIRIN_LANDING_GATE=1`.

The [gate record](integration/gate.json) holds the figures; the raw record is
`private/fq20-gates/full/gate.json` and the gate's stdout
`private/fq20-gate.stdout.log`. `land.py publish` is owed.

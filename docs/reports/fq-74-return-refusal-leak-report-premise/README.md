# FQ-74 (`RETURN-REFUSAL-LEAK-REPORT-PREMISE`): a refused exit still runs `report_leaks`

Card **FQ-74** (`RETURN-REFUSAL-LEAK-REPORT-PREMISE`, base `892c0d37b`,
measured tip `940f1edb7`). Source follow-up:
[W43-RETURN-EXPRESSION](../w43-return-expression/README.md) §8; narrowed by
W44-LEAK-PIN-AUDIT; triaged by [FT-1](../ft-1-followup-triage/README.md) (`S`,
`docs`, no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

At the base the follow-up was open as stated:

- `report_leaks` (`crates/qcore-c-gateway/src/legacy_transfer.rs`) is called
  for every node with `is_exit`, after the node's transfer, with no
  `output.unmodeled` check. It skips a site only when it is not `LIVE`, is
  exempt, carries an unresolved effect (W44's refused hand-on marking), is a
  reference family or is arena-exempt. A refusal node touches no resource state.
- `observe_residual` (same file) is what an unmodeled path changes:
  `indeterminate = state.unmodeled || …` makes `ExitCustody::Unknown`.
- Still wrong at the base: gateway rule 7's accusing bullet ("`report_leaks`
  **skips** an unmodelled exit"); the `None` bullet of
  `legacy_return_call.rs`'s module note (W43 had appended a correcting
  paragraph, but the bullet was unchanged); `QCore.ReturnPositionEscape`'s
  `reported .refuse = false` and its `.refuse` docstring;
  `QCore.ReturnCallCustody`'s module note and `a_none_result_escapes_nothing`
  docstring, the matching comment in `AuditReturnCallCustody.lean`; and two doc
  comments in `tests/return_position_modeled_call.rs`.

## What changed

- `proof/QCore/ReturnPositionEscape.lean`. The old `reported` is renamed
  `residualReported`, its definition unchanged, and is stated to model the
  residual observation (`ExitCustody::Residual` versus an indeterminate
  `Unknown`); the three accusing theorems keep their names and are re-scoped to
  it. New `leakReported` models `report_leaks`: `refuse ↦ liveObligation`,
  `escape ↦ false`, `noop ↦ liveObligation`. `liveObligation` is an obligation
  `report_leaks`' own conditions see at the exit, after W44's marking of an
  identity a refused statement names. The module header gains the amendment.
- `proof/AuditReturnPositionEscape.lean`: the six new theorems.
- `proof/QCore/ReturnCallCustody.lean`, `proof/AuditReturnCallCustody.lean`:
  text only. The `none` result's accusing direction is the residual's; the
  withdrawn refusal reported the same leak.
- `crates/qcore-c-gateway/src/legacy_return_call.rs`: **comments only**. The
  `None` bullet states that `report_leaks` runs at every exit node and that
  only an identity a refused statement names is withdrawn; the W43 amendment
  paragraph records the correction.
- `crates/qcore-c-gateway/tests/return_position_modeled_call.rs`: doc comments
  only. `an_admitted_return_exposes_a_leak_the_blanket_refusal_hid` keeps its
  name (so it stays the same row); its doc now says the refusal did not hide
  the leak.
- `crates/qcore-c-gateway/tests/return_refused_call_lowering.rs`: new row
  `a_return_refusal_does_not_suppress_the_leak_report`, the Rust binding.
- `docs/agents/rules/7.md`: the accusing bullet is corrected. An admission of a
  previously refused exit does not by itself raise the leak pin; what it moves
  is the residual observation and the `Unsupported` leaf.
- `docs/agents/rules/5b.md`: an amendment saying the C-GATEWAY-RETURN-POSITION
  accusing arm is about the residual observation, not the leak report.
- `docs/agents/gateway.md`: regenerated (`gen_rule_docs.py`).

No change under `crates/*/src` other than comments; no verdict, lock, vector,
pin or contract moves.

## Theorems (`QCore.ReturnPositionEscape`)

| Theorem | Statement |
|---|---|
| `a_refusal_does_not_suppress_the_leak_report` | `leakReported .refuse s = s.liveObligation` |
| `a_silent_refused_exit_owes_nothing` | a refused exit reporting no leak has no live obligation (fail-closed reading) |
| `the_widening_moves_no_leak_report` | `leakReported (widened p) s = leakReported (narrow p) s` for every position |
| `a_residual_claim_is_a_leak_report` | `residualReported i s → leakReported i s` |
| `the_two_observations_part_only_at_a_refused_live_exit` | the two differ only for `.refuse` with a live obligation |
| `the_withdrawn_premise_is_not_the_leak_report` | at a refused live exit, `leakReported = true` and `residualReported = false` (W43's measured shape) |

All six print `propext` or no axioms. The audit file count is unchanged (one
existing audit gains six lines).

## Rust binding

`return_refused_call_lowering::a_return_refusal_does_not_suppress_the_leak_report`,
four rows, all in the real gateway:

| Body (with `void *p = q_alloc();`) | Return refused | Leaks | Status | Lean row |
|---|---|---|---|---|
| `return z_unknown(n) + 0;` | yes | 1 | not `Safe`, uncertified | `a_refusal_does_not_suppress_the_leak_report`, live |
| `q_free(p); return z_unknown(n) + 0;` | yes | 0 | `Unknown`, uncertified | `a_silent_refused_exit_owes_nothing` |
| `return n + 0;` | no | 1 (= row 1) | — | `the_widening_moves_no_leak_report` |
| `return z_take(p) + 0;` | yes | 0 | not `Safe`, uncertified | boundary: W44 marks the named identity |

The row is red under the withdrawn premise: were a refused exit skipped, row 1
would report 0 leaks. Existing rows (`a_live_obligation_is_accused_exactly_as_the_return_refusal_accused_it`,
`an_owned_resource_handed_to_an_uncontracted_call_is_not_escaped`) are unchanged.

## What stays open

Nothing of this follow-up. Historical reports (`c-gateway-return-position`
§2, `c-gateway-return-call-w4`) and the wave-34 increment keep their
checkpoint claims; the current authorities (rules 5b and 7, the Lean modules
and the module notes) are corrected. No new follow-up.

## Files likely to conflict

`scripts/tests/test_gateway_lean_parity.py` (`EXEMPT_GATEWAY_RULES`), `docs/agents/rules/7.md` (the leak pin's history is edited by any card that
moves the pin), `docs/agents/gateway.md` (generated), `docs/agents/rules/5b.md`,
`crates/qcore-c-gateway/tests/return_refused_call_lowering.rs`.

## Findings

- The Python parity meta-test (`scripts/tests/test_gateway_lean_parity.py`)
  reported rule 7's exemption from `EXEMPT_GATEWAY_RULES` as stale once the
  rule cited `QCore.ReturnPositionEscape`. The exemption is removed (`22dd01686`):
  rule 7 now has Lean parity for the sentence this card corrected.

## Gate

Scoped card gate, `scripts/gate_scope.py --base 892c0d37b --out private/gate`
on `67291a81c` (log `private/gate.log`, `private/gate/gate.json`). Its only red
step was the Python suite's stale-exemption finding above. The fix
(`22dd01686`) is a Python-only change, so the suite was rerun alone rather
than rerunning the whole gate.

| Command | Exit | Counts | Log |
|---|---|---|---|
| gate: submodules | 0 | 1 submodule | `private/gate/submodules.log` |
| gate: `cargo fmt --all -- --check` | 0 | | `private/gate/fmt.log` |
| gate: `cargo clippy --all-targets -- -D warnings` | 0 | | `private/gate/clippy.log` |
| gate: Lean (`gate_lean.py`, 5 modules) | 0 | 5 audits | `private/gate/lean.log` |
| gate: `python3 -m unittest discover -s scripts/tests` | 1 | 938 run, 1 failure (rule 7 stale exemption) | `private/gate/python.log` |
| gate: rust-suite (`run_test_binaries.py`) | 0 | 801 units, 11,538 passed, 0 failed, 27 ignored, 847 summaries | `private/gate/rust-suite/summary.json` |
| gate: `reevaluation_probe`, `reevaluation_followup` | 0, 0 | | `private/gate/probe-*.log` |
| gate overall | 1 | (Python step only) | `private/gate.log` |
| rerun at `22dd01686`: `gate_slot.py short -- python3 -m unittest discover -s scripts/tests` | 0 | 938 OK | `private/python3.log` |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 695 audits | `private/lean-audits.log` |
| Windows-target clippy (`-p qcore-c-gateway --lib`, two touched tests, `x86_64-pc-windows-msvc`) | 0 | | `private/winclippy.log` |
| `gate_lean.py --module QCore.ReturnPositionEscape --audit AuditReturnPositionEscape.lean` | 0 | 18 theorems | `private/gate-slot/20261217T075945Z-1498136-lean.json` |
| `cargo test -p qcore-c-gateway --test return_refused_call_lowering --test return_position_modeled_call` | 0 | 15 + 19 passed | `private/gate-slot/20261217T080036Z-1502415-build.json` |
| LLP64 fixture scan over changed paths | 0 | 0 counted | |
| `apply_amendments.py … --check` | 0 | | |
| `check_report_hygiene.py` | 0 | | |

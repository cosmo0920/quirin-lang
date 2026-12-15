# FQ-60 (`W45-SR5-PENDING-INVENTORY-ARM-UNDRIVEN`): fixtures for the audit's inventory arms

Card **FQ-60** (`W45-SR5-PENDING-INVENTORY-ARM-UNDRIVEN`, base `3c96189ec`,
measured tip `fdbc2c018`). Source follow-up: W45-SR5-SOUNDNESS
([report](../archive/waves-40-47/w45-sr5-soundness/README.md)); triaged by
[FT-2](../ft-2-followup-triage/README.md) (`S`, `tooling`, no dependency).

## Increment paragraph

The paragraph that `apply_amendments.py` prepends to the current increment
record is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).

## Check before building

`git log --oneline 3c96189ec --grep W45-SR5-PENDING-INVENTORY-ARM-UNDRIVEN`
was empty. At the base the follow-up was open as stated: the only route
fixture (`a_held_call_beside_an_unread_definition_is_an_unknown_unit`) stops
at the gateway's unread-definition gate (`carry no analysed row`, the K&R
`kr_width`), so neither audit inventory arm runs.

## What changed

- `crates/qcore-audit/src/projection.rs`: **behaviour-preserving
  extraction.** The two inventory arms of `record_projection` (the `Safe`
  arm and W45-SR5-SOUNDNESS's `Pending` arm) move byte for byte into
  `withhold_by_inventory(result, inventory, counts)`, which
  `record_projection` calls in the same place. No other line of the audit
  changes. A `#[cfg(test)] mod inventory_arm_tests` drives the arms:
  - `the_pending_arm_withholds_a_pending_unit`: a `Pending` result over the
    refused inventory becomes `Unknown`, its reason
    `<held reason>; enumeration completeness refused: a conditional group's arms ...`,
    `withheld_safe_units` unchanged;
  - `the_safe_arm_withholds_a_safe_unit`: a gateway `Safe` certificate
    (`int sr5_one(void)`) is kept over a complete inventory and becomes
    `Unknown` with the inventory's reason over the refused one
    (`withheld_safe_units` 1);
  - controls: `the_pending_arm_keeps_a_pending_unit_over_a_complete_inventory`
    and `the_pending_arm_leaves_an_unknown_unit_alone`.

  The refused inventory is measured, not assumed: `enumerate_source_definitions`
  over the group below, asserted `!supports_unit_safe()` with the single
  refusal `conditional-arm-depth-disagreement`.
- `crates/qcore-audit/tests/sr5_pending_gates.rs`: the route fixtures. The
  appended group is one arm that opens a brace with no `#else`, under a guard
  the compile command does not define (valid C as compiled; guard correlation
  cannot decide it, so the refusal stands), followed by a second definition:

  ```c
  int sr5_guarded(int value)
  {
  #if defined(SR5_OPEN_SCOPE)
      if (value) {
  #endif
      return value;
  }
  ```

  Every definition is analysed (`sr5_guarded`, `sr5_after` rows `Safe`), so
  the unread-definition gate passes.
  `a_held_call_beside_an_undecided_group_is_an_unknown_unit`: beside the held
  call the unit is `Unknown` with the inventory's reason, `user_drop`'s row
  stays `Pending` (control without the group: unit `Pending`).
  `an_undecided_group_withholds_a_safe_unit`: with no hold the unit is
  `Unknown`, not `Safe` (control: `Safe`). The `held_report` helper is split
  into `report(_, hold)` so the unheld case shares it.

## Finding: the gateway withholds first

The follow-up assumed the audit arm is the gate a refused inventory meets.
Measured on the route fixture, it is not: every audit route analyses under
`LegacyFunctionScope::MainSourceDefinitions`, and the gateway's
`build_certificate_scope_from_evidence` (`legacy_c.rs`, called from both its
`Safe` and, since W45-SR5-SOUNDNESS, its `Pending` arm) rebuilds the same
inventory from the same raw and line-marked evidence. The published reason
reads `...; certificate target scope could not be established: enumeration
completeness refused: ...`. The audit arms are therefore a backstop for an
inventory the gateway did not rebuild. Both layers fail closed, so this is not
a soundness defect, and audit behaviour is unchanged. One consequence is
registered: `AUDIT-WITHHELD-SAFE-UNITS-SHADOWED` (the published
`withheld_safe_units` counter counts only the backstop).

## Mutations

Harness [mutations/run.py](mutations/run.py), per-mutation logs beside it,
[summary.json](mutations/summary.json); full cargo output under the
worktree's `private/fq60-mutations/`. Each file is restored by rewriting its
bytes with the round trip asserted; baselines run last. No mutation is
committed.

| Mutation | Tests | Red |
|---|---|---|
| audit `Pending` arm deleted | `inventory_arm_tests` | `the_pending_arm_withholds_a_pending_unit` |
| audit `Safe` arm deleted | `inventory_arm_tests` | `the_safe_arm_withholds_a_safe_unit` |
| audit `Pending` arm deleted | `sr5_pending_gates` | none (gateway withholds first) |
| audit `Safe` arm deleted | `sr5_pending_gates` | none (gateway withholds first) |
| gateway `Pending` scope check deleted | `sr5_pending_gates` | none (the audit arm withholds) |
| gateway `Pending` scope check and audit `Pending` arm deleted | `sr5_pending_gates` | `a_held_call_beside_an_undecided_group_is_an_unknown_unit` |
| baseline | both | none (4 and 3 passed) |

## Verdict movement and Lean

No verdict, lock, vector or pinned expectation moves; the only new pins are
the new tests'. No semantic change, so no Lean change (invariant 6 does not
apply) and no rule file changes.

## What stays open

Nothing of this follow-up. `AUDIT-WITHHELD-SAFE-UNITS-SHADOWED` is registered
for the counter.

## Files likely to conflict

`crates/qcore-audit/src/projection.rs` (around `record_projection`, and the
appended test module) and `crates/qcore-audit/tests/sr5_pending_gates.rs`.
FQ-41 (`card/fq-41-retention-undecided-pending`) adds a Pending reason
elsewhere; it was not read into this change.

## Gates

| Command | Exit | Counts / log |
|---|---|---|
| `cargo test -p qcore-audit --test sr5_pending_gates` (build lane) | 0 | 3 passed; `private/fq60-test1.log` |
| `cargo test -p qcore-audit --lib inventory_arm_tests` (build lane) | 0 | 4 passed; `private/fq60-unit1.log` |
| mutation harness | 0 | 8 runs as tabled; `private/fq60-harness.out` |
| `cargo fmt -p qcore-audit -- --check` | 0 | |
| `cargo clippy -p qcore-audit --all-targets -- -D warnings` | 0 | `private/fq60-clippy-linux.log` |
| same, `--target x86_64-pc-windows-msvc` | 0 | `private/fq60-clippy-win.log` |
| LLP64 fixture scan (and `--strict`) over both changed files | 0 | 0 counted, 0 found |
| `apply_amendments.py --check` | 0 | |
| scoped card gate (`gate_scope.py --base 3c96189ec`, at `9df970581`) | 0 | 9 steps passed: fmt, clippy (3 lanes), python 933 tests OK, rust-suite 239 units / 2899 passed / 0 failed / 9 ignored (3310.6 s), both re-evaluation probes; `private/gate/gate.json` |
| `gate_slot.py lean -- check_lean_audits.py` | 0 | 673 Lean audits passed (no proof change); `private/fq60-lean-audits.log` |

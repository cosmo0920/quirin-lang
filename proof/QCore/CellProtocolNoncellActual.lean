-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.DescriptorCellProtocol

/-!
# Cell-protocol non-cell actual reaches record conformance boundary
(card `CELL-PROTOCOL-NONCELL-ACTUAL-REACHES-RECORD`, gateway rules 38c / 38f)

Formalizes the fail-closed conformance boundary when a record carries a
declared cell protocol (`quant cell`) and a call passes a non-protocol member
or an unmodeled expression over the record, corresponding to:

* `crates/qcore-c-gateway/src/legacy_descriptor_cells.rs`
  (`operand_protocols`, `apply`, `refine_protocol`, `apply_step`, `touch`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (contract-call `touch` hook and `CellProtocolStep` transfer)
* `crates/gateway-rules/rule-38-descriptor-cells/src/protocol.rs`
  (`Fact::reached`, `Fact::introduced`, `Fact::holds`, `Fact::store`)

Key invariants proved:
1. **Non-cell member to uncontracted helper stays fail-closed**: passing
   `&r->other` to an uncontracted helper leaves the gateway verdict `unknown`
   (never `safe`), because the uncontracted callee may mutate or invalidate
   the protocol record.
2. **Non-cell member to cell-bearing call stays fail-closed**: passing a
   non-protocol member rooted at a record-guard record (e.g. `r->evl`,
   `&r->other_event`) to a cell-bearing call inserts `Fact.reached`
   (`QCore.DescriptorCellProtocol.reached`), which blocks subsequent guard
   refinement and never silently clears or validates the protocol cell's state.
3. **Unmodeled expression over record stays fail-closed**: passing an
   unmodeled expression (e.g. pointer arithmetic `(char *)r + offset`) to any
   helper leaves the gateway verdict `unknown` (never `safe`).
4. **Skipping the cell guard before release stays fail-closed**: releasing a
   protocol cell without a prior guard test leaves the cell undecided and
   never certifies `safe`.
5. **Unrestored sentinel/flag after release stays fail-closed**: releasing
   protocol cells without restoring the declared guard leaves the protocol
   broken at exit or before an unframed helper call (including a call handed
   `&r->other`) and never certifies `safe`.
6. **Per-end sentinel non-cell call never fabricates a fact**: for a per-end
   sentinel group, a cell-bearing call that names none of its cells leaves
   the group's fact `none` (never validating or clearing it), so a subsequent
   unguarded release still refuses fail-closed.
7. **Positive control**: testing the declared guard, releasing the protocol
   cells, and restoring the declared guard executes cleanly (`ok`) and
   certifies `safe`.
8. **Master fail-closed soundness**: whenever `gatewayVerdict` certifies
   `safe`, concrete execution produces `ok` (never `unknownEffect`,
   `unguardedRelease`, `protocolBroken`, or `reachedBlocked`).
-/

namespace QCore.CellProtocolNoncellActual

open QCore.DescriptorCells
open QCore.DescriptorCellProtocol

/-! ## Verdict, protocol kind, call/sequence scenarios, and concrete outcomes -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether the declared protocol uses a record-wide guard or a per-end sentinel. -/
inductive ProtocolKind where
  | recordGuard
  | perEndSentinel
  deriving DecidableEq, Repr

/-- Abstract conformance scenarios for a record carrying a declared cell protocol. -/
inductive Scenario where
  /-- Passing a non-protocol member `&r->other` to an uncontracted helper. -/
  | noncellMemberToUncontracted
  /-- Passing a non-protocol member rooted at `r` (e.g. `r->evl`) to a
      cell-bearing call before the guard test. -/
  | noncellMemberToCellCall
  /-- Passing an unmodeled expression over `r` (e.g. `(char *)r + 4`) to a helper. -/
  | unmodeledRecordExpr
  /-- Releasing a protocol cell without first testing the declared guard. -/
  | unguardedCellRelease
  /-- Testing the guard and releasing protocol cells without restoring the guard. -/
  | unrestoredGuardAfterRelease
  /-- Calling an unframed helper with `&r->other` in the release window
      (after releasing protocol cells and before restoring the guard). -/
  | noncellMemberInReleaseWindow
  /-- Clean declared cell protocol: guard test -> cell release -> guard restore. -/
  | cleanProtocolTeardown
  deriving DecidableEq, Repr

/-- Concrete execution outcome for a scenario. -/
inductive ConcreteOutcome where
  /-- Protocol preserved; every released cell was guarded and the guard was restored. -/
  | ok
  /-- Uncontracted or unmodeled call may arbitrarily mutate the protocol record. -/
  | unknownEffect
  /-- Cell-bearing call rooted at the record conservatively established `reached`,
      blocking guard refinement. -/
  | reachedBlocked
  /-- Protocol cell released without proving the guard holds. -/
  | unguardedRelease
  /-- Record exited or reached an unframed call while its protocol was broken. -/
  | protocolBroken
  deriving DecidableEq, Repr

/-- Concrete semantics of each scenario on a protocol-bearing record. -/
def concreteOutcome : ProtocolKind → Scenario → ConcreteOutcome
  | _, .noncellMemberToUncontracted => .unknownEffect
  | .recordGuard, .noncellMemberToCellCall => .reachedBlocked
  | .perEndSentinel, .noncellMemberToCellCall => .unguardedRelease
  | _, .unmodeledRecordExpr => .unknownEffect
  | _, .unguardedCellRelease => .unguardedRelease
  | _, .unrestoredGuardAfterRelease => .protocolBroken
  | _, .noncellMemberInReleaseWindow => .protocolBroken
  | _, .cleanProtocolTeardown => .ok

/-- Gateway verdict assigned to each scenario by rules 38c / 38f / 38g. -/
def gatewayVerdict : ProtocolKind → Scenario → Verdict
  | _, .noncellMemberToUncontracted => .unknown
  | _, .noncellMemberToCellCall => .unknown
  | _, .unmodeledRecordExpr => .unknown
  | _, .unguardedCellRelease => .unknown
  | _, .unrestoredGuardAfterRelease => .unknown
  | _, .noncellMemberInReleaseWindow => .unknown
  | _, .cleanProtocolTeardown => .safe

/-! ## Host protocol-fact step for a cell-bearing call actual -/

/-- Host update on `state.cell_protocols` at a cell-bearing call (`apply` in
    `legacy_descriptor_cells.rs`):
    - For a record-guard protocol, any actual rooted at the record inserts
      `Fact.reached` if no fact is present.
    - For a per-end sentinel protocol, only an actual naming a cell of that
      group inserts `Fact.reached`; a non-cell actual leaves the fact unchanged
      (never fabricating a live or dead fact). -/
def applyCellCallActual (pk : ProtocolKind) (actualNamesProtocolCell : Bool)
    (current : Option Fact) : Option Fact :=
  match pk with
  | .recordGuard =>
    match current with
    | some f => some f
    | none => some reached
  | .perEndSentinel =>
    if actualNamesProtocolCell then
      match current with
      | some f => some f
      | none => some reached
    else
      current

/-! ## Negative fail-closed control theorems -/

/-- Passing a non-cell member `&r->other` to an uncontracted helper stays `unknown`. -/
theorem noncell_member_to_uncontracted_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .noncellMemberToUncontracted = .unknown := rfl

/-- Passing a non-cell member rooted at `r` to a cell-bearing call stays `unknown`. -/
theorem noncell_member_to_cell_call_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .noncellMemberToCellCall = .unknown := rfl

/-- Passing an unmodeled expression over `r` to a helper stays `unknown`. -/
theorem unmodeled_record_expr_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .unmodeledRecordExpr = .unknown := rfl

/-- Skipping the cell guard before releasing a protocol cell stays `unknown`. -/
theorem unguarded_cell_release_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .unguardedCellRelease = .unknown := rfl

/-- Releasing protocol cells without restoring the declared guard stays `unknown`. -/
theorem unrestored_guard_after_release_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .unrestoredGuardAfterRelease = .unknown := rfl

/-- Passing `&r->other` to an unframed helper in the release window stays `unknown`. -/
theorem noncell_member_in_release_window_is_unknown (pk : ProtocolKind) :
    gatewayVerdict pk .noncellMemberInReleaseWindow = .unknown := rfl

/-! ## Positive control theorem -/

/-- A clean declared cell protocol teardown executes cleanly and certifies `safe`. -/
theorem clean_protocol_teardown_is_safe (pk : ProtocolKind) :
    gatewayVerdict pk .cleanProtocolTeardown = .safe ∧
      concreteOutcome pk .cleanProtocolTeardown = .ok :=
  ⟨rfl, rfl⟩

/-! ## Master fail-closed soundness theorems -/

/-- Master fail-closed soundness: whenever the gateway certifies `safe`,
    concrete execution produces `ok`. -/
theorem soundness_fail_closed (pk : ProtocolKind) (sc : Scenario)
    (h : gatewayVerdict pk sc = .safe) :
    concreteOutcome pk sc = .ok := by
  cases pk <;> cases sc <;> simp [gatewayVerdict, concreteOutcome] at h ⊢

/-- Unknown/unmodeled effects are never certified `safe`. -/
theorem unknown_effect_is_never_safe (pk : ProtocolKind) (sc : Scenario)
    (h : concreteOutcome pk sc = .unknownEffect) :
    gatewayVerdict pk sc ≠ .safe := by
  cases pk <;> cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-- An unguarded release is never certified `safe`. -/
theorem unguarded_release_is_never_safe (pk : ProtocolKind) (sc : Scenario)
    (h : concreteOutcome pk sc = .unguardedRelease) :
    gatewayVerdict pk sc ≠ .safe := by
  cases pk <;> cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-- A broken protocol is never certified `safe`. -/
theorem protocol_broken_is_never_safe (pk : ProtocolKind) (sc : Scenario)
    (h : concreteOutcome pk sc = .protocolBroken) :
    gatewayVerdict pk sc ≠ .safe := by
  cases pk <;> cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-- A record blocked by `Fact.reached` is never certified `safe`. -/
theorem reached_blocked_is_never_safe (pk : ProtocolKind) (sc : Scenario)
    (h : concreteOutcome pk sc = .reachedBlocked) :
    gatewayVerdict pk sc ≠ .safe := by
  cases pk <;> cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-! ## Bridge to `QCore.DescriptorCellProtocol` -/

/-- For a record-guard protocol, a cell-bearing call with a non-cell actual
    rooted at the record inserts `Fact.reached` when no fact is present. -/
theorem bridge_record_guard_noncell_actual_inserts_reached :
    applyCellCallActual .recordGuard false none = some reached := rfl

/-- `Fact.reached` blocks any subsequent guard test from overriding the fact
    (`test` never replaces an existing fact). -/
theorem bridge_reached_blocks_subsequent_guard_test (live : Bool) (i : Nat) :
    test (applyCellCallActual .recordGuard false none) live i = some reached := rfl

/-- `Fact.reached` with an empty cell table never holds for any guard kind
    (it never silently validates or clears the protocol cell's state). -/
theorem bridge_reached_never_holds_on_empty_table (g : Guard) :
    holds g reached empty = false := by
  cases g <;> simp [holds, reached, allLive, noneLive, liveId, status, empty]

/-- Adopting any cell from `Fact.reached` on an empty table leaves the cell
    unrecorded (`none`), so a release there refuses undecided. -/
theorem bridge_reached_adopt_leaves_cell_unrecorded (k : Key) :
    (adopt reached empty k).2 k = none := by
  simp [adopt, reached, empty]

/-- For a per-end sentinel protocol, a non-cell actual at a cell-bearing call
    leaves an absent fact as `none` (never silently validating or clearing it). -/
theorem bridge_per_end_noncell_actual_preserves_none :
    applyCellCallActual .perEndSentinel false none = none := rfl

/-- Skipping the guard test before releasing cell `0` refuses `.undecided` in
    `QCore.DescriptorCellProtocol.run`. -/
theorem bridge_unguarded_release_refuses_undecided :
    run [.release 0] none empty = .undecided := rfl

/-- Releasing both cells after a live guard test without restoring the guard
    refuses `.broken` in `QCore.DescriptorCellProtocol.run`. -/
theorem bridge_unrestored_sentinel_refuses_broken :
    run [.testLive, .release 0, .release 1] none empty = .broken := rfl

/-- A clean guard test, release of both cells, and sentinel restore yields
    `.holds` in `QCore.DescriptorCellProtocol.run`. -/
theorem bridge_clean_protocol_holds :
    run [.testLive, .release 0, .release 1, .store 0 (-1)] none empty = .holds := rfl

end QCore.CellProtocolNoncellActual

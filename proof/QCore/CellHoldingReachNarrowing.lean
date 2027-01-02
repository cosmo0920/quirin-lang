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
import QCore.CellProtocolReleaseWindowFrames

/-!
# Cell-protocol holding-reach narrowing conformance boundary
(card `CELL-PROTOCOL-HOLDING-REACH-NARROWING`, gateway rules 38c / 38g)

Formalizes the fail-closed conformance boundary for reaching a record that
carries a declared descriptor-cell protocol (`quant cell`) outside versus
inside its release window, corresponding to:

* `crates/qcore-c-gateway/src/legacy_descriptor_cells.rs` (`touch`, `HostedFact::holds`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (contract-call `touch` hook:
  `names`, `releases`, `cell_numbers_only`, `frame_of`)
* `crates/gateway-rules/rule-38-descriptor-cells/src/frame.rs` (`Standing`, `Reading`, `window`)

Key invariants proved:
1. **Holding record reached by naming actual stays fail-closed**: passing the
   protocol record `r` to a non-framed call between the guard test and cell
   release invalidates (forgets) the holding protocol fact, so the subsequent
   release refuses fail-closed (`unknown`, never `safe`).
2. **Holding record reached by unread actual stays fail-closed**: passing an
   unread actual (such as `&r->other`) between the guard test and cell release
   also invalidates the holding fact and stays `unknown`.
3. **Uncontracted call in release window stays fail-closed**: calling an
   uncontracted helper inside the release window (after releasing protocol
   cells and before restoring the guard) stays `unknown` (never `safe`).
4. **Disjoint non-framed call in release window stays fail-closed**: inside
   the release window (`!hosted.holds(state)`), holding-reach narrowing is
   disabled — every non-`cell_numbers_only` contracted call reaches the record
   and requires a checked or accepted frame; without one it refuses `broken`
   (`unknown`, never `safe`).
5. **Disjoint contracted `Borrowed` call outside the release window preserves
   the protocol**: calling a contracted `Borrowed` helper on a disjoint
   unrelated parameter `other` before the guard-test/release sequence (or while
   the record is holding outside the release window) does not invalidate the
   record's holding cell state and certifies `safe`.
6. **Master fail-closed soundness**: whenever `gatewayVerdict` certifies
   `safe`, concrete execution produces `ok`.
-/

namespace QCore.CellHoldingReachNarrowing

open QCore.DescriptorCells
open QCore.DescriptorCellProtocol

/-! ## Verdict, scenarios, and concrete outcomes -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Abstract conformance scenarios for `CELL-PROTOCOL-HOLDING-REACH-NARROWING`. -/
inductive Scenario where
  /-- Passing the protocol record `r` to a non-framed contracted call between
      the guard test and cell release. -/
  | recordToNonFramedBetweenGuardAndRelease
  /-- Passing an unread actual (e.g. `&r->other`) to a non-framed call between
      the guard test and cell release. -/
  | unreadActualBetweenGuardAndRelease
  /-- Calling an uncontracted helper inside the release window (after cell
      release and before restoring the guard). -/
  | uncontractedInReleaseWindow
  /-- Calling a non-framed contracted helper on a disjoint parameter `other`
      inside the release window. -/
  | disjointNonFramedInReleaseWindow
  /-- Calling a contracted `Borrowed` helper on a disjoint unrelated parameter
      `other` before the guard-test/release sequence. -/
  | disjointBorrowedBeforeGuard
  /-- Calling a contracted `Borrowed` helper on a disjoint unrelated parameter
      `other` between the guard test and cell release (while `r` holds). -/
  | disjointBorrowedWhileHolding
  deriving DecidableEq, Repr

/-- Concrete execution outcome for a scenario. -/
inductive ConcreteOutcome where
  /-- Protocol preserved; every released cell was guarded and the guard was restored. -/
  | ok
  /-- The call reached the holding record and invalidated its guard fact before release. -/
  | factInvalidated
  /-- An uncontracted call occurred inside the release window. -/
  | uncontractedInWindow
  /-- A non-framed call occurred inside the release window while the protocol was broken. -/
  | windowBroken
  deriving DecidableEq, Repr

/-- Concrete semantics of each scenario. -/
def concreteOutcome : Scenario → ConcreteOutcome
  | .recordToNonFramedBetweenGuardAndRelease => .factInvalidated
  | .unreadActualBetweenGuardAndRelease => .factInvalidated
  | .uncontractedInReleaseWindow => .uncontractedInWindow
  | .disjointNonFramedInReleaseWindow => .windowBroken
  | .disjointBorrowedBeforeGuard => .ok
  | .disjointBorrowedWhileHolding => .ok

/-- Gateway verdict assigned to each scenario by rules 38c / 38g. -/
def gatewayVerdict : Scenario → Verdict
  | .recordToNonFramedBetweenGuardAndRelease => .unknown
  | .unreadActualBetweenGuardAndRelease => .unknown
  | .uncontractedInReleaseWindow => .unknown
  | .disjointNonFramedInReleaseWindow => .unknown
  | .disjointBorrowedBeforeGuard => .safe
  | .disjointBorrowedWhileHolding => .safe

/-! ## Operational mirror of `legacy_descriptor_cells.rs::touch` -/

/-- Result of `legacy_descriptor_cells.rs::touch` on a single active protocol
    fact at a non-releasing contracted call. -/
inductive TouchResult where
  /-- The protocol fact is preserved across the call. -/
  | preserved (f : Fact)
  /-- The holding fact is forgotten because the call may reach the record. -/
  | forgotten
  /-- Inside the release window, a declared-only frame holds the call (`Pending`). -/
  | held
  /-- Inside the release window, the call refuses fail-closed (`broken` or `frameRefuted`). -/
  | refused

/-- Mirror of `legacy_descriptor_cells.rs::touch` for a non-releasing
    contracted call on a record with active fact `f`:
    - Outside the release window (`holding = true`), the call reaches the
      record iff `mayReach = true`, forgetting `f` when reached and preserving
      `f` otherwise.
    - Inside the release window (`holding = false`), the call reaches the
      record whenever `!cellNumbersOnly` (regardless of `mayReach`), and only a
      checked or accepted frame (`window st = .pass`) preserves `f`. -/
def touchContractCall (holding mayReach cellNumbersOnly : Bool)
    (st : QCore.CellProtocolReleaseWindowFrames.Standing) (f : Fact) : TouchResult :=
  if mayReach || (!holding && !cellNumbersOnly) then
    if holding then
      .forgotten
    else
      match QCore.CellProtocolReleaseWindowFrames.window st with
      | .pass => .preserved f
      | .held => .held
      | .broken => .refused
      | .frameRefuted => .refused
  else
    .preserved f

/-! ## Negative fail-closed control theorems -/

/-- Passing the protocol record `r` to a non-framed call between the guard test
    and cell release stays `unknown`. -/
theorem record_to_nonframed_between_guard_and_release_is_unknown :
    gatewayVerdict .recordToNonFramedBetweenGuardAndRelease = .unknown := rfl

/-- Passing an unread actual between the guard test and cell release stays `unknown`. -/
theorem unread_actual_between_guard_and_release_is_unknown :
    gatewayVerdict .unreadActualBetweenGuardAndRelease = .unknown := rfl

/-- Calling an uncontracted helper inside the release window stays `unknown`. -/
theorem uncontracted_in_release_window_is_unknown :
    gatewayVerdict .uncontractedInReleaseWindow = .unknown := rfl

/-- Calling a non-framed contracted helper on a disjoint object inside the
    release window stays `unknown`. -/
theorem disjoint_nonframed_in_release_window_is_unknown :
    gatewayVerdict .disjointNonFramedInReleaseWindow = .unknown := rfl

/-! ## Positive control theorems -/

/-- Calling a contracted `Borrowed` helper on a disjoint unrelated parameter
    before the guard-test/release sequence preserves the protocol and certifies `safe`. -/
theorem disjoint_borrowed_before_guard_is_safe :
    gatewayVerdict .disjointBorrowedBeforeGuard = .safe ∧
      concreteOutcome .disjointBorrowedBeforeGuard = .ok :=
  ⟨rfl, rfl⟩

/-- Calling a contracted `Borrowed` helper on a disjoint unrelated parameter
    while holding (outside the release window) preserves the protocol and certifies `safe`. -/
theorem disjoint_borrowed_while_holding_is_safe :
    gatewayVerdict .disjointBorrowedWhileHolding = .safe ∧
      concreteOutcome .disjointBorrowedWhileHolding = .ok :=
  ⟨rfl, rfl⟩

/-! ## Master fail-closed soundness theorems -/

/-- Master fail-closed soundness: whenever the gateway certifies `safe`,
    concrete execution produces `ok`. -/
theorem soundness_fail_closed (sc : Scenario)
    (h : gatewayVerdict sc = .safe) :
    concreteOutcome sc = .ok := by
  cases sc <;> simp [gatewayVerdict, concreteOutcome] at h ⊢

/-- An invalidated holding fact is never certified `safe`. -/
theorem invalidated_fact_is_never_safe (sc : Scenario)
    (h : concreteOutcome sc = .factInvalidated) :
    gatewayVerdict sc ≠ .safe := by
  cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-- An uncontracted call in the release window is never certified `safe`. -/
theorem uncontracted_in_window_is_never_safe (sc : Scenario)
    (h : concreteOutcome sc = .uncontractedInWindow) :
    gatewayVerdict sc ≠ .safe := by
  cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-- A broken release-window call is never certified `safe`. -/
theorem window_broken_is_never_safe (sc : Scenario)
    (h : concreteOutcome sc = .windowBroken) :
    gatewayVerdict sc ≠ .safe := by
  cases sc <;> simp [concreteOutcome, gatewayVerdict] at h ⊢

/-! ## Structural parity theorems for `touchContractCall` -/

/-- Outside the release window (`holding = true`), an unrelated contracted call
    (`mayReach = false`) preserves the record's holding fact regardless of frame standing. -/
theorem touch_holding_disjoint_preserves_fact (cellNumbersOnly : Bool)
    (st : QCore.CellProtocolReleaseWindowFrames.Standing) (f : Fact) :
    touchContractCall true false cellNumbersOnly st f = .preserved f := rfl

/-- Outside the release window (`holding = true`), a contracted call that names
    the record (`mayReach = true`) forgets the holding fact. -/
theorem touch_holding_naming_record_forgets_fact (cellNumbersOnly : Bool)
    (st : QCore.CellProtocolReleaseWindowFrames.Standing) (f : Fact) :
    touchContractCall true true cellNumbersOnly st f = .forgotten := rfl

/-- Inside the release window (`holding = false`), even a disjoint call
    (`mayReach = false`, `cellNumbersOnly = false`) with no frame (`.absent`)
    refuses fail-closed. -/
theorem touch_window_disjoint_absent_frame_refuses (f : Fact) :
    touchContractCall false false false .absent f = .refused := rfl

/-- Inside the release window (`holding = false`), a disjoint call with only a
    declared unestablished frame (`.declared`) is held (`Pending`, never preserved). -/
theorem touch_window_disjoint_declared_frame_is_held (f : Fact) :
    touchContractCall false false false .declared f = .held := rfl

/-- Inside the release window (`holding = false`), a disjoint call with a
    refuted frame (`.refuted`) refuses fail-closed. -/
theorem touch_window_disjoint_refuted_frame_refuses (f : Fact) :
    touchContractCall false false false .refuted f = .refused := rfl

/-- Inside the release window (`holding = false`), a call handed only the
    record's own cell numbers (`cellNumbersOnly = true`, `mayReach = false`)
    preserves the fact. -/
theorem touch_window_cell_numbers_only_preserves_fact
    (st : QCore.CellProtocolReleaseWindowFrames.Standing) (f : Fact) :
    touchContractCall false false true st f = .preserved f := rfl

/-! ## Bridge theorems to `QCore.DescriptorCellProtocol` -/

/-- Once a holding fact is forgotten (`none`), a subsequent cell release refuses
    `.undecided` in `QCore.DescriptorCellProtocol.run`. -/
theorem bridge_forgotten_fact_then_release_refuses_undecided :
    run [.release 0] none empty = .undecided := rfl

/-- A call reaching the record between `.testLive` and `.close 0` invalidates
    the guard fact, causing `.close 0` to refuse `.undecided` in
    `QCore.CellProtocolReleaseWindowFrames.run`. -/
theorem bridge_holding_call_invalidates_and_blocks_release :
    QCore.CellProtocolReleaseWindowFrames.run
      ⟨.positive, some QCore.CellResultSet.fromOne, some QCore.CellResultSet.absZero⟩
      [.s .testLive, .s .call, .s (.close 0)] none QCore.CellProtocolPerEnd.empty false false =
      .undecided := rfl

/-- An unframed call inside the release window (after `.close 0` and before
    restoring the guard) refuses `.broken` in
    `QCore.CellProtocolReleaseWindowFrames.run`. -/
theorem bridge_release_window_unframed_call_refuses_broken :
    QCore.CellProtocolReleaseWindowFrames.run
      ⟨.positive, some QCore.CellResultSet.fromOne, some QCore.CellResultSet.absZero⟩
      [.s .testLive, .s (.close 0), .f .absent] none QCore.CellProtocolPerEnd.empty false false =
      .broken := rfl

/-- Preserving the protocol through guard test, cell release, and guard restore
    yields `.holds` in `QCore.DescriptorCellProtocol.run`. -/
theorem bridge_preserved_protocol_teardown_holds :
    run [.testLive, .release 0, .release 1, .store 0 (-1)] none empty = .holds := rfl

end QCore.CellHoldingReachNarrowing

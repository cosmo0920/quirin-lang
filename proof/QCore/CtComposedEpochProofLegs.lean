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

import QCore.EpochSourceLowering
import QCore.RegionCreditJoins
import QCore.RegionJoinsLoan

/-!
# CTP-5 — Composed-epoch route proof legs (`CT22`, `CT23`, `CT25`)

Route (b) binding: binds the published `ComposedEpochTasksV1` credit-recovery
splits, parent-local region cleanup quantities, read-loan expiry, and error-arm
refusals to `QCore.EpochSourceLowering`, `QCore.RegionCreditJoins`, and
`QCore.RegionJoinsLoan`.

`CT24` is WITHDRAWN (constraint 25) and is intentionally absent from this module.

The named Rust runners live in `compiler/tests/ct_composed_epoch_proof_legs.rs`
and derive every published quantity from each case's own
`compiler/tests/fixtures/ct/CT<N>/case.qr` through the real compiler pipeline.
-/

namespace QCore.CtComposedEpochProofLegs

open QCore.EpochSourceLowering
open QCore.ErrorRegion
open QCore.QuantRegionSource
open QCore.RegionCreditJoins
open QCore.RegionJoinsLoan

def DIGEST_SEED : Nat := 1469598103934665603
def DIGEST_MUL : Nat := 1000003
def DIGEST_MOD : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * DIGEST_MUL + x + 1) % DIGEST_MOD) DIGEST_SEED

def boolBit (b : Bool) : Nat := if b then 1 else 0

-- ---------------------------------------------------------------------------
-- CT22 — Quant opening discards parent-local unused credit after joins
-- ---------------------------------------------------------------------------

def ct22Arm : Arm := ⟨4096, 100, bothEdges, none⟩
def ct22ParentEvents : List ParentEvent := [.spawn 1, .join 1]
def ct22RegionBody : List ParentStmt := [.credit 5, .effort 2]

def ct22PublishedFigures : List Nat :=
  [ grantedBytes [ct22Arm]
  , grantedEffort [ct22Arm]
  , restoredTotalBytes [ct22Arm]
  , restoredTotalEffort [ct22Arm]
  , spentTotalBytes [ct22Arm]
  , spentTotalEffort [ct22Arm]
  , (parentRemainderFrom 0 ct22RegionBody).getD 0
  , (duties (ct22RegionBody.map RegionCreditJoins.embed)).length
  , (live ct22ParentEvents).length
  ]

theorem ct22_credit_split_conserved :
    PlanAdmitted [ct22Arm] ∧
      restoredTotalBytes [ct22Arm] + spentTotalBytes [ct22Arm] = grantedBytes [ct22Arm] ∧
      restoredTotalEffort [ct22Arm] + spentTotalEffort [ct22Arm] = grantedEffort [ct22Arm] := by
  have hadm : PlanAdmitted [ct22Arm] := by decide
  obtain ⟨hb, he⟩ := an_admitted_plan_conserves_the_granted_total hadm
  exact ⟨hadm, hb, he⟩

theorem ct22_no_child_live_at_opening :
    live ct22ParentEvents = [] :=
  the_sequential_spawn_join_discipline_leaves_no_child [1]

theorem ct22_opening_discards_parent_local_remainder
    (region : RegionName) (error : ErrorName) (baseline : Ledger) :
    parentRemainderFrom 0 ct22RegionBody = some 3 ∧
      discharge (.opened (parentPack region error baseline ct22RegionBody 3)) =
        some
          { ledger := baseline
            cleanupTrace := []
            abandonedCredit := 3
            capability := .consumed } :=
  ⟨by decide, the_opening_abandons_exactly_the_parents_remainder region error baseline ct22RegionBody 3⟩

theorem ct22_region_erases :
    emittedAcquisitions (ct22RegionBody.map RegionCreditJoins.embed) = [] ∧
      emittedReleases (ct22RegionBody.map RegionCreditJoins.embed) [.discharge 0] = [] :=
  the_region_erases_from_the_task_program ct22RegionBody 0

theorem ct22_before_join_control_has_live_child :
    live [.spawn 1] = [1] := by decide

theorem ct22_spent_out_control_abandons_zero :
    parentRemainderFrom 0 [.credit 5, .effort 5] = some 0 := by decide

theorem ct22_composed_digest : mixNats ct22PublishedFigures = 5741356749819928269 := by decide

-- ---------------------------------------------------------------------------
-- CT23 — Reject: parent abandons child-owned credit during its own error (Q635)
-- ---------------------------------------------------------------------------

def ct23Arm : Arm := ⟨4096, 100, bothEdges, some .abandoned⟩

def ct23RefusalFigures : List Nat :=
  [ ct23Arm.creditBytes
  , ct23Arm.creditEffort
  , boolBit ct23Arm.edges.creationFailure
  , boolBit ct23Arm.edges.joinFailure
  , boolBit (ct23Arm.declared == some .abandoned)
  , 635
  ]

theorem ct23_abandoning_plan_refused :
    planAdmits [ct23Arm] = false :=
  a_plan_with_an_abandoned_arm_is_not_admitted (List.mem_cons_self ..) rfl

theorem ct23_restored_control_admitted :
    PlanAdmitted [restoredArm] ∧
      restoredTotalBytes [restoredArm] = 4096 ∧
      spentTotalBytes [restoredArm] = 0 := by
  refine ⟨by decide, by decide, by decide⟩

theorem ct23_partial_control_conserved :
    PlanAdmitted [partialArm] ∧
      restoredTotalBytes [partialArm] + spentTotalBytes [partialArm] = grantedBytes [partialArm] := by
  have hadm : PlanAdmitted [partialArm] := by decide
  exact ⟨hadm, (an_admitted_plan_conserves_the_granted_total hadm).1⟩

theorem ct23_minted_control_refused :
    planAdmits [mintedBytesArm] = false := by decide

theorem ct23_refusal_digest : mixNats ct23RefusalFigures = 805180191349546109 := by decide

-- ---------------------------------------------------------------------------
-- CT25 — Cleanup destroys owner after joins and loan expiry
-- ---------------------------------------------------------------------------

def ct25Arm : Arm := ⟨4096, 100, bothEdges, none⟩
def ct25ParentEvents : List ParentEvent := [.spawn 1, .join 1]
def ct25RegionBody : List LoanStmt := [.adopt 1, .credit 5, .effort 2]
def ct25Capture : LoanCapture := .read

def ct25CustodyInitial : QCore.ReadLoan.Custody :=
  fun r => if r == 1 then some (.owned 0) else none

def ct25PublishedFigures : List Nat :=
  [ grantedBytes [ct25Arm]
  , grantedEffort [ct25Arm]
  , restoredTotalBytes [ct25Arm]
  , restoredTotalEffort [ct25Arm]
  , spentTotalBytes [ct25Arm]
  , spentTotalEffort [ct25Arm]
  , (remainder (ct25RegionBody.map RegionJoinsLoan.embed)).getD 0
  , (duties (ct25RegionBody.map RegionJoinsLoan.embed)).length
  , boolBit (ct25Capture == .read)
  , (live ct25ParentEvents).length
  ]

theorem ct25_credit_split_conserved :
    PlanAdmitted [ct25Arm] ∧
      restoredTotalBytes [ct25Arm] + spentTotalBytes [ct25Arm] = grantedBytes [ct25Arm] ∧
      restoredTotalEffort [ct25Arm] + spentTotalEffort [ct25Arm] = grantedEffort [ct25Arm] := by
  have hadm : PlanAdmitted [ct25Arm] := by decide
  obtain ⟨hb, he⟩ := an_admitted_plan_conserves_the_granted_total hadm
  exact ⟨hadm, hb, he⟩

theorem ct25_loan_refuses_release_and_join_restores_destruction
    (region : RegionName) (error : ErrorName) (baseline : Ledger) :
    ∃ reserved lent closed : QCore.ReadLoan.Custody,
      QCore.ReadLoan.reserve ct25CustodyInitial 1 0 1 = some reserved ∧
      QCore.ReadLoan.commit reserved 1 0 1 1 = some lent ∧
      QCore.ReadLoan.release lent 1 0 = none ∧
      QCore.ReadLoan.closeLoan lent 1 0 1 = some closed ∧
      (QCore.ReadLoan.release closed 1 0).isSome ∧
      discharge (.opened (loanPack region error baseline ct25RegionBody 3)) =
        some
          { ledger := baseline
            cleanupTrace := [1]
            abandonedCredit := 3
            capability := .consumed } := by
  cases hres : QCore.ReadLoan.reserve ct25CustodyInitial 1 0 1 with
  | none =>
      simp [QCore.ReadLoan.reserve, QCore.ReadLoan.canUseExclusively, ct25CustodyInitial] at hres
  | some reserved =>
      have hres_at : reserved 1 = some (.reserved 1) := by
        simp [QCore.ReadLoan.reserve, QCore.ReadLoan.canUseExclusively, ct25CustodyInitial] at hres
        rw [← hres]
        rfl
      cases hcom : QCore.ReadLoan.commit reserved 1 0 1 1 with
      | none =>
          simp [QCore.ReadLoan.commit, hres_at] at hcom
      | some lent =>
          have hlent : lent 1 = some (.loaned 0 1) := by
            simp [QCore.ReadLoan.commit, hres_at] at hcom
            rw [← hcom]
            rfl
          cases hclose : QCore.ReadLoan.closeLoan lent 1 0 1 with
          | none =>
              simp [QCore.ReadLoan.closeLoan, hlent] at hclose
          | some closed =>
              have hrel_none : QCore.ReadLoan.release lent 1 0 = none :=
                a_live_share_refuses_the_destruction lent hlent 0
              have hrel_some : (QCore.ReadLoan.release closed 1 0).isSome :=
                the_loan_expires_at_the_join hclose
              exact ⟨reserved, lent, closed, rfl, hcom, hrel_none, hclose, hrel_some, rfl⟩

theorem ct25_adopted_then_dropped_control_erases_duty :
    duties ([LoanStmt.adopt 1, .drop 1, .credit 5, .effort 2].map RegionJoinsLoan.embed) = [] :=
  an_adopted_owner_released_in_the_body_erases_its_duty

theorem ct25_composed_digest : mixNats ct25PublishedFigures = 9348389816890820980 := by decide

end QCore.CtComposedEpochProofLegs

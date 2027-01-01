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

import QCore.ConditionAcquisition
import QCore.CallInstantiation

/-!
# Condition-call assignment admission (card W44-CONDITION-CALL-ASSIGNMENT)

The abstract rule implemented by
`crates/qcore-c-gateway/src/condition_call_assignment.rs` and hooked into
`crates/qcore-c-gateway/src/legacy_condition_desugar.rs`.

## Scope

Extends condition-call assignment `(DEST = CALL(...))` beyond plain declared
automatic locals to admit additional safe non-custody destinations for
**resource-free** call results only:

* `local`: declared scalar, single-level pointer, or opaque (`void *` / typedef)
  automatic local (preserving CG04's split acquisition on locals);
* `nonCustodyFormal`: declared scalar or pointer formal parameter that is not
  protected, fixed, own-out, or a descriptor name (resource-free results only);
* `typedScalarDeref` (`*out`) and `typedScalarMember` (`p->f`, `s.f`, `(&s)->f`,
  `p[i].f`) for strictly `ResultClass.none` call results.

## Fail-closed invariants

* Any destination re-read elsewhere in the same leaf (`reread = true`) refuses
  unconditionally (C11 6.5p2 unsequenced read/write).
* `unionOrUntyped` and `custodyFormal` destinations refuse unconditionally.
* `descriptor` destinations refuse every resource-free result and every non-sentinel
  split.
* Non-local destinations (`nonCustodyFormal`, `typedScalarDeref`,
  `typedScalarMember`) never admit a custody/owned call result (`owned`,
  `reallocated`, `removed`, `arenaOrOwned`), even when a split is present.
* Scalar deref/member stores admit only `ResultClass.none`, emit the base
  dereference obligation when storing through a pointer, and replace the
  assignment group by a neutral scalar literal in the residual so neither
  branch edge fabricates a custody refinement.
-/

namespace QCore.ConditionCallAssignment

open QCore.CallInstantiation (ResultClass)

/-- Classification of the left-hand side `DEST` of `(DEST = CALL(...))`. -/
inductive DestinationKind where
  | local
  | nonCustodyFormal
  | typedScalarDeref
  | typedScalarMember
  | custodyFormal
  | descriptor
  | unionOrUntyped
  deriving DecidableEq, Repr

/-- Admission decision for one `(DEST = CALL(...))` condition operand. -/
inductive Decision where
  | admitLocal
  | admitFormal
  | admitScalarStore
  | refuseShape
  | refuseDestination
  | refuseCustodyResult
  deriving DecidableEq, Repr

def Decision.isAdmitted : Decision → Bool
  | .admitLocal => true
  | .admitFormal => true
  | .admitScalarStore => true
  | .refuseShape => false
  | .refuseDestination => false
  | .refuseCustodyResult => false

/-- Mirrors `condition_call_assignment::decide` in Rust row for row. -/
def decide (dest : DestinationKind) (res : ResultClass)
    (hasSplit : Bool) (sentinelSplit : Bool) (reread : Bool) : Decision :=
  if dest == .unionOrUntyped then
    .refuseShape
  else if reread then
    .refuseDestination
  else
    match dest with
    | .unionOrUntyped => .refuseShape
    | .custodyFormal => .refuseDestination
    | .descriptor =>
        if sentinelSplit && !res.resourceFree then .admitLocal else .refuseDestination
    | .local =>
        if res.resourceFree || hasSplit then .admitLocal else .refuseCustodyResult
    | .nonCustodyFormal =>
        if res.resourceFree then .admitFormal else .refuseCustodyResult
    | .typedScalarDeref | .typedScalarMember =>
        if res == .none then .admitScalarStore else .refuseCustodyResult

/-- Shared vector table matching `VECTORS` in `condition_call_assignment.rs`. -/
def vectors : List (DestinationKind × ResultClass × Bool × Bool × Bool × Decision) := [
  -- Plain / opaque locals
  (.local, .none, false, false, false, .admitLocal),
  (.local, .derived, false, false, false, .admitLocal),
  (.local, .owned, true, false, false, .admitLocal),
  (.local, .owned, false, false, false, .refuseCustodyResult),
  (.local, .none, false, false, true, .refuseDestination),
  -- Non-custody formals
  (.nonCustodyFormal, .none, false, false, false, .admitFormal),
  (.nonCustodyFormal, .derived, false, false, false, .admitFormal),
  (.nonCustodyFormal, .owned, true, false, false, .refuseCustodyResult),
  (.nonCustodyFormal, .reallocated, true, false, false, .refuseCustodyResult),
  (.nonCustodyFormal, .none, false, false, true, .refuseDestination),
  -- Typed scalar deref & member
  (.typedScalarDeref, .none, false, false, false, .admitScalarStore),
  (.typedScalarDeref, .derived, false, false, false, .refuseCustodyResult),
  (.typedScalarDeref, .owned, true, false, false, .refuseCustodyResult),
  (.typedScalarDeref, .none, false, false, true, .refuseDestination),
  (.typedScalarMember, .none, false, false, false, .admitScalarStore),
  (.typedScalarMember, .derived, false, false, false, .refuseCustodyResult),
  (.typedScalarMember, .owned, true, false, false, .refuseCustodyResult),
  (.typedScalarMember, .none, false, false, true, .refuseDestination),
  -- Fail-closed destinations
  (.custodyFormal, .none, false, false, false, .refuseDestination),
  (.descriptor, .none, false, false, false, .refuseDestination),
  (.descriptor, .owned, true, true, false, .admitLocal),
  (.unionOrUntyped, .none, false, false, false, .refuseShape)
]

theorem vectors_hold :
    vectors.all (fun (d, r, s, sent, rr, exp) => decide d r s sent rr == exp) = true := by
  decide

/-! ## Fail-closed soundness properties -/

theorem reread_always_refuses (dest : DestinationKind) (res : ResultClass)
    (hasSplit sentinelSplit : Bool) :
    (decide dest res hasSplit sentinelSplit true).isAdmitted = false := by
  cases dest <;> cases res <;> cases hasSplit <;> cases sentinelSplit <;> rfl

theorem union_or_untyped_always_refuses (res : ResultClass)
    (hasSplit sentinelSplit reread : Bool) :
    decide .unionOrUntyped res hasSplit sentinelSplit reread = .refuseShape := by
  cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;> rfl

theorem custody_formal_always_refuses (res : ResultClass)
    (hasSplit sentinelSplit reread : Bool) :
    decide .custodyFormal res hasSplit sentinelSplit reread = .refuseDestination := by
  cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;> rfl

theorem descriptor_refuses_resource_free (res : ResultClass) (hfree : res.resourceFree = true)
    (hasSplit sentinelSplit reread : Bool) :
    decide .descriptor res hasSplit sentinelSplit reread = .refuseDestination := by
  cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;>
    simp_all [decide, ResultClass.resourceFree]

theorem non_local_never_admits_custody_result (dest : DestinationKind)
    (hdest : dest = .nonCustodyFormal ∨ dest = .typedScalarDeref ∨ dest = .typedScalarMember)
    (res : ResultClass) (hcustody : res.resourceFree = false)
    (hasSplit sentinelSplit reread : Bool) :
    (decide dest res hasSplit sentinelSplit reread).isAdmitted = false := by
  rcases hdest with rfl | rfl | rfl <;>
    cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;>
    simp_all [decide, Decision.isAdmitted, ResultClass.resourceFree]

theorem scalar_store_only_for_none_result (dest : DestinationKind)
    (hdest : dest = .typedScalarDeref ∨ dest = .typedScalarMember)
    (res : ResultClass) (hasSplit sentinelSplit reread : Bool)
    (hadmit : (decide dest res hasSplit sentinelSplit reread).isAdmitted = true) :
    res = .none ∧ reread = false ∧
      decide dest res hasSplit sentinelSplit reread = .admitScalarStore := by
  rcases hdest with rfl | rfl <;>
    cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;>
    simp_all [decide, Decision.isAdmitted]

theorem formal_admission_is_resource_free (dest : DestinationKind) (res : ResultClass)
    (hasSplit sentinelSplit reread : Bool)
    (hform : decide dest res hasSplit sentinelSplit reread = .admitFormal) :
    dest = .nonCustodyFormal ∧ res.resourceFree = true ∧ reread = false := by
  cases dest <;> cases res <;> cases hasSplit <;> cases sentinelSplit <;> cases reread <;>
    simp_all [decide, ResultClass.resourceFree]

/-! ## Scalar-store lowering and neutral residual model -/

/-- Abstract base liveness at a scalar store destination. -/
inductive BaseState where
  | live
  | deadOrNull
  deriving DecidableEq, Repr

/-- Outcome of lowering a scalar store `(DEST = CALL(...))` after the call. -/
inductive StoreOutcome where
  | ok
  | derefFault
  deriving DecidableEq, Repr

/-- Pointer-based stores (`*out`, `p->f`) check base liveness; direct local
    record stores (`s.f`, `(&s)->f`) dereference no pointer. -/
def checkScalarStore (throughPointer : Bool) (base : BaseState) : StoreOutcome :=
  if throughPointer then
    match base with
    | .live => .ok
    | .deadOrNull => .derefFault
  else
    .ok

theorem pointer_scalar_store_catches_dead_or_null_base :
    checkScalarStore true .deadOrNull = .derefFault := by
  rfl

theorem pointer_scalar_store_admits_live_base :
    checkScalarStore true .live = .ok := by
  rfl

/-- Neutral residual split: replacing a scalar-store assignment group by `0`
    leaves both true and false branch edges with the exact post-store custody
    state (no fabricated ownership or nullness refinement). -/
def neutralBranchStates (postStore : α) : α × α := (postStore, postStore)

theorem neutral_residual_preserves_both_edges (postStore : α) :
    (neutralBranchStates postStore).1 = postStore ∧
      (neutralBranchStates postStore).2 = postStore := by
  exact ⟨rfl, rfl⟩

/-- Backward compatibility: every plain-local case admitted before this card
    is still admitted as `admitLocal`. -/
theorem local_rule_preserved (res : ResultClass) (hasSplit sentinelSplit : Bool)
    (hprev : res.resourceFree = true ∨ hasSplit = true) :
    decide .local res hasSplit sentinelSplit false = .admitLocal := by
  cases res <;> cases hasSplit <;> cases sentinelSplit <;>
    simp_all [decide, ResultClass.resourceFree]

end QCore.ConditionCallAssignment

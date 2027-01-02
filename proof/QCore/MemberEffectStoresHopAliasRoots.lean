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

import QCore.MemberHandoff

/-!
# Fail-closed refusal of pointer-hop and local-alias hand-off roots
(card `MEMBER-EFFECT-STORES-HOP-AND-ALIAS-ROOTS`)

Abstract boundary model of gateway rule 38k's root and place-shape gate in
`crates/qcore-c-gateway/src/member_handoff.rs` (`decide`, `Reason::LocalAliasOfFormal`,
`Reason::PlaceShape`) and `crates/qcore-c-gateway/src/legacy_member_handoff.rs`
(`member_handoff_statement`, `member_handoff_reading`, `setter_handoff_statement`).

## The soundness boundary

Under rule 38k (`QCore.MemberHandoff`), a store `P->F… = V` of an owned call
result or local acquisition is admitted as a custody hand-off under the stated
premise `mes_caller_slot` **only** when:

1. **Formal root (`#mes_formal_root()`):** the store's root is directly an
   unrebound formal parameter (`ParmVarDecl`), never a local alias of a formal
   (`struct S *a = p; a->slot = q_alloc()`) or a cast local alias
   (`struct cmt_map *map = (struct cmt_map *)context; map->unit = value`).
2. **Direct single-hop ordinary member path (`#mes_in(#mes_place,#mes_parent)`):**
   the destination path begins with exactly one `->` dereference on the formal
   followed solely by zero or more `.` embedded ordinary struct member steps
   (`p->slot`, `p->in.slot`). Any pointer hop below the formal
   (`p->inner->slot = q_alloc()`), indexed element hop
   (`reply_tags->Topics[TopicIdx].Partitions = rd_calloc(..)`), union member,
   or bit-field is refused fail-closed (`!#mes_in(#mes_place,#mes_parent)`).

When either condition fails:

* `decide` returns `some .localAliasOfFormal` or `some .placeShape` (never `none`);
* the body's custody obligation for the stored value is **not** discharged
  (`obligationAfter = true`);
* the store node stays `Unknown` (never `Safe`), and any function row holding
  it stays `Unknown`;
* pure rule-70 setter calls with a local-alias root or pointer-hop destination
  likewise fall back fail-closed to `.fallback` (`Unknown`).

Positive controls verify that:

* direct single-hop formal hand-offs (`p->slot = q_alloc()`,
  `p->in.slot = q_alloc()`) admit under `mes_caller_slot` and discharge the
  stored value's obligation;
* a direct owned allocation released cleanly with `q_free` (no hand-off store)
  certifies `Safe` without needing `mes_caller_slot`.

## Scope and trust boundary

This module proves properties of the abstract decision boundary over
`QCore.MemberHandoff`. Correspondence between `StorePlace` / `toHandoffFacts`
and the lexical + Clang AST readers in `legacy_member_handoff.rs` is
maintained by review (trust boundary 28).
-/

namespace QCore.MemberEffectStoresHopAliasRoots

open QCore.MemberHandoff (Facts Reason Status ValueKind SetterCallFacts SetterDecision
  Row admits obligationAfter nodeStatus status premise carry publishes
  admitting decideSetter setterTrackedStatus)

/-- Member storage class for a struct/union field step (mirrors
`union_bitfield::MemberStorage`). -/
inductive MemberStorage where
  | ordinary
  | unionMember
  | bitfield
  deriving DecidableEq, Repr

/-- Root expression of a candidate hand-off store destination. -/
inductive StoreRoot where
  | formalParam (name : String)
  | localAliasOfFormal (localName formalName : String)
  | castLocalAliasOfFormal (localName formalName : String)
  | trackedLocal (name : String)
  | globalOrOther
  deriving DecidableEq, Repr

/-- One access step in a destination path below the root. -/
inductive PathStep where
  | arrow (field : String) (storage : MemberStorage)
  | dot (field : String) (storage : MemberStorage)
  | subscript
  deriving DecidableEq, Repr

/-- Destination place of a candidate member-effect store. -/
structure StorePlace where
  root : StoreRoot
  steps : List PathStep
  deriving DecidableEq, Repr

/-- `#mes_formal_root()`: true iff the store's root is directly a formal
parameter (`ParmVarDecl`), never a local alias or other variable. -/
def isFormalRoot : StoreRoot → Bool
  | .formalParam _ => true
  | .localAliasOfFormal _ _ => false
  | .castLocalAliasOfFormal _ _ => false
  | .trackedLocal _ => false
  | .globalOrOther => false

/-- Whether a single tail step (after the leading `->`) is an ordinary
embedded `.` member step. -/
def isOrdinaryDotStep : PathStep → Bool
  | .dot _ .ordinary => true
  | _ => false

/-- `#mes_in(#mes_place,#mes_parent)`: true iff the path is non-empty, starts
with an ordinary `->` on the root, and continues only through ordinary
embedded `.` struct members (no second pointer hop, no array subscript, no
union/bit-field). -/
def isDirectSingleHopPlace : List PathStep → Bool
  | .arrow _ .ordinary :: rest => rest.all isOrdinaryDotStep
  | _ => false

/-- Whether a step introduces a pointer or indexed hop past the first `->`. -/
def isHopStep : PathStep → Bool
  | .arrow _ _ => true
  | .subscript => true
  | .dot _ _ => false

/-- Whether a path contains a pointer or indexed hop below the leading step
(e.g. `p->inner->slot` or `p->items[idx].slot`). -/
def hasExtraPointerHop : List PathStep → Bool
  | _ :: rest => rest.any isHopStep
  | [] => false

/-- Project a `StorePlace` onto `QCore.MemberHandoff.Facts`, keeping all other
conditions from `base`. -/
def toHandoffFacts (p : StorePlace) (base : Facts) : Facts :=
  { base with
    formalRoot := isFormalRoot p.root
    placeShape := isDirectSingleHopPlace p.steps }

/-- Rule 38k decision for a `StorePlace` under remaining facts `base`. -/
def decidePlace (p : StorePlace) (base : Facts) : Option Reason :=
  QCore.MemberHandoff.decide (toHandoffFacts p base)

/-- Whether the body's custody obligation for the stored value remains open
after the store node. -/
def placeObligationAfter (p : StorePlace) (base : Facts) (owed : Bool) : Bool :=
  obligationAfter (toHandoffFacts p base) owed

/-- Node verdict for the store. -/
def placeNodeStatus (p : StorePlace) (base : Facts) : Status :=
  nodeStatus (toHandoffFacts p base)

/-- Helper predicate: `base` has an admitting value kind and valid pointer
casts, so the root and place-shape checks are reached directly. -/
def valueAndCastsAdmit (base : Facts) : Prop :=
  (base.value = .ownedResult ∨ base.value = .localAcquisition) ∧ base.pointerCasts = true

/-! ## Helper lemmas -/

private theorem not_direct_of_extra_hop (steps : List PathStep)
    (h : hasExtraPointerHop steps = true) :
    isDirectSingleHopPlace steps = false := by
  cases steps with
  | nil => simp [hasExtraPointerHop] at h
  | cons first rest =>
    simp [hasExtraPointerHop] at h
    cases first with
    | dot _ _ => rfl
    | subscript => rfl
    | arrow f st =>
      cases st with
      | unionMember => rfl
      | bitfield => rfl
      | ordinary =>
        simp [isDirectSingleHopPlace]
        rcases h with ⟨s, hs, hhop⟩
        refine ⟨s, hs, ?_⟩
        cases s <;> simp [isHopStep, isOrdinaryDotStep] at hhop ⊢

private theorem row_with_refused_handoff_is_unknown (r : Row) (f : Facts)
    (hf : f ∈ r.handoffs) (hdec : QCore.MemberHandoff.decide f ≠ none) :
    status r = .unknown := by
  have hany : r.handoffs.any (fun x => QCore.MemberHandoff.decide x != none) = true := by
    rw [List.any_eq_true]
    exact ⟨f, hf, by simpa using hdec⟩
  unfold status
  rw [hany]
  simp

/-! ## Fail-closed refusal: local aliases of the formal (`!#mes_formal_root()`) -/

/-- Any non-formal root is refused fail-closed by rule 38k: `decidePlace`
never admits, ownership is not discharged, and the node stays `Unknown`. -/
theorem non_formal_root_refused (p : StorePlace) (base : Facts)
    (hroot : isFormalRoot p.root = false) :
    decidePlace p base ≠ none ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  have hne : QCore.MemberHandoff.decide (toHandoffFacts p base) ≠ none :=
    QCore.MemberHandoff.a_local_alias_of_the_formal_is_refused
      (toHandoffFacts p base) (by simp [toHandoffFacts, hroot])
  refine ⟨hne, ?_, ?_⟩
  · unfold placeObligationAfter obligationAfter
    cases hd : QCore.MemberHandoff.decide (toHandoffFacts p base) with
    | none => exact absurd hd hne
    | some _ => rfl
  · unfold placeNodeStatus nodeStatus
    cases hd : QCore.MemberHandoff.decide (toHandoffFacts p base) with
    | none => exact absurd hd hne
    | some _ => rfl

/-- Storing through a local alias (`struct S *a = p; a->slot = q_alloc()`) is
refused specifically with `Reason.localAliasOfFormal` whenever value and casts
admit, leaves the ownership obligation undischarged, and keeps the node
`Unknown`. -/
theorem local_alias_of_formal_refused (localName formalName : String)
    (steps : List PathStep) (base : Facts) (hvc : valueAndCastsAdmit base) :
    let p : StorePlace := ⟨.localAliasOfFormal localName formalName, steps⟩
    decidePlace p base = some .localAliasOfFormal ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  rcases hvc with ⟨hv, hc⟩
  have hdec : decidePlace ⟨.localAliasOfFormal localName formalName, steps⟩ base =
      some .localAliasOfFormal := by
    rcases hv with hv | hv <;>
      simp [decidePlace, toHandoffFacts, isFormalRoot, QCore.MemberHandoff.decide, hv, hc]
  refine ⟨hdec, ?_, ?_⟩
  · simp [placeObligationAfter, obligationAfter, decidePlace] at hdec ⊢
    rw [hdec]
  · simp [placeNodeStatus, nodeStatus, decidePlace] at hdec ⊢
    rw [hdec]
    simp

/-- Storing through a cast local alias (`map = (struct cmt_map *)context;
map->unit = value`, `unpack_opts_unit` shape) is refused with
`Reason.localAliasOfFormal`, leaves ownership undischarged, and keeps the node
`Unknown`. -/
theorem cast_local_alias_of_formal_refused (localName formalName : String)
    (steps : List PathStep) (base : Facts) (hvc : valueAndCastsAdmit base) :
    let p : StorePlace := ⟨.castLocalAliasOfFormal localName formalName, steps⟩
    decidePlace p base = some .localAliasOfFormal ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  rcases hvc with ⟨hv, hc⟩
  have hdec : decidePlace ⟨.castLocalAliasOfFormal localName formalName, steps⟩ base =
      some .localAliasOfFormal := by
    rcases hv with hv | hv <;>
      simp [decidePlace, toHandoffFacts, isFormalRoot, QCore.MemberHandoff.decide, hv, hc]
  refine ⟨hdec, ?_, ?_⟩
  · simp [placeObligationAfter, obligationAfter, decidePlace] at hdec ⊢
    rw [hdec]
  · simp [placeNodeStatus, nodeStatus, decidePlace] at hdec ⊢
    rw [hdec]
    simp

/-- A function row containing a hand-off attempt through a non-formal root
stays `Unknown` even if `mes_caller_slot` is carried. -/
theorem row_with_non_formal_root_is_unknown (r : Row) (p : StorePlace) (base : Facts)
    (hroot : isFormalRoot p.root = false)
    (hmem : toHandoffFacts p base ∈ r.handoffs) :
    status r = .unknown :=
  row_with_refused_handoff_is_unknown r (toHandoffFacts p base) hmem
    (non_formal_root_refused p base hroot).1

/-! ## Fail-closed refusal: pointer hops and indexed hops (`!#mes_in(#mes_place,#mes_parent)`) -/

/-- Any place failing `isDirectSingleHopPlace` is refused fail-closed:
`decidePlace` never admits, ownership is not discharged, and the node stays
`Unknown`. -/
theorem bad_place_shape_refused (p : StorePlace) (base : Facts)
    (hshape : isDirectSingleHopPlace p.steps = false) :
    decidePlace p base ≠ none ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  have hne : QCore.MemberHandoff.decide (toHandoffFacts p base) ≠ none := by
    intro hd
    have ha := (QCore.MemberHandoff.admitted_exactly_when (toHandoffFacts p base)).mp hd
    simp [admits, toHandoffFacts, hshape] at ha
  refine ⟨hne, ?_, ?_⟩
  · unfold placeObligationAfter obligationAfter
    cases hd : QCore.MemberHandoff.decide (toHandoffFacts p base) with
    | none => exact absurd hd hne
    | some _ => rfl
  · unfold placeNodeStatus nodeStatus
    cases hd : QCore.MemberHandoff.decide (toHandoffFacts p base) with
    | none => exact absurd hd hne
    | some _ => rfl

/-- Any destination path with a pointer or indexed hop below the leading `->`
is refused fail-closed without discharging ownership. -/
theorem any_extra_pointer_hop_refused (p : StorePlace) (base : Facts)
    (hhop : hasExtraPointerHop p.steps = true) :
    decidePlace p base ≠ none ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown :=
  bad_place_shape_refused p base (not_direct_of_extra_hop p.steps hhop)

/-- Storing past a pointer hop below the formal (`p->inner->slot = q_alloc()`)
is refused specifically with `Reason.placeShape`, leaves ownership
undischarged, and keeps the node `Unknown`. -/
theorem pointer_hop_below_formal_refused (formalName outerField innerField : String)
    (st1 st2 : MemberStorage) (tail : List PathStep) (base : Facts)
    (hvc : valueAndCastsAdmit base) :
    let p : StorePlace :=
      ⟨.formalParam formalName, .arrow outerField st1 :: .arrow innerField st2 :: tail⟩
    decidePlace p base = some .placeShape ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  rcases hvc with ⟨hv, hc⟩
  have hshape : isDirectSingleHopPlace (.arrow outerField st1 :: .arrow innerField st2 :: tail) =
      false := by
    cases st1 <;> simp [isDirectSingleHopPlace, isOrdinaryDotStep]
  have hdec : decidePlace
      ⟨.formalParam formalName, .arrow outerField st1 :: .arrow innerField st2 :: tail⟩ base =
      some .placeShape := by
    rcases hv with hv | hv <;>
      simp [decidePlace, toHandoffFacts, isFormalRoot, hshape, QCore.MemberHandoff.decide, hv, hc]
  refine ⟨hdec, ?_, ?_⟩
  · simp [placeObligationAfter, obligationAfter, decidePlace] at hdec ⊢
    rw [hdec]
  · simp [placeNodeStatus, nodeStatus, decidePlace] at hdec ⊢
    rw [hdec]
    simp

/-- Storing past an indexed element hop below the formal
(`reply_tags->Topics[TopicIdx].Partitions = rd_calloc(..)`) is refused with
`Reason.placeShape`, leaves ownership undischarged, and keeps the node
`Unknown`. -/
theorem indexed_hop_below_formal_refused (formalName arrayField : String)
    (st : MemberStorage) (tail : List PathStep) (base : Facts)
    (hvc : valueAndCastsAdmit base) :
    let p : StorePlace :=
      ⟨.formalParam formalName, .arrow arrayField st :: .subscript :: tail⟩
    decidePlace p base = some .placeShape ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  rcases hvc with ⟨hv, hc⟩
  have hshape : isDirectSingleHopPlace (.arrow arrayField st :: .subscript :: tail) = false := by
    cases st <;> simp [isDirectSingleHopPlace, isOrdinaryDotStep]
  have hdec : decidePlace
      ⟨.formalParam formalName, .arrow arrayField st :: .subscript :: tail⟩ base =
      some .placeShape := by
    rcases hv with hv | hv <;>
      simp [decidePlace, toHandoffFacts, isFormalRoot, hshape, QCore.MemberHandoff.decide, hv, hc]
  refine ⟨hdec, ?_, ?_⟩
  · simp [placeObligationAfter, obligationAfter, decidePlace] at hdec ⊢
    rw [hdec]
  · simp [placeNodeStatus, nodeStatus, decidePlace] at hdec ⊢
    rw [hdec]
    simp

/-- Storing through a union or bit-field member step is refused with
`Reason.placeShape` (or non-admission) and keeps the node `Unknown`. -/
theorem union_or_bitfield_first_step_refused (formalName field : String)
    (st : MemberStorage) (hst : st ≠ .ordinary) (tail : List PathStep)
    (base : Facts) (hvc : valueAndCastsAdmit base) :
    let p : StorePlace := ⟨.formalParam formalName, .arrow field st :: tail⟩
    decidePlace p base = some .placeShape ∧
    placeObligationAfter p base true = true ∧
    placeNodeStatus p base = .unknown := by
  rcases hvc with ⟨hv, hc⟩
  have hshape : isDirectSingleHopPlace (.arrow field st :: tail) = false := by
    cases st with
    | ordinary => exact absurd rfl hst
    | unionMember => rfl
    | bitfield => rfl
  have hdec : decidePlace ⟨.formalParam formalName, .arrow field st :: tail⟩ base =
      some .placeShape := by
    rcases hv with hv | hv <;>
      simp [decidePlace, toHandoffFacts, isFormalRoot, hshape, QCore.MemberHandoff.decide, hv, hc]
  refine ⟨hdec, ?_, ?_⟩
  · simp [placeObligationAfter, obligationAfter, decidePlace] at hdec ⊢
    rw [hdec]
  · simp [placeNodeStatus, nodeStatus, decidePlace] at hdec ⊢
    rw [hdec]
    simp

/-- A function row containing a pointer-hop or indexed-hop store stays
`Unknown` even if `mes_caller_slot` is carried. -/
theorem row_with_extra_hop_is_unknown (r : Row) (p : StorePlace) (base : Facts)
    (hhop : hasExtraPointerHop p.steps = true)
    (hmem : toHandoffFacts p base ∈ r.handoffs) :
    status r = .unknown :=
  row_with_refused_handoff_is_unknown r (toHandoffFacts p base) hmem
    (any_extra_pointer_hop_refused p base hhop).1

/-! ## Fail-closed refusal in rule-70 setter hand-offs -/

/-- A pure rule-70 setter call whose destination root is a local alias falls
back fail-closed (`.fallback`), keeping tracked-identity callers `Unknown`. -/
theorem setter_local_alias_falls_back (s : SetterCallFacts) (p : StorePlace)
    (base : Facts) (premiseListed : Bool)
    (hroot : isFormalRoot p.root = false)
    (hmem : toHandoffFacts p base ∈ s.stores) :
    decideSetter s = .fallback ∧ setterTrackedStatus s premiseListed = .unknown := by
  have hfb : decideSetter s = .fallback := by
    cases hd : decideSetter s with
    | fallback => rfl
    | admit =>
      have hnone := QCore.MemberHandoff.setter_handoff_requires_every_store_admitted
        s hd (toHandoffFacts p base) hmem
      exact absurd hnone (non_formal_root_refused p base hroot).1
  exact ⟨hfb, QCore.MemberHandoff.setter_fallback_never_yields_safe_for_tracked s premiseListed hfb⟩

/-- A pure rule-70 setter call whose destination path includes an extra pointer
or indexed hop falls back fail-closed (`.fallback`), keeping tracked-identity
callers `Unknown`. -/
theorem setter_extra_hop_falls_back (s : SetterCallFacts) (p : StorePlace)
    (base : Facts) (premiseListed : Bool)
    (hhop : hasExtraPointerHop p.steps = true)
    (hmem : toHandoffFacts p base ∈ s.stores) :
    decideSetter s = .fallback ∧ setterTrackedStatus s premiseListed = .unknown := by
  have hfb : decideSetter s = .fallback := by
    cases hd : decideSetter s with
    | fallback => rfl
    | admit =>
      have hnone := QCore.MemberHandoff.setter_handoff_requires_every_store_admitted
        s hd (toHandoffFacts p base) hmem
      exact absurd hnone (any_extra_pointer_hop_refused p base hhop).1
  exact ⟨hfb, QCore.MemberHandoff.setter_fallback_never_yields_safe_for_tracked s premiseListed hfb⟩

/-! ## Positive controls: direct single-hop hand-off and direct owned release -/

/-- A direct single-hop ordinary member store on an unrebound formal
(`p->slot = q_alloc()`) admits under rule 38k, discharges the body's
obligation, and certifies `Safe` once `mes_caller_slot` is carried. -/
theorem direct_single_hop_formal_admits (formalName field : String) (v : ValueKind)
    (hv : v = .ownedResult ∨ v = .localAcquisition) :
    let p : StorePlace := ⟨.formalParam formalName, [.arrow field .ordinary]⟩
    let f : Facts := toHandoffFacts p (admitting v)
    decidePlace p (admitting v) = none ∧
    placeObligationAfter p (admitting v) true = false ∧
    placeNodeStatus p (admitting v) = .safe ∧
    status (carry ⟨[f], [], false⟩) = .safe := by
  rcases hv with rfl | rfl <;>
    simp [decidePlace, placeObligationAfter, placeNodeStatus, toHandoffFacts,
      isFormalRoot, isDirectSingleHopPlace, admitting, QCore.MemberHandoff.decide,
      obligationAfter, nodeStatus, carry, status]

/-- A direct embedded struct path on an unrebound formal
(`p->in.slot = q_alloc()`) also admits under rule 38k and certifies `Safe`
with `mes_caller_slot` carried. -/
theorem direct_embedded_dot_chain_admits (formalName outerField innerField : String)
    (v : ValueKind) (hv : v = .ownedResult ∨ v = .localAcquisition) :
    let p : StorePlace :=
      ⟨.formalParam formalName, [.arrow outerField .ordinary, .dot innerField .ordinary]⟩
    let f : Facts := toHandoffFacts p (admitting v)
    decidePlace p (admitting v) = none ∧
    placeObligationAfter p (admitting v) true = false ∧
    placeNodeStatus p (admitting v) = .safe ∧
    status (carry ⟨[f], [], false⟩) = .safe := by
  rcases hv with rfl | rfl <;>
    simp [decidePlace, placeObligationAfter, placeNodeStatus, toHandoffFacts,
      isFormalRoot, isDirectSingleHopPlace, isOrdinaryDotStep, admitting,
      QCore.MemberHandoff.decide, obligationAfter, nodeStatus, carry, status]

/-- Even for an admitted direct single-hop store, omitting `mes_caller_slot`
keeps the row `Unknown`. -/
theorem direct_single_hop_without_premise_stays_unknown (formalName field : String) :
    let p : StorePlace := ⟨.formalParam formalName, [.arrow field .ordinary]⟩
    let f : Facts := toHandoffFacts p (admitting .ownedResult)
    status ⟨[f], [], false⟩ = .unknown := by
  simp [toHandoffFacts, isFormalRoot, isDirectSingleHopPlace, admitting,
    QCore.MemberHandoff.decide, status]

/-- Positive control: a body with no hand-off store (e.g. direct owned
allocation released cleanly with `q_free`) certifies `Safe` with empty
assumptions and retains summary publication (`publishes = true`). -/
theorem direct_owned_release_certifies_safe :
    let r : Row := ⟨[], [], false⟩
    status r = .safe ∧ publishes r = true := by
  decide

/-! ## Concrete decision vectors -/

/-- Concrete hop-and-alias boundary vectors mirroring the Rust integration
suite `crates/qcore-c-gateway/tests/member_effect_stores_hop_alias_roots.rs`. -/
def hopAliasDecisionVectors : List (String × StorePlace × Option Reason) := [
  ("p->slot = q_alloc()",
    ⟨.formalParam "p", [.arrow "slot" .ordinary]⟩,
    none),
  ("p->in.slot = q_alloc()",
    ⟨.formalParam "p", [.arrow "in" .ordinary, .dot "slot" .ordinary]⟩,
    none),
  ("p->inner->slot = q_alloc()",
    ⟨.formalParam "p", [.arrow "inner" .ordinary, .arrow "slot" .ordinary]⟩,
    some .placeShape),
  ("p->items[idx].slot = q_alloc()",
    ⟨.formalParam "p", [.arrow "items" .ordinary, .subscript, .dot "slot" .ordinary]⟩,
    some .placeShape),
  ("p->a->b->slot = q_alloc()",
    ⟨.formalParam "p", [.arrow "a" .ordinary, .arrow "b" .ordinary, .arrow "slot" .ordinary]⟩,
    some .placeShape),
  ("struct S *a = p; a->slot = q_alloc()",
    ⟨.localAliasOfFormal "a" "p", [.arrow "slot" .ordinary]⟩,
    some .localAliasOfFormal),
  ("map = (struct cmt_map *)ctx; map->unit = v",
    ⟨.castLocalAliasOfFormal "map" "ctx", [.arrow "unit" .ordinary]⟩,
    some .localAliasOfFormal),
  ("p->u.slot = q_alloc() [union]",
    ⟨.formalParam "p", [.arrow "u" .unionMember, .dot "slot" .ordinary]⟩,
    some .placeShape)
]

theorem hop_alias_decision_vectors_hold :
    hopAliasDecisionVectors.all (fun (_, place, expected) =>
      decidePlace place (admitting .ownedResult) == expected) = true := by
  decide

end QCore.MemberEffectStoresHopAliasRoots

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

import QCore.TypedPlace

/-!
# Typed-place residual shapes and identity fail-closed boundary (card CG10-TYPED-PLACE-RESIDUALS)

Formalizes the fail-closed conformance boundary for residual typed-place shapes
and root-identity checks across:

* `crates/qcore-c-gateway/src/typed_place.rs` (`read_place`, `decide`,
  `root_identity`, `tracked_chain`, `tracked_chain_of`),
* `crates/qcore-c-gateway/src/typed_access_path.rs` (`Reader::path`),
* `crates/qcore-c-gateway/src/pointer_offset_place.rs` (`MAX_OFFSET_DEPTH`), and
* `crates/qcore-c-gateway/src/pointer_store.rs` (`admitted_destination`).

## Boundary

1. **Refused place shapes on tracked roots (`typed_place::decide`)**:
   * `ElementPlace` (`arr[i]->a`, `(*arr)->a`, `(*(arr + i))->a`),
   * `DeeperPlace` (`s->in.next->a`, `s->links[i]->a`, `(s + i)->next->a`,
     `(*(s + i)).next->a`),
   * `ArrayRoot` (`t[i].a`, `g_arr[i].a`) and `RecordRoot` (`o.in.x`), and
   * `NoRootHop`
   all refuse fail-closed (`admits = false`, `lowerPlace = none`, `Verdict.unknown`).
2. **Root identity (`typed_place::root_identity`)**:
   a tracked place is admitted only when its root is a single automatic local or
   formal parameter declaration of the enclosing function with no foreign or
   shadowed references of the same spelling. Shadowed locals, file-scope globals,
   and `static`/`extern` locals refuse fail-closed (`Refusal.identity`).
3. **Union hops, unlisted AST forms, and offset bounds**:
   a pointer hop after a union member (`Refusal.unionHop`), any unlisted AST
   form such as a non-transparent cast or offset depth exceeding
   `MAX_OFFSET_DEPTH = 8`, and any non-member pointer-valued store destination
   (`pp[i] = q_alloc()`) refuse fail-closed.
4. **Liveness of tracked roots (`IndirectChainAccess.resolves`)**:
   an admitted `RootOnly` place (`s->a`, `s->in.x`) on a tracked root lowers
   with `rootNeverBound := false`, so a freed tracked root refuses in the chain
   model and never certifies `Safe`.
5. **Positive controls**:
   direct member places (`s->a`) and nested direct value-member places
   (`s->in.x`) on a single live tracked pointer (or untracked formal) classify as
   `RootOnly`, admit, and discharge cleanly.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.TypedPlaceResiduals

open QCore.TypedPlace (RootKind Step Decision decidePlace lowerPlace obligation)
open QCore.IndirectScalarAccess (Binding)

/-- Maximum pointer-offset unwinding depth (`pointer_offset_place::MAX_OFFSET_DEPTH`). -/
def maxOffsetDepth : Nat := 8

/-- Result of `typed_place::root_identity` on the enclosing function AST. -/
inductive RootIdentity where
  /-- Exactly one `ParmVarDecl` or automatic `VarDecl` of this spelling in the
  function, with no foreign `DeclRefExpr` of the same spelling. -/
  | uniqueLocalOrParam
  /-- Two or more declarations of the same spelling in the function (shadowing). -/
  | shadowed
  /-- Declared outside the function (file-scope object). -/
  | fileScope
  /-- Local declaration with a storage-class specifier (`static`, `extern`, etc.). -/
  | specifiedStorage
  /-- Function AST unavailable or foreign reference mismatch. -/
  | unresolved
  deriving DecidableEq, Repr

def RootIdentity.admits : RootIdentity → Bool
  | .uniqueLocalOrParam => true
  | _ => false

/-- Abstract refusal reasons for the tracked-place boundary (`typed_place::Refusal`). -/
inductive ResidualRefusal where
  | unlistedForm
  | offsetDepthExceeded
  | shapeDecision (d : Decision)
  | identity
  | unionHop
  | nonMemberPointerStore
  deriving DecidableEq, Repr

/-- Abstract verdict: `.safe` only when admitted; every refusal is fail-closed `.unknown`. -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Outcome of checking a tracked place against `typed_place` + `pointer_store`
+ `pointer_offset_place` guards. -/
inductive CheckOutcome where
  | admitted (d : Decision)
  | refused (r : ResidualRefusal)
  deriving DecidableEq, Repr

def verdictOf : CheckOutcome → Verdict
  | .admitted _ => .safe
  | .refused _ => .unknown

/-- Whether a step list contains at least one record-member step (`->` or `.`),
matching `pointer_store::admitted_destination`. -/
def hasMemberStep (steps : List Step) : Bool :=
  steps.any fun s => match s with
    | .arrow | .dot => true
    | _ => false

/-- Full tracked-place conformance gate (`typed_place::tracked_chain` +
offset-depth bound + pointer-store member-destination guard). -/
def checkTrackedPlace
    (listedForm : Bool)
    (offsetDepth : Nat)
    (root : RootKind)
    (steps : List Step)
    (id : RootIdentity)
    (hasUnionHop : Bool)
    (isPointerStore : Bool) : CheckOutcome :=
  if !listedForm then
    .refused .unlistedForm
  else if offsetDepth > maxOffsetDepth then
    .refused .offsetDepthExceeded
  else if isPointerStore && !hasMemberStep steps then
    .refused .nonMemberPointerStore
  else
    let d := decidePlace root steps
    if !d.admits then
      .refused (.shapeDecision d)
    else if !id.admits then
      .refused .identity
    else if hasUnionHop then
      .refused .unionHop
    else
      .admitted d

/-! ## Soundness of the fail-closed residual boundary -/

/-- Every admitted tracked place has a listed form, offset depth within bound,
a pointer root with an admitted `decidePlace` decision, unique local/parameter
identity, no union hop, and (if a pointer store) at least one member step. -/
theorem residual_boundary_soundness
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (steps : List Step)
    (id : RootIdentity) (hasUnionHop isPointerStore : Bool) (d : Decision)
    (h : checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore =
      .admitted d) :
    listedForm = true ∧
    offsetDepth ≤ maxOffsetDepth ∧
    root = .pointer ∧
    decidePlace root steps = d ∧
    d.admits = true ∧
    id = .uniqueLocalOrParam ∧
    hasUnionHop = false ∧
    (isPointerStore = true → hasMemberStep steps = true) := by
  unfold checkTrackedPlace at h
  by_cases hl : listedForm = true
  · simp only [hl, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at h
    by_cases ho : offsetDepth > maxOffsetDepth
    · simp only [ho, ↓reduceIte] at h
      cases h
    · simp only [ho, ↓reduceIte] at h
      by_cases hps : (isPointerStore && !hasMemberStep steps) = true
      · simp only [hps, ↓reduceIte] at h
        cases h
      · simp only [hps, Bool.false_eq_true, ↓reduceIte] at h
        cases hd : (decidePlace root steps).admits
        · simp only [hd, Bool.not_false, ↓reduceIte] at h
          cases h
        · simp only [hd, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at h
          cases hi : id.admits
          · simp only [hi, Bool.not_false, ↓reduceIte] at h
            cases h
          · simp only [hi, Bool.not_true, Bool.false_eq_true, ↓reduceIte] at h
            cases hu : hasUnionHop
            · simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
              cases h
              have hroot : root = .pointer := by
                cases root with
                | pointer => rfl
                | record => simp [decidePlace, Decision.admits] at hd
                | array => simp [decidePlace, Decision.admits] at hd
              have hid : id = .uniqueLocalOrParam := by
                cases id <;> simp [RootIdentity.admits] at hi ⊢
              have hmem : isPointerStore = true → hasMemberStep steps = true := by
                intro hstore
                cases hm : hasMemberStep steps
                · simp [hstore, hm] at hps
                · rfl
              exact ⟨hl, Nat.le_of_not_lt ho, hroot, rfl, hd, hid, rfl, hmem⟩
            · simp only [hu, ↓reduceIte] at h
              cases h
  · have hlf : listedForm = false := by cases listedForm <;> simp_all
    simp only [hlf, Bool.not_false, ↓reduceIte] at h
    cases h

/-- Pointer-array element dereference places (`arr[i]->a`, `(*arr)->a`,
`(*(arr + i))->a`) classify as `Decision.elementPlace` and refuse fail-closed. -/
theorem element_place_refused
    (listedForm : Bool) (offsetDepth : Nat) (id : RootIdentity)
    (hasUnionHop isPointerStore : Bool) :
    verdictOf (checkTrackedPlace listedForm offsetDepth .pointer [.indexPointer, .arrow]
      id hasUnionHop isPointerStore) = .unknown ∧
    verdictOf (checkTrackedPlace listedForm offsetDepth .pointer [.derefPointer, .arrow]
      id hasUnionHop isPointerStore) = .unknown := by
  constructor <;> (
    unfold checkTrackedPlace
    by_cases hl : listedForm = true <;>
    by_cases ho : offsetDepth > maxOffsetDepth <;>
    cases isPointerStore <;>
    simp [hl, ho, hasMemberStep, decidePlace, QCore.TypedPlace.hopsFrom, Step.hop,
      Decision.admits, verdictOf]
  )

/-- Deeper multi-hop pointer places (`s->in.next->a`, `s->links[i]->a`,
`(s + i)->next->a`, `(*(s + i)).next->a`) classify as `Decision.deeperPlace`
and refuse fail-closed. -/
theorem deeper_place_refused
    (listedForm : Bool) (offsetDepth : Nat) (id : RootIdentity)
    (hasUnionHop isPointerStore : Bool) :
    verdictOf (checkTrackedPlace listedForm offsetDepth .pointer [.arrow, .dot, .arrow]
      id hasUnionHop isPointerStore) = .unknown ∧
    verdictOf (checkTrackedPlace listedForm offsetDepth .pointer [.arrow, .indexArray, .arrow]
      id hasUnionHop isPointerStore) = .unknown ∧
    verdictOf (checkTrackedPlace listedForm offsetDepth .pointer [.indexPointer, .dot, .arrow]
      id hasUnionHop isPointerStore) = .unknown := by
  refine ⟨?_, ?_, ?_⟩ <;> (
    unfold checkTrackedPlace
    by_cases hl : listedForm = true <;>
    by_cases ho : offsetDepth > maxOffsetDepth <;>
    cases isPointerStore <;>
    simp [hl, ho, hasMemberStep, decidePlace, QCore.TypedPlace.hopsFrom, Step.hop,
      Decision.admits, verdictOf]
  )

/-- Every array-root or record-root place (`t[i].a`, `g_arr[i].a`, `o.in.x`)
refuses fail-closed on the tracked-place route. -/
theorem array_and_record_roots_refused
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (steps : List Step)
    (id : RootIdentity) (hasUnionHop isPointerStore : Bool)
    (hroot : root ≠ .pointer) :
    verdictOf (checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore) =
      .unknown := by
  cases h : checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore with
  | refused _ => rfl
  | admitted d =>
    have hs := residual_boundary_soundness listedForm offsetDepth root steps id hasUnionHop
      isPointerStore d h
    exact absurd hs.2.2.1 hroot

/-- Any non-unique root identity (shadowed local, file-scope global, static
storage, or unresolved identity) refuses fail-closed, even for `s->a` / `s->in.x`. -/
theorem non_unique_identity_refused
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (steps : List Step)
    (id : RootIdentity) (hasUnionHop isPointerStore : Bool)
    (hid : id ≠ .uniqueLocalOrParam) :
    verdictOf (checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore) =
      .unknown := by
  cases h : checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore with
  | refused _ => rfl
  | admitted d =>
    have hs := residual_boundary_soundness listedForm offsetDepth root steps id hasUnionHop
      isPointerStore d h
    exact absurd hs.2.2.2.2.2.1 hid

/-- A pointer hop after a union-member step refuses fail-closed. -/
theorem union_hop_refused
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (steps : List Step)
    (id : RootIdentity) (isPointerStore : Bool) :
    verdictOf (checkTrackedPlace listedForm offsetDepth root steps id true isPointerStore) =
      .unknown := by
  cases h : checkTrackedPlace listedForm offsetDepth root steps id true isPointerStore with
  | refused _ => rfl
  | admitted d =>
    have hs := residual_boundary_soundness listedForm offsetDepth root steps id true
      isPointerStore d h
    exact absurd hs.2.2.2.2.2.2.1 (by decide)

/-- Any unlisted AST form (such as a non-transparent cast or call-rooted base)
or offset depth exceeding `maxOffsetDepth = 8` refuses fail-closed. -/
theorem unlisted_form_or_excess_offset_refused
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (steps : List Step)
    (id : RootIdentity) (hasUnionHop isPointerStore : Bool)
    (hbad : listedForm = false ∨ offsetDepth > maxOffsetDepth) :
    verdictOf (checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore) =
      .unknown := by
  cases h : checkTrackedPlace listedForm offsetDepth root steps id hasUnionHop isPointerStore with
  | refused _ => rfl
  | admitted d =>
    have hs := residual_boundary_soundness listedForm offsetDepth root steps id hasUnionHop
      isPointerStore d h
    rcases hbad with hf | ho
    · exact absurd hs.1 (by simp [hf])
    · exact absurd hs.2.1 (Nat.not_le_of_gt ho)

/-- A pointer-valued store into a non-member element place (`pp[i] = q_alloc()`,
`*pp = q_alloc()`) has no member step and refuses fail-closed. -/
theorem pointer_element_store_non_member_refused
    (listedForm : Bool) (offsetDepth : Nat) (root : RootKind) (id : RootIdentity)
    (hasUnionHop : Bool) :
    verdictOf (checkTrackedPlace listedForm offsetDepth root [.indexPointer] id hasUnionHop true) =
      .unknown ∧
    verdictOf (checkTrackedPlace listedForm offsetDepth root [.derefPointer] id hasUnionHop true) =
      .unknown := by
  constructor <;> (
    cases h : checkTrackedPlace listedForm offsetDepth root _ id hasUnionHop true with
    | refused _ => rfl
    | admitted d =>
      have hs := residual_boundary_soundness listedForm offsetDepth root _ id hasUnionHop true d h
      have hm := hs.2.2.2.2.2.2.2 rfl
      simp [hasMemberStep] at hm
  )

/-- A place rooted at a freed (non-live) tracked pointer (`struct S *s = q_alloc();
q_free(s); s->in.x = 1;`) refuses in `IndirectChainAccess.resolves`, so it never
certifies `Safe`. -/
theorem freed_tracked_root_refused
    (s : IndirectChainAccess.State) (root firstPlace site : Nat)
    (hb : s.base.binding root = some ⟨[site], false, false, .identity⟩)
    (hfreed : IndirectChainAccess.exactlyLive s.base site = false) :
    IndirectChainAccess.resolves s (obligation root firstPlace []) = false :=
  QCore.TypedPlace.a_root_that_is_not_live_is_refused s root firstPlace site [] hb hfreed

/-! ## Positive controls -/

/-- Direct member place (`s->a`) and nested direct value-member place (`s->in.x`)
on a unique live pointer root admit as `RootOnly` and discharge cleanly. -/
theorem admitted_direct_and_nested_member_places
    (s : IndirectChainAccess.State) (root firstPlace site : Nat)
    (hb : s.base.binding root = some ⟨[site], false, false, .identity⟩)
    (hlive : IndirectChainAccess.exactlyLive s.base site = true) :
    checkTrackedPlace true 0 .pointer [.arrow] .uniqueLocalOrParam false false =
      .admitted .rootOnly ∧
    checkTrackedPlace true 0 .pointer [.arrow, .dot] .uniqueLocalOrParam false false =
      .admitted .rootOnly ∧
    lowerPlace .rootOnly root firstPlace [] = some (obligation root firstPlace []) ∧
    IndirectChainAccess.resolves s (obligation root firstPlace []) = true := by
  refine ⟨by decide, by decide, rfl, ?_⟩
  exact QCore.TypedPlace.a_live_root_discharges_a_root_only_place s root firstPlace site hb hlive

/-- Concrete decision witnesses covering all residual categories and positive controls. -/
theorem concrete_residual_vectors_hold :
    verdictOf (checkTrackedPlace true 0 .pointer [.indexPointer, .arrow]
      .uniqueLocalOrParam false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.arrow, .dot, .arrow]
      .uniqueLocalOrParam false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 1 .pointer [.indexPointer, .dot, .arrow]
      .uniqueLocalOrParam false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 9 .pointer [.indexPointer, .dot]
      .uniqueLocalOrParam false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.indexPointer]
      .uniqueLocalOrParam false true) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .array [.indexArray, .dot]
      .uniqueLocalOrParam false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.arrow, .dot]
      .shadowed false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.arrow, .dot]
      .fileScope false false) = .unknown ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.arrow]
      .uniqueLocalOrParam false false) = .safe ∧
    verdictOf (checkTrackedPlace true 0 .pointer [.arrow, .dot]
      .uniqueLocalOrParam false false) = .safe := by
  decide

end QCore.TypedPlaceResiduals

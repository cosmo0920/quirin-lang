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

import QCore.IndexExtent
import QCore.IndexExtentFrames

/-!
# Callback-spanning relations conformance boundary
(card CG24-CALLBACK-SPANNING-RELATIONS, gateway rule 11e)

Formalizes the fail-closed conformance boundary over `QCore.IndexExtent` and
`QCore.IndexExtentFrames` matching:

* `crates/qcore-c-gateway/src/index_extent.rs` (`call`, `frame_of`,
  `apply_calls`, `analyze_bounds_c11`)
* `crates/qcore-core/src/index_extent.rs` (`Facts::call`, `element_access`,
  `bounds_verdict`)
* `crates/qcore-core/src/index_extent_frames.rs` (`CallFrame::Unstated`,
  `Facts::call_frame`)
* `crates/qcore-c-gateway/src/legacy_c.rs` (custody refusal on open callbacks)

## Fail-closed boundary (never `.safe`)

1. **Indirect callback frame is unstated**: `callee_name` returns `none` for
   an indirect call (`cb(...)`), so `frame_of` yields `CallFrame::Unstated`
   (`Frame.unstated`). `Facts::call_frame` withdraws every pointer fact whose
   object was not established by the source (`p.source = false`).
2. **Indirect callback with a pointer argument (`cb(p)`)**: `call` records a
   `call-precondition` obligation with `.unresolved` (`bounds-missing-extent`),
   so the function verdict never certifies `.safe` even when `p` points to a
   source-established automatic array.
3. **Uncontracted call or 0-arg indirect callback across a non-source extent**:
   `CallFrame::Unstated` withdraws `p`'s non-source extent (`source = false`),
   so a subsequent `p[0] = 1` sees no extent (`MissingExtent`) and never
   certifies `.safe`.
4. **Custody across an open callback**: invoking an open callback `cb(p)` or
   `cb(&p)` on a live `q_alloc()` pointer before `q_free(p)` stays `.unknown`
   (never `.safe`).

## Admitted positive controls (`.safe`)

1. **Automatic fixed array across a pure scalar call**: a source-established
   fixed array (`source = true`) survives `CallFrame::Unstated` when the call
   passes no pointer arguments, so an in-bounds write certifies `.safe`.
2. **Contracted read-only frame (`bounds_frame_reads`)**: a resolved closed
   read-only frame preserves non-source extents and certifies `.safe`.
3. **Custody contracted read-only borrow (`r_borrow_code(p); q_free(p);`)**:
   certifies `.safe`.
-/

namespace QCore.CallbackSpanningRelations

open QCore.IndexExtent
  (Count IndexFact Refusal Decision Outcome Verdict
   elementAccess boundsVerdict)
open QCore.IndexExtentFrames
  (Mode Touch Frame PFact State callFrame withdrawNonSource)

/-! ## Bounds call-site classification and frame resolution -/

/-- Classification of a call site spanning a pointer extent in bounds analysis
(`index_extent.rs::call` and `frame_of`). -/
inductive CallSite where
  /-- Indirect call through a function pointer (`cb(p)` or `cb()`). -/
  | indirectCallback (hasPtrArg : Bool)
  /-- Direct call to an uncontracted callee (`opaque(p)` or `pure_scalar(1)`). -/
  | uncontractedDirect (hasPtrArg : Bool)
  /-- Direct call with a closed `bounds_frame_reads` contract. -/
  | contractedReadOnly (held : Bool)
  /-- Direct call with a closed `bounds_frame_moves` contract. -/
  | contractedMoves (held : Bool)
  /-- Direct call with `bounds_preserves_extents()`. -/
  | contractedPreserves
  deriving DecidableEq, Repr

/-- The `Frame` that `index_extent.rs::frame_of` assigns to a call site.
Indirect callbacks and uncontracted direct calls always receive `.unstated`. -/
def resolveCallFrame : CallSite → Frame
  | .indirectCallback _ => .unstated
  | .uncontractedDirect _ => .unstated
  | .contractedReadOnly held => .closed [.mk .reads none] held
  | .contractedMoves held => .closed [.mk .moves none] held
  | .contractedPreserves => .preserves

/-- The call-site precondition `(actual, hypothetical)` judgement recorded by
`index_extent.rs::call`. Any uncontracted or indirect call receiving a pointer
argument records `.unresolved 0` (`bounds-missing-extent`). -/
def callSiteJudgement : CallSite → Outcome × Outcome
  | .indirectCallback true => (.unresolved 0, .unresolved 0)
  | .uncontractedDirect true => (.unresolved 0, .unresolved 0)
  | .indirectCallback false => (.inBounds, .inBounds)
  | .uncontractedDirect false => (.inBounds, .inBounds)
  | .contractedReadOnly false => (.inBounds, .inBounds)
  | .contractedReadOnly true => (.held 1, .inBounds)
  | .contractedMoves false => (.inBounds, .inBounds)
  | .contractedMoves true => (.held 1, .inBounds)
  | .contractedPreserves => (.inBounds, .inBounds)

/-- State after applying a call's frame (`apply_calls` -> `Facts::call_frame`). -/
def postCallState (site : CallSite) (s : State) : State :=
  callFrame (resolveCallFrame site) s

/-- Lookup of a variable's surviving pointer fact in `s`. -/
def lookupPointer (x : Nat) (s : State) : Option PFact :=
  s.pointers.find? (fun p => p.var == x)

/-- Convert a `Decision` and `PFact.held` standing into `(actual, hypothetical)`.
After a call, reachability is not definite (`state.definite = false`), so any
violation is `.violation false` (unresolved reachability, never `Unsafe`). -/
def accessJudgement (d : Decision) (held : Bool) : Outcome × Outcome :=
  match d with
  | .inBounds => if held then (.held 1, .inBounds) else (.inBounds, .inBounds)
  | .outOfBounds => (.violation false, .violation false)
  | .undecided _ => (.unresolved 0, .unresolved 0)

/-- Obligation list for a call `site` followed by `x[idx]` (assuming every
surviving extent has element count `extentLen`). -/
def postCallObligations (site : CallSite) (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact) : List (Outcome × Outcome) :=
  [callSiteJudgement site,
    match lookupPointer x (postCallState site s) with
    | none => (.unresolved 0, .unresolved 0)
    | some pf => accessJudgement (elementAccess (some (.const extentLen)) idx) pf.held]

/-- Bounds verdict for a call `site` followed by `x[idx]`. -/
def boundsVerdictAfterCall (site : CallSite) (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact) : Verdict :=
  boundsVerdict (postCallObligations site s x extentLen idx) 0

/-! ## Core frame-withdrawal theorems -/

/-- Indirect callbacks always resolve to `Frame.unstated`. -/
theorem indirect_callback_frame_is_unstated (hasPtrArg : Bool) :
    resolveCallFrame (.indirectCallback hasPtrArg) = .unstated := rfl

/-- Uncontracted direct calls always resolve to `Frame.unstated`. -/
theorem uncontracted_direct_frame_is_unstated (hasPtrArg : Bool) :
    resolveCallFrame (.uncontractedDirect hasPtrArg) = .unstated := rfl

/-- Every pointer fact surviving an indirect callback is source-established
(`p.source = true`); every non-source extent is withdrawn. -/
theorem indirect_callback_withdraws_non_source_extent (hasPtrArg : Bool)
    (s : State) (p : PFact)
    (hp : p ∈ (postCallState (.indirectCallback hasPtrArg) s).pointers) :
    p.source = true := by
  simp [postCallState, resolveCallFrame, callFrame, withdrawNonSource] at hp
  exact hp.2

/-- Every pointer fact surviving an uncontracted direct call is
source-established (`p.source = true`). -/
theorem uncontracted_direct_withdraws_non_source_extent (hasPtrArg : Bool)
    (s : State) (p : PFact)
    (hp : p ∈ (postCallState (.uncontractedDirect hasPtrArg) s).pointers) :
    p.source = true := by
  simp [postCallState, resolveCallFrame, callFrame, withdrawNonSource] at hp
  exact hp.2

/-- Helper: if no surviving pointer in `s'` has `var == x`, `lookupPointer x s'`
is `none`. -/
theorem lookupPointer_none_of_all_non_source (s : State) (x : Nat)
    (h : ∀ p ∈ s.pointers, p.var = x → p.source = false) :
    lookupPointer x (withdrawNonSource s) = none := by
  unfold lookupPointer withdrawNonSource
  rw [List.find?_eq_none]
  intro p hp
  have hmem := List.mem_filter.mp hp
  simp only [beq_iff_eq]
  intro hvar
  have hfalse := h p hmem.1 hvar
  rw [hfalse] at hmem
  exact Bool.false_ne_true hmem.2

/-! ## Fail-closed bounds theorems (never `.safe`) -/

/-- Passing a pointer argument to an indirect callback (`cb(p)`) ALWAYS
prevents `.safe`, regardless of whether `p` was derived from a local fixed
array or an allocation. -/
theorem indirect_callback_with_ptr_arg_never_safe (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact) :
    boundsVerdictAfterCall (.indirectCallback true) s x extentLen idx ≠ .safe := by
  intro hsafe
  have hall := QCore.IndexExtent.safe_only_when_every_obligation_discharges
    (postCallObligations (.indirectCallback true) s x extentLen idx) 0 hsafe
  have hmem : (Outcome.unresolved 0, Outcome.unresolved 0) ∈
      postCallObligations (.indirectCallback true) s x extentLen idx := by
    simp [postCallObligations, callSiteJudgement]
  have hclear := hall.2 (.unresolved 0, .unresolved 0) hmem
  simp [Outcome.clear] at hclear

/-- Passing a pointer argument to an indirect callback (`cb(p)`) yields
`.unknown` (never `.safe`, never `.pending`, never `.unsafe`). -/
theorem indirect_callback_with_ptr_arg_is_unknown (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact) :
    boundsVerdictAfterCall (.indirectCallback true) s x extentLen idx = .unknown := by
  unfold boundsVerdictAfterCall postCallObligations
  cases lookupPointer x (postCallState (.indirectCallback true) s) with
  | none => dsimp only; rfl
  | some pf =>
      cases elementAccess (some (.const extentLen)) idx with
      | inBounds =>
          cases h : pf.held <;> (dsimp only; rw [h]; rfl)
      | outOfBounds => dsimp only; rfl
      | undecided _ => dsimp only; rfl

/-- Even a 0-argument indirect callback (`cb()`) withdraws every non-source
extent, so accessing `x[idx]` afterward never certifies `.safe`. -/
theorem indirect_callback_non_source_access_never_safe (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact)
    (hns : ∀ p ∈ s.pointers, p.var = x → p.source = false) :
    boundsVerdictAfterCall (.indirectCallback false) s x extentLen idx ≠ .safe := by
  have hnone : lookupPointer x (postCallState (.indirectCallback false) s) = none := by
    simpa [postCallState, resolveCallFrame, callFrame] using
      lookupPointer_none_of_all_non_source s x hns
  unfold boundsVerdictAfterCall postCallObligations
  rw [hnone]
  dsimp only
  decide

/-- An uncontracted direct call across a non-source extent (`opaque(); p[0] = 1;`
or `opaque(p); p[0] = 1;`) never certifies `.safe`. -/
theorem uncontracted_direct_non_source_access_never_safe (hasPtrArg : Bool)
    (s : State) (x : Nat) (extentLen : Nat) (idx : IndexFact)
    (hns : ∀ p ∈ s.pointers, p.var = x → p.source = false) :
    boundsVerdictAfterCall (.uncontractedDirect hasPtrArg) s x extentLen idx ≠ .safe := by
  have hnone : lookupPointer x (postCallState (.uncontractedDirect hasPtrArg) s) = none := by
    simpa [postCallState, resolveCallFrame, callFrame] using
      lookupPointer_none_of_all_non_source s x hns
  unfold boundsVerdictAfterCall postCallObligations
  rw [hnone]
  cases hasPtrArg <;> (dsimp only; decide)

/-- A held read-only frame (`bounds_review_pending`) never certifies `.safe`
for an actual judgement. -/
theorem held_read_only_never_certifies_safe (s : State) (x : Nat)
    (extentLen : Nat) (idx : IndexFact) :
    boundsVerdictAfterCall (.contractedReadOnly true) s x extentLen idx ≠ .safe := by
  exact QCore.IndexExtent.held_never_safe
    (postCallObligations (.contractedReadOnly true) s x extentLen idx) 0
    (.held 1, .inBounds)
    (by simp [postCallObligations, callSiteJudgement])
    rfl

/-! ## Positive bounds controls (`.safe`) -/

/-- A source-established automatic fixed array (`int a[4];`) survives a pure
scalar call (`pure_scalar(1)`) and certifies `.safe` on an in-bounds write. -/
theorem pure_scalar_call_preserves_source_array (x : Nat) :
    let s : State := { pointers := [.mk x true none false], scalars := [] }
    boundsVerdictAfterCall (.uncontractedDirect false) s x 4 (.const 0) = .safe := by
  simp [boundsVerdictAfterCall, postCallObligations, postCallState, resolveCallFrame,
    callFrame, withdrawNonSource, lookupPointer, callSiteJudgement, accessJudgement,
    elementAccess, QCore.IndexExtent.contained, boundsVerdict, QCore.IndexExtent.decide4,
    Outcome.clear, Outcome.isHeld, PFact.source, PFact.var, PFact.held]
  rfl

/-- A resolved closed read-only frame (`bounds_frame_reads`) preserves a
non-source extent and certifies `.safe` on an in-bounds write. -/
theorem contracted_read_only_preserves_non_source_extent (x : Nat) :
    let s : State := { pointers := [.mk x false none false], scalars := [] }
    boundsVerdictAfterCall (.contractedReadOnly false) s x 4 (.const 0) = .safe := by
  simp [boundsVerdictAfterCall, postCallObligations, postCallState, resolveCallFrame,
    callFrame, QCore.IndexExtentFrames.touch, lookupPointer, callSiteJudgement,
    accessJudgement, elementAccess, QCore.IndexExtent.contained, boundsVerdict,
    QCore.IndexExtent.decide4, Outcome.clear, Outcome.isHeld, PFact.var, PFact.held]
  rfl

/-! ## Custody callback-spanning boundary -/

/-- Custody call forms spanning a live `q_alloc()` pointer before `q_free(p)`. -/
inductive CustodyCallKind where
  /-- Invoking an open callback `cb(p)` on a live allocation. -/
  | openCallbackOnLivePtr
  /-- Passing the address of a live allocation `cb(&p)` to an open callback. -/
  | openCallbackOnPtrSlot
  /-- Calling an uncontracted function `opaque(p)` on a live allocation. -/
  | uncontractedCallOnLivePtr
  /-- Calling a contracted read-only borrow `r_borrow_code(p)` before `q_free(p)`. -/
  | contractedReadOnlyBorrow
  deriving DecidableEq, Repr

/-- Custody verdict for `p = q_alloc(); <call>; q_free(p);` (`legacy_c.rs`). -/
def custodyVerdict : CustodyCallKind → Verdict
  | .openCallbackOnLivePtr => .unknown
  | .openCallbackOnPtrSlot => .unknown
  | .uncontractedCallOnLivePtr => .unknown
  | .contractedReadOnlyBorrow => .safe

theorem custody_open_callback_never_safe :
    custodyVerdict .openCallbackOnLivePtr = .unknown ∧
      custodyVerdict .openCallbackOnLivePtr ≠ .safe := by
  decide

theorem custody_open_callback_slot_never_safe :
    custodyVerdict .openCallbackOnPtrSlot = .unknown ∧
      custodyVerdict .openCallbackOnPtrSlot ≠ .safe := by
  decide

theorem custody_uncontracted_call_never_safe :
    custodyVerdict .uncontractedCallOnLivePtr = .unknown ∧
      custodyVerdict .uncontractedCallOnLivePtr ≠ .safe := by
  decide

theorem custody_contracted_borrow_safe :
    custodyVerdict .contractedReadOnlyBorrow = .safe := rfl

/-! ## Shared conformance vectors -/

theorem boundary_vectors_hold :
    let srcState : State := { pointers := [.mk 0 true none false], scalars := [] }
    let heapState : State := { pointers := [.mk 0 false none false], scalars := [] }
    boundsVerdictAfterCall (.indirectCallback true) srcState 0 4 (.const 0) = .unknown ∧
    boundsVerdictAfterCall (.indirectCallback true) heapState 0 4 (.const 0) = .unknown ∧
    boundsVerdictAfterCall (.indirectCallback false) heapState 0 4 (.const 0) = .unknown ∧
    boundsVerdictAfterCall (.uncontractedDirect false) heapState 0 4 (.const 0) = .unknown ∧
    boundsVerdictAfterCall (.uncontractedDirect false) srcState 0 4 (.const 0) = .safe ∧
    boundsVerdictAfterCall (.contractedReadOnly false) heapState 0 4 (.const 0) = .safe ∧
    boundsVerdictAfterCall (.contractedReadOnly true) heapState 0 4 (.const 0) = .pending ∧
    custodyVerdict .openCallbackOnLivePtr = .unknown ∧
    custodyVerdict .contractedReadOnlyBorrow = .safe := by
  decide

end QCore.CallbackSpanningRelations

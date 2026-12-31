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

/-!
# Pointer-Valued Return Reads: Load vs. Interior Address
(card `W45-RETURN-POINTER-RESULT-READS`)

Models the classification of pointer-valued `return` reads in
`crates/qcore-c-gateway/src/typed_access_positions.rs`
(`StatementIndex::returned`) and
`crates/qcore-c-gateway/src/derived_member_return.rs` (`admit_derived_returns`):

* **Pointer loads** (`B->ptr`, `B->a->ptr`, `B->elems[i]` where the loaded
  member/element has an object pointer type, not array decay, not `&`, not a
  union member, and not `volatile`/`_Atomic`) through an untracked/never-bound,
  live, checked non-null root emit full base/chain dereference obligations and
  an escape-free exit (`NoOp`) carrying no owned custody.
* **Interior addresses** (`&B->F` and array-member decay `B->arr`) are NEVER
  lowered to an escape-free exit: on the ordinary route they are strictly
  refused, and on the derived-return route (`admit_derived_returns`) they
  require derived provenance (`Derived(Borrowed, nullable)`) so a caller can
  neither free the returned interior pointer nor free `B` and continue using
  the result unaccused.
* **Fail-closed refusals**: union pointer members, `volatile`/`_Atomic`
  pointer members, bound/tracked roots, released roots, and unchecked-NULL
  roots are strictly refused.

Rust–Lean correspondence is trust boundary 28, maintained by review.
-/

namespace QCore.ReturnPointerResultReads

/-- Syntactic and member-typed kind of a pointer-valued `return` read. -/
inductive ReturnExprKind where
  /-- `B->ptr` where `ptr` is an object pointer member. -/
  | pointerMemberLoad
  /-- `B->a->ptr` where each link and final member are object pointers. -/
  | pointerChainLoad
  /-- `B->elems[i]` where `elems` is a pointer array (`T *[]`) or `T **`. -/
  | pointerElementLoad
  /-- `&B->F` (interior address of a member). -/
  | addressOfMember
  /-- `B->arr` where `arr` is an array member decaying to a pointer. -/
  | arrayMemberDecay
  /-- Any other pointer-valued return expression. -/
  | other
  deriving DecidableEq, Repr

/-- Whether `k` is a pointer load (not an interior address). -/
def isPointerLoad : ReturnExprKind → Bool
  | .pointerMemberLoad | .pointerChainLoad | .pointerElementLoad => true
  | .addressOfMember | .arrayMemberDecay | .other => false

/-- Whether `k` is an interior address (`&B->F` or array-member decay `B->arr`). -/
def isInteriorAddress : ReturnExprKind → Bool
  | .addressOfMember | .arrayMemberDecay => true
  | .pointerMemberLoad | .pointerChainLoad | .pointerElementLoad | .other => false

/-- Typed and flow-level facts for a pointer-valued `return` read. -/
structure ReturnReadFacts where
  kind : ReturnExprKind
  /-- Final expression has an object pointer type (not function pointer, not integer). -/
  objectPointerResult : Bool
  /-- Any member step along the path traverses a `union`. -/
  isUnion : Bool
  /-- Any accessed type along the path is `volatile` or `_Atomic`. -/
  isVolatileOrAtomic : Bool
  /-- Root satisfies the never-bound / not-`may_bind` premise (constraint 5b). -/
  rootNeverBound : Bool
  /-- Root has not been released on any reaching path. -/
  rootNotReleased : Bool
  /-- Root is checked non-null on the reaching path (no unchecked-NULL dereference). -/
  rootCheckedNonNull : Bool
  /-- Whether analysis is running on the derived-return CFG (`admit_derived_returns`). -/
  admitDerivedReturns : Bool
  deriving DecidableEq, Repr

/-- Lowering outcome of a pointer-valued `return` read. -/
inductive LoweringOutcome where
  /-- Emits base/chain dereference obligations and an escape-free `NoOp` exit. -/
  | escapeFreeLoad
  /-- Emits a `DerivedMemberReturn` binding for `W43-RESULT-ALIAS-RETURNED`. -/
  | derivedBinding
  /-- Fail-closed refusal (`Unknown` / accused). -/
  | refused
  deriving DecidableEq, Repr

/-- Custody summary result published for a lowered return. -/
inductive PublishedResult where
  | none
  | derivedBorrowed
  | owned
  | unpublished
  deriving DecidableEq, Repr

/-- Ordinary non-derived return route (`typed_access_positions::StatementIndex::returned`). -/
def classifyOrdinary (f : ReturnReadFacts) : LoweringOutcome :=
  if isPointerLoad f.kind
      && f.objectPointerResult
      && !f.isUnion
      && !f.isVolatileOrAtomic
      && f.rootNeverBound
      && f.rootNotReleased
      && f.rootCheckedNonNull then
    .escapeFreeLoad
  else
    .refused

/-- Full pointer-valued return classification across both ordinary and derived-return CFGs. -/
def classifyReturn (f : ReturnReadFacts) : LoweringOutcome :=
  if isInteriorAddress f.kind then
    if f.admitDerivedReturns
        && f.objectPointerResult
        && !f.isUnion
        && !f.isVolatileOrAtomic
        && f.rootNeverBound
        && f.rootNotReleased
        && (f.kind != .addressOfMember || f.rootCheckedNonNull) then
      .derivedBinding
    else
      .refused
  else
    classifyOrdinary f

/-- Published return custody mode corresponding to a lowering outcome. -/
def publishedResult : LoweringOutcome → PublishedResult
  | .escapeFreeLoad => .none
  | .derivedBinding => .derivedBorrowed
  | .refused => .unpublished

/-- Whether a lowering outcome escapes owned custody from the callee. -/
def escapesOwnedCustody (o : LoweringOutcome) : Bool :=
  match publishedResult o with
  | .owned => true
  | .none | .derivedBorrowed | .unpublished => false

/-- Caller outcome when freeing a function's returned pointer. -/
inductive CallerVerdict where
  | discharged
  | invalidRelease
  | useAfterRelease
  | refused
  deriving DecidableEq, Repr

/-- Caller attempting to free the returned pointer. -/
def callerFreeReturned (r : PublishedResult) : CallerVerdict :=
  match r with
  | .owned => .discharged
  | .derivedBorrowed => .invalidRelease
  | .none | .unpublished => .refused

/-- Caller freeing the base argument `B` and then using the returned pointer. -/
def callerUseAfterBaseFree (r : PublishedResult) : CallerVerdict :=
  match r with
  | .derivedBorrowed => .useAfterRelease
  | .owned | .none => .discharged
  | .unpublished => .refused

-- ============================================================================
-- Positive pointer-load theorems
-- ============================================================================

theorem pointer_member_load_untracked_is_escape_free (f : ReturnReadFacts)
    (hk : f.kind = .pointerMemberLoad)
    (hp : f.objectPointerResult = true)
    (hu : f.isUnion = false)
    (hv : f.isVolatileOrAtomic = false)
    (hb : f.rootNeverBound = true)
    (hr : f.rootNotReleased = true)
    (hn : f.rootCheckedNonNull = true) :
    classifyReturn f = .escapeFreeLoad := by
  simp [classifyReturn, classifyOrdinary, isInteriorAddress, isPointerLoad,
        hk, hp, hu, hv, hb, hr, hn]

theorem pointer_chain_load_untracked_is_escape_free (f : ReturnReadFacts)
    (hk : f.kind = .pointerChainLoad)
    (hp : f.objectPointerResult = true)
    (hu : f.isUnion = false)
    (hv : f.isVolatileOrAtomic = false)
    (hb : f.rootNeverBound = true)
    (hr : f.rootNotReleased = true)
    (hn : f.rootCheckedNonNull = true) :
    classifyReturn f = .escapeFreeLoad := by
  simp [classifyReturn, classifyOrdinary, isInteriorAddress, isPointerLoad,
        hk, hp, hu, hv, hb, hr, hn]

theorem pointer_element_load_untracked_is_escape_free (f : ReturnReadFacts)
    (hk : f.kind = .pointerElementLoad)
    (hp : f.objectPointerResult = true)
    (hu : f.isUnion = false)
    (hv : f.isVolatileOrAtomic = false)
    (hb : f.rootNeverBound = true)
    (hr : f.rootNotReleased = true)
    (hn : f.rootCheckedNonNull = true) :
    classifyReturn f = .escapeFreeLoad := by
  simp [classifyReturn, classifyOrdinary, isInteriorAddress, isPointerLoad,
        hk, hp, hu, hv, hb, hr, hn]

theorem escape_free_load_escapes_no_owned_custody (f : ReturnReadFacts) :
    escapesOwnedCustody (classifyReturn f) = false := by
  cases h : classifyReturn f <;> simp [escapesOwnedCustody, publishedResult]

-- ============================================================================
-- Interior-address separation theorems (NEVER escape-free)
-- ============================================================================

theorem address_of_member_never_escape_free (f : ReturnReadFacts)
    (hk : f.kind = .addressOfMember) :
    classifyReturn f ≠ .escapeFreeLoad := by
  unfold classifyReturn
  simp [isInteriorAddress, hk]
  split <;> decide

theorem array_member_decay_never_escape_free (f : ReturnReadFacts)
    (hk : f.kind = .arrayMemberDecay) :
    classifyReturn f ≠ .escapeFreeLoad := by
  unfold classifyReturn
  simp [isInteriorAddress, hk]
  split <;> decide

theorem ordinary_route_refuses_interior_addresses (f : ReturnReadFacts)
    (hi : isInteriorAddress f.kind = true) :
    classifyOrdinary f = .refused := by
  cases hk : f.kind <;> simp [isInteriorAddress, hk] at hi
  · simp [classifyOrdinary, isPointerLoad, hk]
  · simp [classifyOrdinary, isPointerLoad, hk]

theorem interior_address_requires_derived_provenance (f : ReturnReadFacts)
    (hi : isInteriorAddress f.kind = true)
    (hnot : classifyReturn f ≠ .refused) :
    classifyReturn f = .derivedBinding ∧ f.admitDerivedReturns = true := by
  unfold classifyReturn at hnot ⊢
  simp [hi] at hnot ⊢
  exact ⟨hnot, hnot.1⟩

-- ============================================================================
-- Fail-closed refusal theorems
-- ============================================================================

theorem union_member_refused (f : ReturnReadFacts)
    (hu : f.isUnion = true) :
    classifyReturn f = .refused := by
  unfold classifyReturn classifyOrdinary
  cases isInteriorAddress f.kind <;> simp [hu]

theorem volatile_or_atomic_refused (f : ReturnReadFacts)
    (hv : f.isVolatileOrAtomic = true) :
    classifyReturn f = .refused := by
  unfold classifyReturn classifyOrdinary
  cases isInteriorAddress f.kind <;> simp [hv]

theorem bound_root_refused (f : ReturnReadFacts)
    (hb : f.rootNeverBound = false) :
    classifyReturn f = .refused := by
  unfold classifyReturn classifyOrdinary
  cases isInteriorAddress f.kind <;> simp [hb]

theorem released_root_refused (f : ReturnReadFacts)
    (hr : f.rootNotReleased = false) :
    classifyReturn f = .refused := by
  unfold classifyReturn classifyOrdinary
  cases isInteriorAddress f.kind <;> simp [hr]

theorem unchecked_null_load_refused (f : ReturnReadFacts)
    (hn : f.rootCheckedNonNull = false) :
    classifyOrdinary f = .refused := by
  simp [classifyOrdinary, hn]

theorem unchecked_null_address_of_member_refused (f : ReturnReadFacts)
    (hk : f.kind = .addressOfMember)
    (hn : f.rootCheckedNonNull = false) :
    classifyReturn f = .refused := by
  simp [classifyReturn, isInteriorAddress, hk, hn]

-- ============================================================================
-- Caller safety theorems for derived interior addresses
-- ============================================================================

theorem derived_interior_refuses_caller_free (f : ReturnReadFacts)
    (hi : isInteriorAddress f.kind = true)
    (hnot : classifyReturn f ≠ .refused) :
    callerFreeReturned (publishedResult (classifyReturn f)) = .invalidRelease := by
  have ⟨hd, _⟩ := interior_address_requires_derived_provenance f hi hnot
  simp [hd, publishedResult, callerFreeReturned]

theorem derived_interior_accuses_use_after_base_free (f : ReturnReadFacts)
    (hi : isInteriorAddress f.kind = true)
    (hnot : classifyReturn f ≠ .refused) :
    callerUseAfterBaseFree (publishedResult (classifyReturn f)) = .useAfterRelease := by
  have ⟨hd, _⟩ := interior_address_requires_derived_provenance f hi hnot
  simp [hd, publishedResult, callerUseAfterBaseFree]

end QCore.ReturnPointerResultReads

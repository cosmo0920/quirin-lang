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

import QCore.IndirectCalls

/-!
# Callback registry outside the calling frame
(card CG22-REGISTRY-OUTSIDE-THE-FRAME, gateway rules 11p, 13w)

Formalizes the fail-closed conformance boundary for callback registries
accessed outside the calling frame, corresponding to:

* `crates/qcore-c-gateway/src/indirect_calls.rs` (`resolve`, `through_pointer`,
  `const_pointer_place`, `place_inits`, `Open`, `join_over`)
* `crates/qcore-c-gateway/src/legacy_indirect_calls.rs` (`function_edits`,
  `rewrite_unit`)

Key invariants proved:
1. A callback registry accessed through a formal parameter
   (`struct Reg *r; r->fn(p);`, `r->table[i](p);`, or a caller-supplied formal
   struct `const struct Reg r; r.fn(p);`) or a mutable file-scope function
   pointer (`static void (*g_fn)(void *);`) has no closed registration in force
   in the calling body. It resolves to an open candidate set, is never
   rewritten, and stays `Unknown` (never `Safe`), **even when another function
   in the same translation unit writes a contracted callback into it**.
2. A mutable function pointer whose return type is `const`-qualified
   (`const void *(*)(void *)`) or whose parameter is a `const` function pointer
   (`void (*)(void (*const)(int))`) is never classified as a constant table
   (`const_pointer_place`).
3. Positive control: an in-frame local function pointer initialized to a
   contracted callee (address not taken) or a direct contracted call closes its
   candidate set and certifies `Safe` when the callee's contract discharges.
4. Soundness witness: even when another function in the same TU registers a
   `safe` callback, an outside-the-frame registry can hold an `unsafe_` callee
   at runtime; closing it to the TU helper's callback would miss that
   violation.
-/

namespace QCore.RegistryOutsideFrame

open QCore.IndirectCalls (Verdict Covers join joinOver an_open_set_is_unknown)

/-! ## Callee provenance and translation-unit registration state -/

/-- Provenance of a call site's callee expression. -/
inductive CalleeOrigin where
  /-- Member read through a formal pointer (`struct Reg *r; r->fn(p);` or
      `(*r).fn(p);` or `r->sub.fn(p);`). -/
  | formalMember
  /-- Array element read through a formal pointer (`struct Reg *r;
      r->table[i](p);`). -/
  | formalTableElement
  /-- Member of a caller-supplied formal struct passed by value
      (`const struct Reg r; r.fn(p);`). -/
  | formalByValueMember
  /-- File-scope mutable static function pointer (`static void (*g_fn)(void *);`
      or `static const void *(*g_fn)(void *);`). -/
  | mutableFileScopeStatic
  /-- In-frame automatic local function pointer initialized to a contracted
      callee, address never taken (`int (*const fn)(void *) = r_borrow_code;`). -/
  | inFrameLocalConst
  /-- Direct call to a contracted function designator. -/
  | directContracted
  deriving DecidableEq, Repr

/-- Whether another function in the same translation unit writes a contracted
    callback into the registry or global pointer. -/
structure TuRegistrationState where
  registeredInOtherFn : Bool
  deriving DecidableEq, Repr

/-- Open-set refusal reasons matching `indirect_calls::Open`. -/
inductive OpenReason where
  | memberThroughPointer
  | unreadTable
  | mutableStatic
  deriving DecidableEq, Repr

/-- Whether a callee origin lies outside the calling frame's closed
    registrations. -/
def isOutsideFrame : CalleeOrigin → Bool
  | .formalMember => true
  | .formalTableElement => true
  | .formalByValueMember => true
  | .mutableFileScopeStatic => true
  | .inFrameLocalConst => false
  | .directContracted => false

/-- Open-set classification matching `indirect_calls::resolve`. -/
def openReason : CalleeOrigin → Option OpenReason
  | .formalMember => some .memberThroughPointer
  | .formalTableElement => some .memberThroughPointer
  | .formalByValueMember => some .unreadTable
  | .mutableFileScopeStatic => some .mutableStatic
  | .inFrameLocalConst => none
  | .directContracted => none

/-- Whether the calling body establishes a closed candidate set for `origin`.
    Facts written by other functions in the same TU (`tu.registeredInOtherFn`)
    are intentionally ignored: no interprocedural registration is assumed. -/
def isClosedInFrame (origin : CalleeOrigin) (_tu : TuRegistrationState) : Bool :=
  !isOutsideFrame origin

/-- Whether `legacy_indirect_calls::rewrite_unit` rewrites the call site. -/
def siteRewritten (origin : CalleeOrigin) (tu : TuRegistrationState) : Bool :=
  match origin with
  | .inFrameLocalConst => isClosedInFrame origin tu
  | _ => false

/-- Call-site verdict from `joinOver` over the resolved candidate verdicts. -/
def siteVerdict (origin : CalleeOrigin) (tu : TuRegistrationState)
    (candidateVerdicts : List Verdict) : Verdict :=
  joinOver (isClosedInFrame origin tu) candidateVerdicts

/-! ## Outside-the-frame fail-closed theorems -/

/-- Every outside-the-frame origin stays open (`isClosedInFrame = false`),
    independent of whether another function in the same TU writes a contracted
    callback into it. -/
theorem outside_frame_ignores_tu_registration (origin : CalleeOrigin)
    (tu : TuRegistrationState) (h : isOutsideFrame origin = true) :
    isClosedInFrame origin tu = false := by
  simp [isClosedInFrame, h]

/-- Every outside-the-frame origin produces an explicit `OpenReason`. -/
theorem outside_frame_has_open_reason (origin : CalleeOrigin)
    (h : isOutsideFrame origin = true) :
    (openReason origin).isSome = true := by
  cases origin <;> simp_all [isOutsideFrame, openReason]

/-- `struct Reg *r; r->fn(p);` stays `Unknown` (never `Safe`), even when
    another function in the same TU sets `r->fn = safe_cb`. -/
theorem formal_member_is_unknown (tu : TuRegistrationState) (vs : List Verdict) :
    siteVerdict .formalMember tu vs = .unknown ∧
      siteVerdict .formalMember tu vs ≠ .safe := by
  have h : siteVerdict .formalMember tu vs = .unknown := by
    unfold siteVerdict isClosedInFrame isOutsideFrame
    exact an_open_set_is_unknown vs
  exact ⟨h, by rw [h]; decide⟩

/-- `struct Reg *r; r->table[i](p);` stays `Unknown` (never `Safe`), even when
    another function in the same TU populates `r->table`. -/
theorem formal_table_element_is_unknown (tu : TuRegistrationState) (vs : List Verdict) :
    siteVerdict .formalTableElement tu vs = .unknown ∧
      siteVerdict .formalTableElement tu vs ≠ .safe := by
  have h : siteVerdict .formalTableElement tu vs = .unknown := by
    unfold siteVerdict isClosedInFrame isOutsideFrame
    exact an_open_set_is_unknown vs
  exact ⟨h, by rw [h]; decide⟩

/-- A member of a caller-supplied formal struct (`const struct Reg r; r.fn(p);`)
    stays `Unknown` (never `Safe`). -/
theorem formal_by_value_member_is_unknown (tu : TuRegistrationState) (vs : List Verdict) :
    siteVerdict .formalByValueMember tu vs = .unknown ∧
      siteVerdict .formalByValueMember tu vs ≠ .safe := by
  have h : siteVerdict .formalByValueMember tu vs = .unknown := by
    unfold siteVerdict isClosedInFrame isOutsideFrame
    exact an_open_set_is_unknown vs
  exact ⟨h, by rw [h]; decide⟩

/-- A file-scope mutable `static void (*g_fn)(void *);` set in another function
    stays `Unknown` (never `Safe`). -/
theorem mutable_file_scope_static_is_unknown (tu : TuRegistrationState) (vs : List Verdict) :
    siteVerdict .mutableFileScopeStatic tu vs = .unknown ∧
      siteVerdict .mutableFileScopeStatic tu vs ≠ .safe := by
  have h : siteVerdict .mutableFileScopeStatic tu vs = .unknown := by
    unfold siteVerdict isClosedInFrame isOutsideFrame
    exact an_open_set_is_unknown vs
  exact ⟨h, by rw [h]; decide⟩

/-- General fail-closed theorem: no outside-the-frame origin can ever certify
    `Safe`, regardless of TU helper registrations or candidate verdicts. -/
theorem outside_frame_never_safe (origin : CalleeOrigin) (tu : TuRegistrationState)
    (vs : List Verdict) (h : isOutsideFrame origin = true) :
    siteVerdict origin tu vs = .unknown ∧ siteVerdict origin tu vs ≠ .safe := by
  have hv : siteVerdict origin tu vs = .unknown := by
    unfold siteVerdict
    rw [outside_frame_ignores_tu_registration origin tu h]
    exact an_open_set_is_unknown vs
  exact ⟨hv, by rw [hv]; decide⟩

/-- Outside-the-frame call sites are never rewritten by route G. -/
theorem outside_frame_never_rewritten (origin : CalleeOrigin) (tu : TuRegistrationState)
    (h : isOutsideFrame origin = true) :
    siteRewritten origin tu = false := by
  cases origin <;> simp_all [isOutsideFrame, siteRewritten]

/-! ## Declarator constness (`const_pointer_place` soundness fix) -/

/-- Abstract shape of a function-pointer place's desugared C type. -/
inductive FnPtrDeclarator where
  /-- `RET (*const)(PARAMS)` (including desugared `const cb_t`). -/
  | constFnPtr
  /-- `fn_t *const` (const pointer to a function typedef). -/
  | constFnTypedefPtr
  /-- `const RET (*)(PARAMS)`: mutable pointer to function returning `const`. -/
  | mutableReturningConst
  /-- `RET (*)(void (*const)(int))`: mutable pointer taking a `const` fnptr. -/
  | mutableWithConstParam
  /-- `RET (*)(PARAMS)` or `fn_t *`: plain mutable function pointer. -/
  | mutablePlain
  deriving DecidableEq, Repr

/-- Exact model of `indirect_calls::const_pointer_place`: true only when the
    pointer declarator itself is `const`-qualified. -/
def isConstFnPtr : FnPtrDeclarator → Bool
  | .constFnPtr => true
  | .constFnTypedefPtr => true
  | .mutableReturningConst => false
  | .mutableWithConstParam => false
  | .mutablePlain => false

/-- Neither a `const`-qualified return type nor a `const`-qualified parameter
    makes a mutable function pointer a constant table. -/
theorem const_return_or_param_does_not_make_pointer_const :
    isConstFnPtr .mutableReturningConst = false ∧
      isConstFnPtr .mutableWithConstParam = false ∧
      isConstFnPtr .mutablePlain = false := by
  decide

/-- Truly `const`-qualified function pointers are accepted as constant places. -/
theorem true_const_fnptr_is_const :
    isConstFnPtr .constFnPtr = true ∧
      isConstFnPtr .constFnTypedefPtr = true := by
  decide

/-! ## Positive control theorems -/

/-- An in-frame local function pointer initialized to a contracted `Safe`
    callee closes its candidate set and certifies `Safe`. -/
theorem in_frame_local_contracted_is_safe (tu : TuRegistrationState) :
    siteVerdict .inFrameLocalConst tu [.safe] = .safe ∧
      siteRewritten .inFrameLocalConst tu = true := by
  simp [siteVerdict, isClosedInFrame, isOutsideFrame, siteRewritten, joinOver]

/-- A direct contracted `Safe` call certifies `Safe`. -/
theorem direct_contracted_is_safe (tu : TuRegistrationState) :
    siteVerdict .directContracted tu [.safe] = .safe := by
  simp [siteVerdict, isClosedInFrame, isOutsideFrame, joinOver]

/-- Closing an in-frame local still propagates an uncontracted (`Unknown`)
    callee's refusal. -/
theorem in_frame_local_unknown_callee_stays_unknown (tu : TuRegistrationState) :
    siteVerdict .inFrameLocalConst tu [.unknown] = .unknown := by
  simp [siteVerdict, isClosedInFrame, isOutsideFrame, joinOver]

/-! ## Soundness witness for rejecting cross-function TU registrations -/

/-- Even when another function in the same TU registers a `safe` callback
    (`calleeId = 0`), a caller outside the frame may supply an `unsafe_`
    callback (`calleeId = 1`). Closing the call to `{0}` would fail `Covers`
    and certify `Safe` while missing the `unsafe_` runtime target. -/
theorem caller_can_supply_unsafe_callee_despite_tu_helper :
    ∃ (verdict : Nat → Verdict) (runtimeVals tuRegistered : List Nat),
      ¬ Covers runtimeVals tuRegistered ∧
        joinOver true (tuRegistered.map verdict) = .safe ∧
        siteVerdict .formalMember ⟨true⟩ (tuRegistered.map verdict) = .unknown ∧
        ∃ x ∈ runtimeVals, verdict x = .unsafe_ := by
  refine ⟨fun n => if n = 0 then .safe else .unsafe_, [0, 1], [0], ?_, rfl, rfl, 1, by simp, rfl⟩
  intro h
  have := h 1 (by simp)
  simp at this

end QCore.RegistryOutsideFrame

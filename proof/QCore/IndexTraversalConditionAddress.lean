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

import QCore.ConditionCallDesugar

/-!
# Member-address comparisons in controlling expressions (card W43-INDEX-TRAVERSAL-CONDITION-ADDRESS)

Abstract soundness and fail-closed decision model for read-only
pointer-equality/inequality comparisons against the address of an addressable
non-union struct member (`p != &base->field`, `p == &base->field`,
`&base->field != p`, `p != &obj.field`, `p != &a->b->head`, optionally
parenthesized) implemented by `index_traversal::condition_address_comparison`
and `Parser::condition_access_routes` in `crates/qcore-c-gateway`.

* **Admission boundary.** Only call-free, brace-free, write/step-free `==` /
  `!=` comparisons between a declared pointer `p` and the address of an
  addressable non-union struct member (`&base->field`, `&obj.field`, or a
  bounded non-union member chain `&a->b->field`) are admitted. Calls, braces,
  writes/steps, non-equality operators (`<`, `<=`, `>`, `>=`), pointer
  arithmetic, unions, untyped roots, undeclared pointers, and descriptor names
  stay strictly refused fail-closed.
* **Dereference obligation preservation.** Taking `&base->field` or
  `&a->b->field` lowers to `IndirectScalarAccess` carrying the dereference
  obligation on `base` (and every intermediate pointer link on a chain) before
  the neutral branch decision, so a freed or unchecked-nullable `base` is
  always diagnosed and never erased into `Safe`.
* **No custody mutation.** A read-only address comparison binds, aliases,
  escapes, and releases nothing; its branch decision is neutral (`NoOp`).
* **Short-circuit composition.** Composing with
  `QCore.ConditionCallDesugar.the_desugaring_is_c_evaluation`, an address
  comparison on the right of `&&` (e.g. `list && head != &list->head`) runs if
  and only if the left guard holds.

## What this is not

A model of the admission, obligation, and short-circuit rules, as the gateway's
other Lean modules are. Faithful C token/type extraction and the Rust–Lean
correspondence are review premises (trust boundary 28). No bounds claim is made.
-/

namespace QCore.IndexTraversalConditionAddress

open QCore.ConditionCallDesugar

/-! ## Admission predicate -/

inductive ComparisonOp where
  | eq
  | ne
  | other
  deriving DecidableEq, Repr

inductive AddressKind where
  | derefMember
  | objectMember
  | derefChain
  | objectChain
  | other
  deriving DecidableEq, Repr

structure LeafInput where
  hasCall : Bool
  hasBraces : Bool
  hasWriteOrStep : Bool
  op : ComparisonOp
  addrKind : AddressKind
  pointerDeclared : Bool
  rootTyped : Bool
  memberAddressableNonUnion : Bool
  hasDescriptor : Bool
  deriving DecidableEq, Repr

/-- Exact admission predicate mirroring `condition_address_comparison` +
    `Parser::condition_access_routes`. -/
def admitConditionAddress (x : LeafInput) : Bool :=
  !x.hasCall &&
  !x.hasBraces &&
  !x.hasWriteOrStep &&
  (x.op == .eq || x.op == .ne) &&
  x.addrKind != .other &&
  x.pointerDeclared &&
  x.rootTyped &&
  x.memberAddressableNonUnion &&
  !x.hasDescriptor

theorem call_in_condition_refuses (x : LeafInput) (h : x.hasCall = true) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem braces_in_condition_refuses (x : LeafInput) (h : x.hasBraces = true) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem write_or_step_in_condition_refuses (x : LeafInput) (h : x.hasWriteOrStep = true) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem non_equality_op_refuses (x : LeafInput) (h : x.op = .other) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem other_address_kind_refuses (x : LeafInput) (h : x.addrKind = .other) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem undeclared_pointer_refuses (x : LeafInput) (h : x.pointerDeclared = false) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem untyped_root_refuses (x : LeafInput) (h : x.rootTyped = false) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem union_or_unaddressable_member_refuses (x : LeafInput)
    (h : x.memberAddressableNonUnion = false) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

theorem descriptor_refuses (x : LeafInput) (h : x.hasDescriptor = true) :
    admitConditionAddress x = false := by
  simp [admitConditionAddress, h]

/-! ## Lowered obligations -/

inductive CondObligation where
  | checkBase
  | checkChain
  | neutralBranch
  deriving DecidableEq, Repr

/-- Lowered obligation sequence emitted for each admitted address form. -/
def lowerObligations : AddressKind → List CondObligation
  | .derefMember => [.checkBase, .neutralBranch]
  | .objectMember => [.neutralBranch]
  | .derefChain => [.checkBase, .checkChain, .neutralBranch]
  | .objectChain => [.checkChain, .neutralBranch]
  | .other => []

theorem deref_member_emits_base_obligation :
    lowerObligations .derefMember = [.checkBase, .neutralBranch] := rfl

theorem object_member_emits_no_base_obligation :
    lowerObligations .objectMember = [.neutralBranch] := rfl

theorem deref_chain_emits_base_and_chain_obligations :
    lowerObligations .derefChain = [.checkBase, .checkChain, .neutralBranch] := rfl

/-! ## Flow soundness: freed and unchecked-nullable bases refuse -/

inductive BaseStatus where
  | unbound
  | liveNonNull
  | uncheckedNullable
  | released
  deriving DecidableEq, Repr

inductive Diag where
  | useAfterRelease
  | unknownAlias
  deriving DecidableEq, Repr

structure FlowState where
  base : BaseStatus
  chainValid : Bool
  deriving DecidableEq, Repr

def evalObligation : CondObligation → FlowState → FlowState × List Diag
  | .checkBase, st =>
      match st.base with
      | .unbound => (st, [])
      | .liveNonNull => (st, [])
      | .uncheckedNullable => (st, [.unknownAlias])
      | .released => (st, [.useAfterRelease])
  | .checkChain, st =>
      if st.chainValid then (st, []) else (st, [.unknownAlias])
  | .neutralBranch, st => (st, [])

def evalTrace : List CondObligation → FlowState → FlowState × List Diag
  | [], st => (st, [])
  | o :: rest, st =>
      let first := evalObligation o st
      let later := evalTrace rest first.1
      (later.1, first.2 ++ later.2)

/-- Dereferencing a released `base` in `p != &base->field` always records
    `useAfterRelease` and never mutates the abstract state. -/
theorem released_base_deref_refuses (st : FlowState) (h : st.base = .released) :
    Diag.useAfterRelease ∈ (evalTrace (lowerObligations .derefMember) st).2 ∧
      (evalTrace (lowerObligations .derefMember) st).1 = st := by
  simp [lowerObligations, evalTrace, evalObligation, h]

/-- Dereferencing an unchecked-nullable `base` in `p != &base->field` always
    records `unknownAlias` and never mutates the abstract state. -/
theorem unchecked_nullable_base_deref_refuses (st : FlowState)
    (h : st.base = .uncheckedNullable) :
    Diag.unknownAlias ∈ (evalTrace (lowerObligations .derefMember) st).2 ∧
      (evalTrace (lowerObligations .derefMember) st).1 = st := by
  simp [lowerObligations, evalTrace, evalObligation, h]

/-- A live non-null `base` in `p != &base->field` discharges cleanly and
    preserves custody state unchanged. -/
theorem live_nonnull_base_deref_is_clean (st : FlowState) (h : st.base = .liveNonNull) :
    (evalTrace (lowerObligations .derefMember) st).2 = [] ∧
      (evalTrace (lowerObligations .derefMember) st).1 = st := by
  simp [lowerObligations, evalTrace, evalObligation, h]

/-- An unbound/untracked `base` in `p != &base->field` discharges cleanly and
    preserves custody state unchanged. -/
theorem unbound_base_deref_is_clean (st : FlowState) (h : st.base = .unbound) :
    (evalTrace (lowerObligations .derefMember) st).2 = [] ∧
      (evalTrace (lowerObligations .derefMember) st).1 = st := by
  simp [lowerObligations, evalTrace, evalObligation, h]

/-- A direct struct-object member address `p != &obj.field` performs no
    pointer dereference and preserves custody state cleanly. -/
theorem object_member_preserves_state_cleanly (st : FlowState) :
    (evalTrace (lowerObligations .objectMember) st).2 = [] ∧
      (evalTrace (lowerObligations .objectMember) st).1 = st := by
  simp [lowerObligations, evalTrace, evalObligation]

/-- A multi-hop chain `p != &a->b->head` refuses when any intermediate link
    fails to resolve, even if the root `a` is live and non-null. -/
theorem invalid_chain_link_refuses (st : FlowState) (hb : st.base = .liveNonNull)
    (hc : st.chainValid = false) :
    Diag.unknownAlias ∈ (evalTrace (lowerObligations .derefChain) st).2 := by
  simp [lowerObligations, evalTrace, evalObligation, hb, hc]

/-! ## Short-circuit composition with `ConditionCallDesugar` -/

/-- An address comparison placed on the right of `&&` (e.g.
    `list && head != &list->head`) evaluates if and only if the left operand
    holds. -/
theorem desugared_condition_preserves_short_circuit_address_check
    (v : Nat → Bool) (a b : Cond CondObligation) :
    (run v (desugar (.and a b))).1 =
      (eval v a).1 ++ (if (eval v a).2 then (eval v b).1 else []) := by
  rw [the_desugaring_is_c_evaluation]
  exact and_evaluates_its_right_operand_only_when_the_left_holds v a b

/-! ## Decision vectors -/

def admissionVectors : List (LeafInput × Bool) :=
  [ ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, true),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .eq, addrKind := .objectMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, true),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefChain, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, true),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .eq, addrKind := .objectChain, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, true),
    ({ hasCall := true, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := true, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := true,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .other, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .other, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := false,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := false, memberAddressableNonUnion := true, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := false, hasDescriptor := false }, false),
    ({ hasCall := false, hasBraces := false, hasWriteOrStep := false,
       op := .ne, addrKind := .derefMember, pointerDeclared := true,
       rootTyped := true, memberAddressableNonUnion := true, hasDescriptor := true }, false) ]

theorem admission_vectors_hold :
    admissionVectors.all (fun (x, expected) => admitConditionAddress x == expected) = true := by
  decide

end QCore.IndexTraversalConditionAddress

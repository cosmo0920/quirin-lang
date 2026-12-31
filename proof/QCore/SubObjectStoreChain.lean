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

import QCore.SubObjectStore
import QCore.IndirectChainAccess

/-!
# Custody-free scalar stores through bounded member chains and nested aggregates (card W45-SUB-OBJECT-STORE-CHAIN)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_sub_object_store.rs`
(`read_destination`, `transfer`, `call_runs`) and `Parser::sub_object_store_statement`
in `crates/qcore-c-gateway/src/legacy_classify.rs`.

Card W45-SUB-OBJECT-STORES (`QCore.SubObjectStore`) reads one member selection
(after an optional subscript). This card extends **scalar** sub-object stores to
bounded member chains and nested aggregates (`rk->rk_conf.log_level = level`,
`a->b->f = v`, `a->b.c->f = v`, `(a)->b->f += v`, `a->items[i].f = v`),
composing `W44-INDIRECT-CHAIN-ACCESS`'s link obligations with the scalar
sub-object store effect:

* every intermediate step is either a complete, unambiguous, non-union,
  non-volatile embedded `struct` (`.` or `[i].` on a record array — same object)
  or a complete, unambiguous, non-union, non-volatile `struct POINTEE *` link
  (`->` or `[i].`/`[i]->` — dereferenced pointer link carrying W44's live,
  non-null obligation);
* total selections are bounded by `ChainedAccess.limit` (4);
* the final leaf is a non-volatile, non-atomic scalar member (never a pointer,
  never a union, never a descriptor);
* the stored RHS value is custody-free (no tracked pointer, no tracked
  descriptor, no uncontracted call);
* an admitted store preserves the entire resource frame (status, nullable,
  unresolved, rest, field links) and forgets only the member's place binding.
-/

namespace QCore.SubObjectStoreChain

open QCore.TypedFieldAccess (MemberType TagKind)
open QCore.IndirectScalarAccess (Binding Flags resolves)

/-- One step along a sub-object store destination chain. -/
inductive StepKind where
  /-- Embedded `struct` member (`.f` or `.arr[i]`): stays in the same object. -/
  | embeddedStruct
  /-- Pointer-to-`struct` link (`->f`, `.ptr[i]`, `.ptrs[i]->`): dereferences a
      pointer and carries a `W44-INDIRECT-CHAIN-ACCESS` link obligation. -/
  | pointerLink
  deriving DecidableEq, Repr

/-- Syntactic facts of one intermediate step in a scalar store chain. -/
structure IntermediateStep where
  kind : StepKind
  completeStruct : Bool
  nonUnion : Bool
  nonVolatile : Bool
  /-- For a pointer link, whether the flow-level W44 obligation (live, non-null,
      not previously stored NULL, field-link-consistent if tracked) holds. -/
  linkResolves : Bool
  deriving DecidableEq, Repr

/-- Syntactic facts of the final leaf member of a scalar store chain. -/
structure LeafMember where
  completeStruct : Bool
  nonUnion : Bool
  nonVolatile : Bool
  nonAtomic : Bool
  isScalar : Bool
  deriving DecidableEq, Repr

/-- Custody classification of the RHS value stored into the scalar leaf. -/
inductive RhsKind where
  /-- Pure custody-free scalar expression (including compound assignment). -/
  | scalarCustodyFree
  /-- Reads a tracked integer descriptor (`k_open` fd). -/
  | trackedDescriptor
  /-- Carries a tracked pointer / identity-bearing value. -/
  | identityBearing
  /-- Contains an uncontracted call. -/
  | uncontractedCall
  deriving DecidableEq, Repr

/-- A scalar sub-object store through a chain or nested aggregate. -/
structure ChainStore where
  declarationsRead : Bool
  /-- Root base (none for a local record object `s.a.b` or `(&s)->a.b`). -/
  rootBase : Option Nat
  /-- Target member place spelling. -/
  place : Nat
  /-- Total member/subscript selections (bounded by `ChainedAccess.limit = 4`). -/
  selections : Nat
  /-- Intermediate steps before the leaf (empty for single-selection stores). -/
  intermediates : List IntermediateStep
  /-- Final leaf member. -/
  leaf : LeafMember
  /-- RHS value classification. -/
  rhs : RhsKind
  /-- Whether the root base was dereferenced (false for `s.b->f` / `(&s)->b->f`). -/
  dereferencedRoot : Bool
  deriving DecidableEq, Repr

/-- Whether one intermediate step is syntactically valid and its pointer link
obligation (if any) is satisfied. -/
def stepOk (step : IntermediateStep) : Bool :=
  step.completeStruct && step.nonUnion && step.nonVolatile &&
    match step.kind with
    | .embeddedStruct => true
    | .pointerLink => step.linkResolves

/-- Whether every intermediate step in the chain is valid and resolved. -/
def intermediatesOk : List IntermediateStep → Bool
  | [] => true
  | step :: rest => stepOk step && intermediatesOk rest

/-- Whether the chain has at least one dereferenced pointer link. -/
def hasPointerLink : List IntermediateStep → Bool
  | [] => false
  | step :: rest => (step.kind == .pointerLink) || hasPointerLink rest

/-- Whether the final leaf is an admissible non-volatile, non-atomic scalar. -/
def leafOk (leaf : LeafMember) : Bool :=
  leaf.completeStruct && leaf.nonUnion && leaf.nonVolatile && leaf.nonAtomic && leaf.isScalar

/-- Whether the RHS value is custody-free. -/
def rhsOk (rhs : RhsKind) : Bool :=
  rhs == .scalarCustodyFree

/-- Whether the root dereference (if any) resolves in `s`, and a local record
value (`!dereferencedRoot`) does not dereference an unguarded pointer member
(`s.b->f` refuses fail-closed, card RECORD-VALUE-NULL-MEMBER-DEREF). -/
def rootOk (s : IndirectScalarAccess.State) (cs : ChainStore) : Bool :=
  let baseResolves :=
    match cs.rootBase with
    | none => true
    | some b => resolves s b
  let localPointerLinkGuard := cs.dereferencedRoot || !hasPointerLink cs.intermediates
  baseResolves && localPointerLinkGuard

/-- Full admission predicate for a scalar sub-object store chain. -/
def admits (s : IndirectScalarAccess.State) (cs : ChainStore) : Bool :=
  cs.declarationsRead &&
    decide (1 ≤ cs.selections) &&
    decide (cs.selections ≤ ChainedAccess.limit) &&
    rootOk s cs &&
    intermediatesOk cs.intermediates &&
    leafOk cs.leaf &&
    rhsOk cs.rhs

/-- The transfer effect: when admitted, forget only `cs.place` in `s.base` and
preserve all resource statuses, markers, and field links; otherwise refuse. -/
def transfer (s : IndirectChainAccess.State) (cs : ChainStore) :
    Option IndirectChainAccess.State :=
  if admits s.base cs then
    some { s with base := SubObjectStore.forget s.base cs.place }
  else
    none

/-! ## Soundness: frame preservation -/

theorem admitted_store_preserves_resource_frame
    (s s' : IndirectChainAccess.State) (cs : ChainStore)
    (h : transfer s cs = some s') :
    s'.base.status = s.base.status ∧
      s'.base.nullable = s.base.nullable ∧
      s'.base.unresolved = s.base.unresolved ∧
      s'.base.rest = s.base.rest ∧
      s'.fieldLink = s.fieldLink := by
  unfold transfer at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    exact ⟨rfl, rfl, rfl, rfl, rfl⟩
  · cases h

theorem admitted_store_forgets_only_target_place
    (s s' : IndirectChainAccess.State) (cs : ChainStore)
    (h : transfer s cs = some s') :
    s'.base.binding cs.place = none ∧
      ∀ x, x ≠ cs.place → s'.base.binding x = s.base.binding x := by
  unfold transfer at h
  split at h
  · simp only [Option.some.injEq] at h
    subst h
    constructor
    · simp [SubObjectStore.forget]
    · intro x hx
      simp [SubObjectStore.forget, hx]
  · cases h

/-! ## Helper lemmas on intermediate lists -/

theorem intermediatesOk_false_of_bad_step :
    ∀ (steps : List IntermediateStep) (step : IntermediateStep),
      step ∈ steps → stepOk step = false → intermediatesOk steps = false := by
  intro steps
  induction steps with
  | nil => intro step hmem; cases hmem
  | cons hd tl ih =>
    intro step hmem hbad
    cases hmem with
    | head => simp [intermediatesOk, hbad]
    | tail _ htl => simp [intermediatesOk, ih step htl hbad]

theorem hasPointerLink_of_mem :
    ∀ (steps : List IntermediateStep) (step : IntermediateStep),
      step ∈ steps → step.kind = .pointerLink → hasPointerLink steps = true := by
  intro steps
  induction steps with
  | nil => intro step hmem; cases hmem
  | cons hd tl ih =>
    intro step hmem hk
    cases hmem with
    | head => simp [hasPointerLink, hk]
    | tail _ htl => simp [hasPointerLink, ih step htl hk]

/-! ## Fail-closed refusal theorems -/

theorem depth_beyond_limit_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hlong : cs.selections > ChainedAccess.limit) :
    transfer s cs = none := by
  have hle : ¬ cs.selections ≤ ChainedAccess.limit := Nat.not_le.mpr hlong
  simp [transfer, admits, hle]

theorem unresolved_root_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore) (b : Nat)
    (hb : cs.rootBase = some b) (hr : resolves s.base b = false) :
    transfer s cs = none := by
  simp [transfer, admits, rootOk, hb, hr]

theorem unguarded_intermediate_pointer_link_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore) (step : IntermediateStep)
    (hmem : step ∈ cs.intermediates) (hptr : step.kind = .pointerLink)
    (hbad : step.linkResolves = false) :
    transfer s cs = none := by
  have hstep : stepOk step = false := by simp [stepOk, hptr, hbad]
  have hint := intermediatesOk_false_of_bad_step cs.intermediates step hmem hstep
  simp [transfer, admits, hint]

theorem local_record_pointer_link_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore) (step : IntermediateStep)
    (hlocal : cs.dereferencedRoot = false)
    (hmem : step ∈ cs.intermediates) (hptr : step.kind = .pointerLink) :
    transfer s cs = none := by
  have hhas := hasPointerLink_of_mem cs.intermediates step hmem hptr
  simp [transfer, admits, rootOk, hlocal, hhas]

theorem union_intermediate_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore) (step : IntermediateStep)
    (hmem : step ∈ cs.intermediates) (hunion : step.nonUnion = false) :
    transfer s cs = none := by
  have hstep : stepOk step = false := by simp [stepOk, hunion]
  have hint := intermediatesOk_false_of_bad_step cs.intermediates step hmem hstep
  simp [transfer, admits, hint]

theorem volatile_intermediate_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore) (step : IntermediateStep)
    (hmem : step ∈ cs.intermediates) (hvol : step.nonVolatile = false) :
    transfer s cs = none := by
  have hstep : stepOk step = false := by simp [stepOk, hvol]
  have hint := intermediatesOk_false_of_bad_step cs.intermediates step hmem hstep
  simp [transfer, admits, hint]

theorem union_leaf_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hunion : cs.leaf.nonUnion = false) :
    transfer s cs = none := by
  simp [transfer, admits, leafOk, hunion]

theorem volatile_leaf_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hvol : cs.leaf.nonVolatile = false) :
    transfer s cs = none := by
  simp [transfer, admits, leafOk, hvol]

theorem atomic_leaf_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hatom : cs.leaf.nonAtomic = false) :
    transfer s cs = none := by
  simp [transfer, admits, leafOk, hatom]

theorem non_scalar_leaf_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hns : cs.leaf.isScalar = false) :
    transfer s cs = none := by
  simp [transfer, admits, leafOk, hns]

theorem tracked_descriptor_rhs_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hrhs : cs.rhs = .trackedDescriptor) :
    transfer s cs = none := by
  simp [transfer, admits, rhsOk, hrhs]

theorem identity_bearing_rhs_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hrhs : cs.rhs = .identityBearing) :
    transfer s cs = none := by
  simp [transfer, admits, rhsOk, hrhs]

theorem uncontracted_call_rhs_refuses
    (s : IndirectChainAccess.State) (cs : ChainStore)
    (hrhs : cs.rhs = .uncontractedCall) :
    transfer s cs = none := by
  simp [transfer, admits, rhsOk, hrhs]

/-! ## Non-vacuity witnesses -/

def sampleState : IndirectChainAccess.State :=
  { base := SubObjectStore.owner
    fieldLink := fun _ _ => none }

def goodLeaf : LeafMember :=
  ⟨true, true, true, true, true⟩

/-- Witness 1: `rk->rk_conf.log_level = level` (nested aggregate through live formal root). -/
def nestedAggregateStore : ChainStore :=
  { declarationsRead := true
    rootBase := some 3
    place := 31
    selections := 2
    intermediates := [⟨.embeddedStruct, true, true, true, true⟩]
    leaf := goodLeaf
    rhs := .scalarCustodyFree
    dereferencedRoot := true }

/-- Witness 2: `a->b.c->f = v` (mixed nested aggregate + verified pointer link). -/
def mixedChainStore : ChainStore :=
  { declarationsRead := true
    rootBase := some 3
    place := 32
    selections := 3
    intermediates :=
      [ ⟨.embeddedStruct, true, true, true, true⟩
      , ⟨.pointerLink, true, true, true, true⟩ ]
    leaf := goodLeaf
    rhs := .scalarCustodyFree
    dereferencedRoot := true }

/-- Witness 3: `a->b->f = v` with an unguarded/NULL intermediate link refuses. -/
def unguardedLinkStore : ChainStore :=
  { declarationsRead := true
    rootBase := some 3
    place := 33
    selections := 2
    intermediates := [⟨.pointerLink, true, true, true, false⟩]
    leaf := goodLeaf
    rhs := .scalarCustodyFree
    dereferencedRoot := true }

theorem witness_nested_aggregate_admitted :
    ∃ s', transfer sampleState nestedAggregateStore = some s' := ⟨_, rfl⟩

theorem witness_mixed_chain_admitted :
    ∃ s', transfer sampleState mixedChainStore = some s' := ⟨_, rfl⟩

theorem witness_unguarded_link_refused :
    transfer sampleState unguardedLinkStore = none := rfl

end QCore.SubObjectStoreChain

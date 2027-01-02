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

import QCore.IndexTraversal
import QCore.ConditionCallDesugar

/-!
# Condition writes in index and pointer traversal (card W43-INDEX-TRAVERSAL-CONDITION-WRITE)

Abstract soundness and fail-closed decision model for narrow, sequenced scalar
and pointer-step writes inside call-free controlling expressions (`while (n--)`,
`while (--n > 0)`, `while (*p++)`, `if ((c = *p) == ':')`) implemented by
`index_traversal::condition_write_tokens` and
`Parser::condition_write_leaf` in `crates/qcore-c-gateway`.

* **Admission boundary.** Only call-free, brace-free, sequenced scalar steps,
  postfix scalar-pointer dereference steps (`*p++`, `*p--`), and local scalar
  assignments (`(c = *p) == ':'`) with typed scalar targets and typed scalar
  reads are admitted. Calls, braces, unsequenced accesses, untyped/non-scalar
  roots, descriptors, protected/fixed formals, and non-local assignment
  destinations stay strictly refused fail-closed.
* **Dereference-before-step ordering.** A pointer-dereference step emits the
  typed read obligation (`IndirectScalarAccess`) *before* `PointerStep`, so a
  dereference of a released pointer is diagnosed before any step and never
  erased.
* **Tracked/owned sole-identity step refusal.** Stepping in place the sole live
  identity of a tracked allocation in a condition refuses (`UnknownAlias`),
  matching `QCore.IndexTraversal`.
* **Short-circuit composition.** Composing with
  `QCore.ConditionCallDesugar.the_desugaring_is_c_evaluation`, a condition
  write on the right of `&&` executes if and only if the left operand holds,
  and its effects apply to both exit edges of its leaf.

## What this is not

A model of the admission and sequencing rules, as the gateway's other Lean
modules are. Faithful C token/type extraction and the Rust–Lean correspondence
are review premises (trust boundary 28). No bounds claim is made.
-/

namespace QCore.IndexTraversalConditionWrite

open QCore.IndexTraversal
open QCore.ConditionCallDesugar

/-! ## Admission predicate -/

inductive WriteKind where
  | scalarStep
  | pointerDerefStep
  | localScalarAssign
  | other
  deriving DecidableEq, Repr

structure LeafInput where
  hasCall : Bool
  hasBraces : Bool
  unsequenced : Bool
  kind : WriteKind
  targetTyped : Bool
  targetAllowed : Bool
  readTyped : Bool
  deriving DecidableEq, Repr

/-- Exact admission predicate mirroring `condition_write_tokens` +
    `Parser::condition_write_leaf`. -/
def admitConditionWrite (x : LeafInput) : Bool :=
  !x.hasCall &&
  !x.hasBraces &&
  !x.unsequenced &&
  x.kind != .other &&
  x.targetTyped &&
  x.targetAllowed &&
  x.readTyped

theorem call_in_condition_refuses (x : LeafInput) (h : x.hasCall = true) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem braces_in_condition_refuses (x : LeafInput) (h : x.hasBraces = true) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem unsequenced_write_refuses (x : LeafInput) (h : x.unsequenced = true) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem other_kind_refuses (x : LeafInput) (h : x.kind = .other) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem untyped_target_refuses (x : LeafInput) (h : x.targetTyped = false) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem disallowed_target_refuses (x : LeafInput) (h : x.targetAllowed = false) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

theorem untyped_read_refuses (x : LeafInput) (h : x.readTyped = false) :
    admitConditionWrite x = false := by
  simp [admitConditionWrite, h]

/-- Pointer-step target eligibility for a condition write: locals are
    permitted; formals require `QCore.IndexTraversal.formalStepEligible`
    (scalar pointer, not fixed, read-only). -/
def pointerTargetAllowed (isFormal isDescriptor scalarPtr fixed readOnly : Bool) : Bool :=
  !isDescriptor && (!isFormal || formalStepEligible scalarPtr fixed readOnly)

/-- Local scalar assignment target eligibility: must be a declared local
    scalar (never a formal, never a descriptor). -/
def localScalarAssignTargetAllowed (isFormal isDescriptor : Bool) : Bool :=
  !isFormal && !isDescriptor

theorem descriptor_pointer_step_refuses (isFormal scalarPtr fixed readOnly : Bool) :
    pointerTargetAllowed isFormal true scalarPtr fixed readOnly = false := by
  simp [pointerTargetAllowed]

theorem fixed_formal_pointer_step_refuses (scalarPtr readOnly : Bool) :
    pointerTargetAllowed true false scalarPtr true readOnly = false := by
  simp [pointerTargetAllowed, formalStepEligible]

theorem formal_local_scalar_assign_refuses (isDescriptor : Bool) :
    localScalarAssignTargetAllowed true isDescriptor = false := by
  simp [localScalarAssignTargetAllowed]

theorem descriptor_local_scalar_assign_refuses (isFormal : Bool) :
    localScalarAssignTargetAllowed isFormal true = false := by
  simp [localScalarAssignTargetAllowed]

/-! ## Lowered instruction sequence and dereference-before-step ordering -/

inductive CondEvent where
  | derefRead
  | pointerStep (forward : Bool)
  | forgetScalar
  deriving DecidableEq, Repr

/-- Lowered event sequence before the neutral branch node for each admitted
    write kind. -/
def lowerSequence (kind : WriteKind) (hasRead : Bool) (forward : Bool) : List CondEvent :=
  let readPrefix := if hasRead then [CondEvent.derefRead] else []
  match kind with
  | .scalarStep => readPrefix ++ [CondEvent.forgetScalar]
  | .pointerDerefStep => [CondEvent.derefRead, CondEvent.pointerStep forward]
  | .localScalarAssign => readPrefix ++ [CondEvent.forgetScalar]
  | .other => []

/-- For `*p++` / `*p--`, the dereference read obligation strictly precedes the
    pointer step. -/
theorem deref_obligation_precedes_pointer_step (hasRead forward : Bool) :
    lowerSequence .pointerDerefStep hasRead forward =
      [CondEvent.derefRead, CondEvent.pointerStep forward] := rfl

/-- For `(c = *p) == ':'`, the typed read precedes forgetting `c`. -/
theorem local_scalar_assign_reads_before_forgetting (forward : Bool) :
    lowerSequence .localScalarAssign true forward =
      [CondEvent.derefRead, CondEvent.forgetScalar] := rfl

/-! ## Flow soundness: released deref and tracked sole-identity step -/

inductive PtrStatus where
  | unbound
  | liveSoleIdentity
  | liveAliased
  | released
  deriving DecidableEq, Repr

inductive Diag where
  | useAfterRelease
  | unknownAlias
  deriving DecidableEq, Repr

structure FlowState where
  ptr : PtrStatus
  derivation : Derivation
  scalarFactKnown : Bool
  deriving DecidableEq, Repr

def evalEvent : CondEvent → FlowState → FlowState × List Diag
  | .derefRead, st =>
      match st.ptr with
      | .released => (st, [Diag.useAfterRelease])
      | _ => (st, [])
  | .pointerStep forward, st =>
      match st.ptr with
      | .unbound => (st, [])
      | .released => (st, [Diag.unknownAlias])
      | .liveSoleIdentity =>
          let next := { st with derivation := step st.derivation forward }
          if st.derivation == .identity then (next, [Diag.unknownAlias]) else (next, [])
      | .liveAliased =>
          ({ st with derivation := step st.derivation forward }, [])
  | .forgetScalar, st =>
      ({ st with scalarFactKnown := false }, [])

def evalTrace : List CondEvent → FlowState → FlowState × List Diag
  | [], st => (st, [])
  | e :: rest, st =>
      let first := evalEvent e st
      let later := evalTrace rest first.1
      (later.1, first.2 ++ later.2)

/-- Stepping an unbound/untracked pointer in `while (*p++)` keeps it unbound
    and produces no diagnostic. -/
theorem unbound_pointer_deref_step_is_clean (forward : Bool) (st : FlowState)
    (h : st.ptr = .unbound) :
    (evalTrace (lowerSequence .pointerDerefStep true forward) st).2 = [] ∧
      (evalTrace (lowerSequence .pointerDerefStep true forward) st).1.ptr = .unbound := by
  simp [lowerSequence, evalTrace, evalEvent, h]

/-- Dereferencing a released pointer in `while (*p++)` always records
    `useAfterRelease` (never erased by the following step). -/
theorem released_pointer_deref_is_diagnosed (forward : Bool) (st : FlowState)
    (h : st.ptr = .released) :
    Diag.useAfterRelease ∈
      (evalTrace (lowerSequence .pointerDerefStep true forward) st).2 := by
  simp [lowerSequence, evalTrace, evalEvent, h]

/-- Stepping the sole live identity of a tracked/owned allocation in
    `while (*p++)` always refuses with `unknownAlias`. -/
theorem tracked_sole_identity_step_refuses (forward : Bool) (st : FlowState)
    (hp : st.ptr = .liveSoleIdentity) (hd : st.derivation = .identity) :
    Diag.unknownAlias ∈
      (evalTrace (lowerSequence .pointerDerefStep true forward) st).2 := by
  simp [lowerSequence, evalTrace, evalEvent, hp, hd]

/-- A local scalar assignment `(c = *p) == ':'` over a released pointer
    diagnoses `useAfterRelease` and clears `c`'s scalar fact without altering
    pointer status. -/
theorem local_scalar_assign_released_deref_diagnosed (forward : Bool) (st : FlowState)
    (h : st.ptr = .released) :
    Diag.useAfterRelease ∈
        (evalTrace (lowerSequence .localScalarAssign true forward) st).2 ∧
      (evalTrace (lowerSequence .localScalarAssign true forward) st).1.scalarFactKnown = false ∧
      (evalTrace (lowerSequence .localScalarAssign true forward) st).1.ptr = .released := by
  simp [lowerSequence, evalTrace, evalEvent, h]

/-- A scalar step `while (n--)` clears `n`'s scalar fact and preserves pointer
    status and derivation with no diagnostic. -/
theorem scalar_step_preserves_pointer_custody (forward : Bool) (st : FlowState) :
    (evalTrace (lowerSequence .scalarStep false forward) st).1 =
        { st with scalarFactKnown := false } ∧
      (evalTrace (lowerSequence .scalarStep false forward) st).2 = [] := by
  simp [lowerSequence, evalTrace, evalEvent]

/-! ## Short-circuit composition with `ConditionCallDesugar` -/

/-- A condition write leaf placed inside a compound Boolean expression (`&&`,
    `||`, `?:`) evaluates in exact C short-circuit order. -/
theorem desugared_condition_preserves_short_circuit_writes
    (v : Nat → Bool) (a b : Cond CondEvent) :
    (run v (desugar (.and a b))).1 =
      (eval v a).1 ++ (if (eval v a).2 then (eval v b).1 else []) := by
  rw [the_desugaring_is_c_evaluation]
  exact and_evaluates_its_right_operand_only_when_the_left_holds v a b

/-! ## Decision vectors -/

def admissionVectors : List (LeafInput × Bool) :=
  [ ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .scalarStep, targetTyped := true, targetAllowed := true, readTyped := true }, true),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .pointerDerefStep, targetTyped := true, targetAllowed := true, readTyped := true }, true),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .localScalarAssign, targetTyped := true, targetAllowed := true, readTyped := true }, true),
    ({ hasCall := true, hasBraces := false, unsequenced := false,
       kind := .pointerDerefStep, targetTyped := true, targetAllowed := true, readTyped := true }, false),
    ({ hasCall := false, hasBraces := true, unsequenced := false,
       kind := .scalarStep, targetTyped := true, targetAllowed := true, readTyped := true }, false),
    ({ hasCall := false, hasBraces := false, unsequenced := true,
       kind := .pointerDerefStep, targetTyped := true, targetAllowed := true, readTyped := true }, false),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .pointerDerefStep, targetTyped := false, targetAllowed := true, readTyped := true }, false),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .pointerDerefStep, targetTyped := true, targetAllowed := false, readTyped := true }, false),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .localScalarAssign, targetTyped := true, targetAllowed := true, readTyped := false }, false),
    ({ hasCall := false, hasBraces := false, unsequenced := false,
       kind := .other, targetTyped := true, targetAllowed := true, readTyped := true }, false) ]

theorem admission_vectors_hold :
    admissionVectors.all (fun (x, expected) => admitConditionWrite x == expected) = true := by
  decide

end QCore.IndexTraversalConditionWrite

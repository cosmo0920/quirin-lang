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
# Field-Invariance Across Calls (Card S3, Rule 11rb)

Formalizes the Rule 11rb field-invariance unblocking rule
(`resource_field_unchanged(p, field)` / `FieldInvarianceAcrossCall`) for
preserving observed struct field guards (such as `ctx->storage_rejected_limit`,
`ins->flags`, `task->aggregate_keys`, `task->window.type`) across intervening
statements and function calls.

Matching `crates/qcore-contract/src/field_invariance.rs` (`FieldPathRelation`,
`BaseAliasStatus`, `CalleeContractStatus`, `InterveningStep`,
`InvarianceDecision`, `Verdict`, `decide_step`, `compose_decision`,
`decide_sequence`, `decision_verdict`); the decision vectors Rust reads are
single-source in `crates/qcore-c-gateway/tests/vectors/field_invariance.vectors.json`,
generated as `QCore.Vectors.FieldInvarianceAcrossCallVectors`.

## Fail-closed semantics

* **Preserved (`InvarianceDecision.preserve`, `Verdict.safe`):**
  - Pure local operations (`pureOp`) and writes to a provably disjoint base
    (`disjointBaseWrite`).
  - Direct field writes on the guarded base to a distinct, non-overlapping
    struct sibling field (`directFieldWrite .disjointSibling`).
  - Calls to a contracted callee whose arguments and reachable globals are
    provably disjoint from the guarded base (`call .disjoint (.fieldUnchanged _)`
    or `call .disjoint .contractedNoFieldClause`).
  - Calls passing the guarded base as an argument when the callee declares
    `resource_field_unchanged(p, field)` covering the guarded path exactly or
    via a strict ancestor prefix (`call .passedAsArg (.fieldUnchanged .exact)` or
    `call .passedAsArg (.fieldUnchanged .strictPrefix)`).
* **Invalidated (`InvarianceDecision.invalidate`, `Verdict.unknown`):**
  - Any unknown or uncontracted callee (`call _ .uncontracted`), regardless of
    base aliasing.
  - Any call with possible aliasing to the guarded base (`call .possibleAlias _`),
    regardless of callee contract clauses.
  - Any call taking the guarded base without a covering
    `resource_field_unchanged` clause (`contractedNoFieldClause`, or a clause on
    a strict descendant, union-aliased field, or disjoint sibling).
  - Any direct write to the guarded field, a strict prefix, a strict descendant,
    or a union-aliased field.
  - Any reassignment of the guarded base pointer (`baseReassign`).
  - Sequence composition is fail-closed and monotone: if any step invalidates,
    the whole sequence invalidates, and adding an unproved call never promotes
    `invalidate` to `preserve`.
-/

namespace QCore.FieldInvarianceAcrossCall

/-- Structural overlap relation between an accessed or contracted field path
and the guarded field path. -/
inductive FieldPathRelation where
  /-- Exact same field path (e.g., `a.b` vs `a.b`). -/
  | exact
  /-- Accessed/contracted path is a strict prefix of the guarded path
      (e.g., `a` vs `a.b`). -/
  | strictPrefix
  /-- Accessed/contracted path is a strict descendant of the guarded path
      (e.g., `a.b.x` vs `a.b`). -/
  | strictDescendant
  /-- Paths share storage via a C `union` member. -/
  | unionAliased
  /-- Distinct non-overlapping struct sibling fields (e.g., `a.c` vs `a.b`). -/
  | disjointSibling
  deriving DecidableEq, Repr

/-- Aliasing relationship between a call's arguments/reachable globals and the
guarded base pointer. -/
inductive BaseAliasStatus where
  /-- Call arguments and reachable globals are provably disjoint from the guarded base. -/
  | disjoint
  /-- Guarded base is passed directly as a parameter to the callee. -/
  | passedAsArg
  /-- Aliasing between the guarded base and a call argument or global cannot be ruled out. -/
  | possibleAlias
  deriving DecidableEq, Repr

/-- Contract status of a callee with respect to the guarded field. -/
inductive CalleeContractStatus where
  /-- Callee has a contract declaring `resource_field_unchanged(p, field)` with
      the given path relation to the guarded field. -/
  | fieldUnchanged (rel : FieldPathRelation)
  /-- Callee has a contract bounding its frame effects, but no
      `resource_field_unchanged` clause for the guarded base. -/
  | contractedNoFieldClause
  /-- Callee is unknown, indirect, or uncontracted (fail-closed). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- A single intervening statement between the guard read and the guarded use. -/
inductive InterveningStep where
  /-- Function call with base-aliasing status and callee contract status. -/
  | call (aliasStatus : BaseAliasStatus) (contractStatus : CalleeContractStatus)
  /-- Direct field write on the guarded base with the given path relation. -/
  | directFieldWrite (rel : FieldPathRelation)
  /-- Direct field write on a provably disjoint base. -/
  | disjointBaseWrite
  /-- Reassignment of the guarded base pointer itself. -/
  | baseReassign
  /-- Pure local read or side-effect-free computation. -/
  | pureOp
  deriving DecidableEq, Repr

/-- Decision for an intervening step or sequence with respect to a guarded field. -/
inductive InvarianceDecision where
  /-- Guarded field value is provably preserved. -/
  | preserve
  /-- Guarded field invariance cannot be proved; fail-closed invalidation. -/
  | invalidate
  deriving DecidableEq, Repr

/-- Fail-closed verdict mapping (`preserve -> safe`, `invalidate -> unknown`). -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Whether a direct field write with path relation `rel` may clobber the
guarded field. -/
def writeClobbersField : FieldPathRelation → Bool
  | .exact => true
  | .strictPrefix => true
  | .strictDescendant => true
  | .unionAliased => true
  | .disjointSibling => false

/-- Whether a `resource_field_unchanged(p, field)` contract clause with path
relation `rel` covers the guarded field. -/
def contractCoversField : FieldPathRelation → Bool
  | .exact => true
  | .strictPrefix => true
  | .strictDescendant => false
  | .unionAliased => false
  | .disjointSibling => false

/-- Fail-closed single-step decision function matching
`field_invariance::decide_step`. -/
def decideStep : InterveningStep → InvarianceDecision
  | .pureOp => .preserve
  | .disjointBaseWrite => .preserve
  | .baseReassign => .invalidate
  | .directFieldWrite rel =>
      if writeClobbersField rel then .invalidate else .preserve
  | .call aliasStatus contractStatus =>
      match aliasStatus, contractStatus with
      | .disjoint, .fieldUnchanged _ => .preserve
      | .disjoint, .contractedNoFieldClause => .preserve
      | .disjoint, .uncontracted => .invalidate
      | .passedAsArg, .fieldUnchanged rel =>
          if contractCoversField rel then .preserve else .invalidate
      | .passedAsArg, .contractedNoFieldClause => .invalidate
      | .passedAsArg, .uncontracted => .invalidate
      | .possibleAlias, _ => .invalidate

/-- Sequential composition of two invariance decisions (conjunction on
`preserve`, absorbing on `invalidate`). -/
def composeDecision : InvarianceDecision → InvarianceDecision → InvarianceDecision
  | .preserve, .preserve => .preserve
  | _, _ => .invalidate

/-- Multi-step invariance decision over a finite sequence of intervening steps. -/
def decideSequence (steps : List InterveningStep) : InvarianceDecision :=
  steps.foldl (fun acc step => composeDecision acc (decideStep step)) .preserve

/-- Verdict corresponding to an `InvarianceDecision`. -/
def decisionVerdict : InvarianceDecision → Verdict
  | .preserve => .safe
  | .invalidate => .unknown

/-! ## Concrete dotted field-path classification -/

/-- Decidable strict prefix check on dotted field paths (represented as segment lists). -/
def isStrictPrefix : List String → List String → Bool
  | [], _ :: _ => true
  | x :: xs, y :: ys => x == y && isStrictPrefix xs ys
  | _, _ => false

/-- Classify the structural relation between an accessed/contracted field path
and a guarded field path, failing closed to `unionAliased` whenever union
storage overlap is possible. -/
def classifyPathRelation (accessed guarded : List String) (unionAliased : Bool) :
    FieldPathRelation :=
  if unionAliased then
    .unionAliased
  else if accessed == guarded then
    .exact
  else if isStrictPrefix accessed guarded then
    .strictPrefix
  else if isStrictPrefix guarded accessed then
    .strictDescendant
  else
    .disjointSibling

/-! ## Concrete semantic state and soundness model -/

/-- Abstract concrete state holding the current value of the guarded field. -/
structure ConcreteState where
  fieldValue : Nat
  deriving DecidableEq, Repr

/-- Soundness semantics of an intervening step under its alias and contract
assumptions: steps whose assumptions exclude writes to the guarded field
preserve `fieldValue`; all other steps may produce an arbitrary new value. -/
def SoundStep (step : InterveningStep) (s s' : ConcreteState) : Prop :=
  match step with
  | .pureOp => s'.fieldValue = s.fieldValue
  | .disjointBaseWrite => s'.fieldValue = s.fieldValue
  | .baseReassign => True
  | .directFieldWrite rel =>
      if writeClobbersField rel then True else s'.fieldValue = s.fieldValue
  | .call aliasStatus contractStatus =>
      match aliasStatus, contractStatus with
      | .disjoint, .fieldUnchanged _ => s'.fieldValue = s.fieldValue
      | .disjoint, .contractedNoFieldClause => s'.fieldValue = s.fieldValue
      | .passedAsArg, .fieldUnchanged rel =>
          if contractCoversField rel then s'.fieldValue = s.fieldValue else True
      | _, _ => True

/-- Multi-step concrete execution relation along a sequence of intervening steps. -/
inductive SoundRun : List InterveningStep → ConcreteState → ConcreteState → Prop where
  | nil (s : ConcreteState) : SoundRun [] s s
  | cons {step : InterveningStep} {rest : List InterveningStep} {s s₁ s₂ : ConcreteState} :
      SoundStep step s s₁ → SoundRun rest s₁ s₂ → SoundRun (step :: rest) s s₂

/-! ## Single-step decision theorems -/

/-- Disjoint-base call to a contracted callee with no alias to the guarded base
preserves field invariance. -/
theorem disjoint_contracted_call_preserves :
    decideStep (.call .disjoint .contractedNoFieldClause) = .preserve ∧
      decisionVerdict (decideStep (.call .disjoint .contractedNoFieldClause)) = .safe :=
  ⟨rfl, rfl⟩

/-- Disjoint-base call to a contracted callee carrying any `resource_field_unchanged`
clause preserves field invariance. -/
theorem disjoint_field_unchanged_call_preserves (rel : FieldPathRelation) :
    decideStep (.call .disjoint (.fieldUnchanged rel)) = .preserve := by
  cases rel <;> rfl

/-- Call passing the guarded base with an exact `resource_field_unchanged(p, field)`
contract preserves field invariance. -/
theorem passed_exact_contract_preserves :
    decideStep (.call .passedAsArg (.fieldUnchanged .exact)) = .preserve ∧
      decisionVerdict (decideStep (.call .passedAsArg (.fieldUnchanged .exact))) = .safe :=
  ⟨rfl, rfl⟩

/-- Call passing the guarded base with a strict-prefix `resource_field_unchanged(p, a)`
contract preserves a nested guarded field `a.b`. -/
theorem passed_prefix_contract_preserves :
    decideStep (.call .passedAsArg (.fieldUnchanged .strictPrefix)) = .preserve :=
  rfl

/-- Call passing the guarded base without `resource_field_unchanged` invalidates
fail-closed (`Unknown`). -/
theorem passed_without_contract_invalidates :
    decideStep (.call .passedAsArg .contractedNoFieldClause) = .invalidate ∧
      decisionVerdict (decideStep (.call .passedAsArg .contractedNoFieldClause)) = .unknown :=
  ⟨rfl, rfl⟩

/-- Call passing the guarded base with a contract covering only a strict descendant
does not prove invariance of the parent field (fail-closed `invalidate`). -/
theorem passed_descendant_contract_invalidates :
    decideStep (.call .passedAsArg (.fieldUnchanged .strictDescendant)) = .invalidate :=
  rfl

/-- Call passing the guarded base with a contract on a disjoint sibling field
invalidates fail-closed. -/
theorem passed_disjoint_sibling_contract_invalidates :
    decideStep (.call .passedAsArg (.fieldUnchanged .disjointSibling)) = .invalidate :=
  rfl

/-- Any unknown or uncontracted callee invalidates fail-closed regardless of
base-aliasing status. -/
theorem uncontracted_call_always_invalidates (aliasStatus : BaseAliasStatus) :
    decideStep (.call aliasStatus .uncontracted) = .invalidate ∧
      decisionVerdict (decideStep (.call aliasStatus .uncontracted)) = .unknown := by
  cases aliasStatus <;> exact ⟨rfl, rfl⟩

/-- Any call with possible aliasing to the guarded base invalidates fail-closed
regardless of callee contract status. -/
theorem possible_alias_call_always_invalidates (contractStatus : CalleeContractStatus) :
    decideStep (.call .possibleAlias contractStatus) = .invalidate ∧
      decisionVerdict (decideStep (.call .possibleAlias contractStatus)) = .unknown := by
  cases contractStatus <;> exact ⟨rfl, rfl⟩

/-- Direct write to a distinct non-overlapping sibling field preserves the
guarded field. -/
theorem direct_write_disjoint_sibling_preserves :
    decideStep (.directFieldWrite .disjointSibling) = .preserve :=
  rfl

/-- Direct write to the exact field, a strict prefix, a strict descendant, or a
union-aliased field invalidates the guarded field. -/
theorem direct_write_overlapping_invalidates (rel : FieldPathRelation)
    (h : rel ≠ .disjointSibling) :
    decideStep (.directFieldWrite rel) = .invalidate := by
  cases rel with
  | exact => rfl
  | strictPrefix => rfl
  | strictDescendant => rfl
  | unionAliased => rfl
  | disjointSibling => exact absurd rfl h

/-- Union-aliased fields invalidate under both direct writes and
`resource_field_unchanged` contracts on the guarded base. -/
theorem union_aliased_always_invalidates :
    decideStep (.directFieldWrite .unionAliased) = .invalidate ∧
      decideStep (.call .passedAsArg (.fieldUnchanged .unionAliased)) = .invalidate :=
  ⟨rfl, rfl⟩

/-- Reassigning the guarded base pointer always invalidates the guard. -/
theorem base_reassign_invalidates :
    decideStep .baseReassign = .invalidate ∧
      decisionVerdict (decideStep .baseReassign) = .unknown :=
  ⟨rfl, rfl⟩

/-- Invalidated decisions never produce `Verdict.safe`. -/
theorem invalidate_never_safe (step : InterveningStep)
    (h : decideStep step = .invalidate) :
    decisionVerdict (decideStep step) = .unknown ∧
      decisionVerdict (decideStep step) ≠ .safe := by
  simp [h, decisionVerdict]

/-! ## Concrete path-classification theorems -/

/-- Identical field paths without union overlap classify as `exact`. -/
theorem classify_same_path_exact (p : List String) :
    classifyPathRelation p p false = .exact := by
  simp [classifyPathRelation]

/-- Any path pair with `unionAliased = true` classifies as `unionAliased`. -/
theorem classify_union_flag_wins (accessed guarded : List String) :
    classifyPathRelation accessed guarded true = .unionAliased := by
  simp [classifyPathRelation]

/-- Concrete nested field path examples: `a.b` vs `a.c` is `disjointSibling`
(preserving writes), while `a` vs `a.b` is `strictPrefix` (clobbering writes,
covering contracts) and `a.b.x` vs `a.b` is `strictDescendant`. -/
theorem nested_field_path_examples :
    classifyPathRelation ["a", "c"] ["a", "b"] false = .disjointSibling ∧
      classifyPathRelation ["a"] ["a", "b"] false = .strictPrefix ∧
      classifyPathRelation ["a", "b", "x"] ["a", "b"] false = .strictDescendant ∧
      classifyPathRelation ["window", "type"] ["window", "type"] false = .exact := by
  decide

/-! ## Sequence composition and monotonicity theorems -/

private theorem foldl_compose_invalidate (steps : List InterveningStep) :
    steps.foldl (fun acc step => composeDecision acc (decideStep step)) .invalidate =
      .invalidate := by
  induction steps with
  | nil => rfl
  | cons _ rest ih => exact ih

private theorem foldl_compose_shift (acc : InvarianceDecision) (steps : List InterveningStep) :
    steps.foldl (fun a step => composeDecision a (decideStep step)) acc =
      composeDecision acc (decideSequence steps) := by
  cases acc with
  | preserve =>
      simp [decideSequence]
      cases h : steps.foldl (fun a step => composeDecision a (decideStep step)) .preserve <;>
        rfl
  | invalidate =>
      rw [foldl_compose_invalidate]
      rfl

/-- Empty sequence preserves field invariance. -/
theorem decide_sequence_nil :
    decideSequence [] = .preserve :=
  rfl

/-- Cons decomposition of `decideSequence`. -/
theorem decide_sequence_cons (step : InterveningStep) (rest : List InterveningStep) :
    decideSequence (step :: rest) = composeDecision (decideStep step) (decideSequence rest) := by
  unfold decideSequence
  simp only [List.foldl_cons]
  have h1 : composeDecision .preserve (decideStep step) = decideStep step := by
    cases decideStep step <;> rfl
  rw [h1]
  exact foldl_compose_shift (decideStep step) rest

/-- Append homomorphism: a concatenated sequence preserves iff both halves preserve. -/
theorem decide_sequence_append (xs ys : List InterveningStep) :
    decideSequence (xs ++ ys) = composeDecision (decideSequence xs) (decideSequence ys) := by
  unfold decideSequence
  rw [List.foldl_append]
  exact foldl_compose_shift _ ys

/-- Exact characterization: a sequence preserves iff every step in it preserves. -/
theorem decide_sequence_preserve_iff (steps : List InterveningStep) :
    decideSequence steps = .preserve ↔ ∀ s ∈ steps, decideStep s = .preserve := by
  induction steps with
  | nil => simp [decide_sequence_nil]
  | cons step rest ih =>
      rw [decide_sequence_cons]
      constructor
      · intro h s hs
        cases hd : decideStep step <;> cases hr : decideSequence rest <;>
          simp [hd, hr, composeDecision] at h
        rcases List.mem_cons.mp hs with rfl | hmem
        · exact hd
        · exact ih.mp hr s hmem
      · intro hall
        have hstep : decideStep step = .preserve := hall step (List.mem_cons_self ..)
        have hrest : decideSequence rest = .preserve :=
          ih.mpr (fun s hs => hall s (List.mem_cons_of_mem step hs))
        simp [hstep, hrest, composeDecision]

/-- If any step in a sequence invalidates, the entire sequence invalidates. -/
theorem decide_sequence_invalidate_of_mem (steps : List InterveningStep) (s : InterveningStep)
    (hmem : s ∈ steps) (hinv : decideStep s = .invalidate) :
    decideSequence steps = .invalidate := by
  cases h : decideSequence steps with
  | invalidate => rfl
  | preserve =>
      have hp := (decide_sequence_preserve_iff steps).mp h s hmem
      rw [hinv] at hp
      cases hp

/-- Monotonicity (suffix): appending steps to an already-invalidated sequence
never promotes `invalidate` to `preserve`. -/
theorem monotonicity_append_preserves_invalidate (xs ys : List InterveningStep)
    (h : decideSequence xs = .invalidate) :
    decideSequence (xs ++ ys) = .invalidate := by
  rw [decide_sequence_append, h]
  rfl

/-- Monotonicity (prefix): prepending steps to an invalidated sequence never
promotes `invalidate` to `preserve`. -/
theorem monotonicity_prepend_preserves_invalidate (xs ys : List InterveningStep)
    (h : decideSequence ys = .invalidate) :
    decideSequence (xs ++ ys) = .invalidate := by
  rw [decide_sequence_append, h]
  cases decideSequence xs <;> rfl

/-- Monotonicity (insertion of uncontracted call): inserting an uncontracted call
anywhere in a sequence forces the entire sequence to `invalidate`. -/
theorem monotonicity_insert_uncontracted_call (xs ys : List InterveningStep)
    (aliasStatus : BaseAliasStatus) :
    decideSequence (xs ++ .call aliasStatus .uncontracted :: ys) = .invalidate := by
  apply decide_sequence_invalidate_of_mem _ (.call aliasStatus .uncontracted)
  · simp
  · exact (uncontracted_call_always_invalidates aliasStatus).1

/-! ## Semantic soundness theorems -/

/-- Single-step soundness: whenever `decideStep step = .preserve`, any concrete
transition obeying `SoundStep step` leaves the guarded field value unchanged. -/
theorem decide_step_sound (step : InterveningStep) (s s' : ConcreteState)
    (hdec : decideStep step = .preserve)
    (hstep : SoundStep step s s') :
    s'.fieldValue = s.fieldValue := by
  cases step with
  | pureOp => exact hstep
  | disjointBaseWrite => exact hstep
  | baseReassign => simp [decideStep] at hdec
  | directFieldWrite rel =>
      cases rel <;> simp [decideStep, writeClobbersField, SoundStep] at hdec hstep ⊢
      exact hstep
  | call aliasStatus contractStatus =>
      cases aliasStatus with
      | disjoint =>
          cases contractStatus with
          | fieldUnchanged _ => exact hstep
          | contractedNoFieldClause => exact hstep
          | uncontracted => simp [decideStep] at hdec
      | passedAsArg =>
          cases contractStatus with
          | fieldUnchanged rel =>
              cases rel <;> simp [decideStep, contractCoversField, SoundStep] at hdec hstep ⊢ <;>
                exact hstep
          | contractedNoFieldClause => simp [decideStep] at hdec
          | uncontracted => simp [decideStep] at hdec
      | possibleAlias => simp [decideStep] at hdec

/-- Multi-step soundness: whenever `decideSequence steps = .preserve`, any
concrete execution along `steps` leaves the guarded field value unchanged. -/
theorem decide_sequence_sound (steps : List InterveningStep) (s s' : ConcreteState)
    (hdec : decideSequence steps = .preserve)
    (hrun : SoundRun steps s s') :
    s'.fieldValue = s.fieldValue := by
  induction hrun with
  | nil _ => rfl
  | @cons step rest s₀ s₁ s₂ hstep hrest ih =>
      rw [decide_sequence_cons] at hdec
      cases hd : decideStep step with
      | invalidate =>
          rw [hd] at hdec
          cases hdec
      | preserve =>
          cases hr : decideSequence rest with
          | invalidate =>
              rw [hd, hr] at hdec
              cases hdec
          | preserve =>
              have h1 := decide_step_sound step s₀ s₁ hd hstep
              have h2 := ih hr
              exact h2.trans h1

/-! ## Exhaustive enumeration of `InterveningStep` -/

/-- Complete enumeration of all 29 inhabitants of `InterveningStep`. -/
def allSteps : List InterveningStep :=
  [ .pureOp
  , .disjointBaseWrite
  , .baseReassign
  , .directFieldWrite .exact
  , .directFieldWrite .strictPrefix
  , .directFieldWrite .strictDescendant
  , .directFieldWrite .unionAliased
  , .directFieldWrite .disjointSibling
  , .call .disjoint (.fieldUnchanged .exact)
  , .call .disjoint (.fieldUnchanged .strictPrefix)
  , .call .disjoint (.fieldUnchanged .strictDescendant)
  , .call .disjoint (.fieldUnchanged .unionAliased)
  , .call .disjoint (.fieldUnchanged .disjointSibling)
  , .call .disjoint .contractedNoFieldClause
  , .call .disjoint .uncontracted
  , .call .passedAsArg (.fieldUnchanged .exact)
  , .call .passedAsArg (.fieldUnchanged .strictPrefix)
  , .call .passedAsArg (.fieldUnchanged .strictDescendant)
  , .call .passedAsArg (.fieldUnchanged .unionAliased)
  , .call .passedAsArg (.fieldUnchanged .disjointSibling)
  , .call .passedAsArg .contractedNoFieldClause
  , .call .passedAsArg .uncontracted
  , .call .possibleAlias (.fieldUnchanged .exact)
  , .call .possibleAlias (.fieldUnchanged .strictPrefix)
  , .call .possibleAlias (.fieldUnchanged .strictDescendant)
  , .call .possibleAlias (.fieldUnchanged .unionAliased)
  , .call .possibleAlias (.fieldUnchanged .disjointSibling)
  , .call .possibleAlias .contractedNoFieldClause
  , .call .possibleAlias .uncontracted
  ]

theorem all_steps_complete (step : InterveningStep) : step ∈ allSteps := by
  cases step with
  | pureOp => decide
  | disjointBaseWrite => decide
  | baseReassign => decide
  | directFieldWrite rel => cases rel <;> decide
  | call aliasStatus contractStatus =>
      cases aliasStatus <;> cases contractStatus with
      | fieldUnchanged rel => cases rel <;> decide
      | contractedNoFieldClause => decide
      | uncontracted => decide

/-! ## Which objects a call can reach (rule 11rd, clause 10)

A pointer is the object it designates; `store m p v` writes that object. -/

/-- The memory after a write to the object `p` designates. -/
def store (memory : Nat → Int) (p : Nat) (value : Int) : Nat → Int :=
  fun q => if q = p then value else memory q

/-- A write to an object made after entry keeps every object that stood at
entry, so also the one an unassigned parameter designates. -/
theorem store_to_fresh_keeps_entry_object (stood : Nat → Prop) (memory : Nat → Int)
    (parameter fresh : Nat) (value : Int) (hp : stood parameter) (hf : ¬ stood fresh) :
    store memory fresh value parameter = memory parameter := by
  have h : parameter ≠ fresh := fun e => hf (e ▸ hp)
  simp [store, h]

/-- After `parameter = fresh` the same write changes what it reads. -/
theorem store_to_fresh_reaches_reassigned_parameter :
    ∃ (memory : Nat → Int) (fresh : Nat) (value : Int),
      let parameter := fresh
      store memory fresh value parameter ≠ memory parameter :=
  ⟨fun _ => 0, 1, 1, by decide⟩

/-- A callee's writes to objects of its arguments keep an object that none of
them is. -/
theorem writes_to_arguments_keep_other_object (memory : Nat → Int) (guarded : Nat) :
    ∀ writes : List (Nat × Int), (∀ w ∈ writes, w.1 ≠ guarded) →
      (writes.foldl (fun m w => store m w.1 w.2) memory) guarded = memory guarded := by
  intro writes
  induction writes generalizing memory with
  | nil => intro _; rfl
  | cons w rest ih =>
      intro h
      have hw : guarded ≠ w.1 := fun e => h w (by simp) e.symm
      rw [List.foldl_cons, ih _ (fun v hv => h v (by simp [hv]))]
      simp [store, hw]

/-- A callee that loads a new address into its own parameter writes an object
its caller did not hand it. -/
theorem reassigned_callee_parameter_reaches_other_object :
    ∃ (memory : Nat → Int) (next : Nat → Nat) (argument guarded : Nat) (value : Int),
      argument ≠ guarded ∧ store memory (next argument) value guarded ≠ memory guarded :=
  ⟨fun _ => 0, fun _ => 1, 0, 1, 1, by decide, by decide⟩

end QCore.FieldInvarianceAcrossCall

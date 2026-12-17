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

namespace QCore.ScalarRouteBranchPruning

/-! Card `FQ-77` (`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`): the value route's
`if`-arm pruning is sound under one stated premise.

`refine_pointer_null` (`crates/qcore-c-gateway/src/legacy_transfer.rs`)
answers `PointerRefinement::Infeasible` for a branch edge whose null assumption
contradicts the tested binding, and the custody work list drops that successor.
Card `SCALAR-ROUTE-EXIT-EDGE` stopped this at a loop header's exit edge and kept
it at an `if`. It recorded that the kept pruning rested on two premises and had
no theorem. This module supplies the theorem and states the premise.

* `infeasible_iff`: exactly two arms prune. They are a binding with no target
  (`T *p = NULL;`, `int flag = 0;`) on its non-null edge, and a binding with one
  target that is neither `may_be_null` nor a nullable site on its null edge.
  Every other binding refines or refuses, and never prunes.
* `a_pruned_arm_is_never_taken`: when the binding's must-fact is true of the
  concrete value, the pruned edge is not the one the C takes.
* `concrete_reach_is_analysed`, `no_reachable_diagnostic_is_pruned` and
  `safe_is_sound_under_the_premise`: over a whole CFG, under `AbstractionSound`,
  every concretely reachable node is analysed. So pruning withdraws no
  reachable diagnostic and cannot make a function `Safe` falsely.
* The premise, `AbstractionSound`, says that the settled binding at each branch
  is true of every concrete state that reaches it. Two facts carry it.
  (i) No object the gateway holds a value fact about is modified by means
  outside the program. Rule 11h records this as `AOM-POISON-NO-UB`'s premise
  for non-`volatile` objects. A `volatile` object is never bound
  (`a_volatile_test_prunes_nothing`), which removes the wave-37 witness.
  (ii) Constraint 10a's frame premise: a refused statement whose text has no
  write position for a protected name does not write it.
  `every_write_keeps_the_fact_true` proves that each write class keeps the
  premise. `a_spared_write_that_wrote_breaks_it` shows that (ii) is needed.
* `the_premise_is_needed`: without the premise, a pruned arm can be taken and
  its diagnostic is lost. The theorem is non-vacuous.
-/

/-! ### The decision `refine_pointer_null` makes -/

/-- The binding shapes `refine_pointer_null` distinguishes, in its own order of
precedence: no binding at all (an untracked name, and every `volatile` object
under rule 11h's `settle_volatile`); a `Derived` and a `Mixed` derivation; an
`unknown` or multi-target binding; no target (`T *p = NULL;`, `int flag = 0;`);
one target that is known non-null; one target that may be null. -/
inductive Binding where
  | unbound
  | derived
  | mixed
  | unknownOrMulti
  | emptyTargets
  | knownNonNull
  | nullableSingle
  deriving DecidableEq, Repr

/-- The three answers of `refine_pointer_null`. -/
inductive Refinement where
  | refined
  | infeasible
  | unknown
  deriving DecidableEq, Repr

/-- `refine_pointer_null(state, source, assume_null)`, read off the Rust arm by
arm. -/
def refine : Binding → Bool → Refinement
  | .unbound, _ => .refined
  | .derived, _ => .refined
  | .mixed, _ => .unknown
  | .unknownOrMulti, _ => .unknown
  | .emptyTargets, assumeNull => if assumeNull then .refined else .infeasible
  | .knownNonNull, assumeNull => if assumeNull then .infeasible else .refined
  | .nullableSingle, _ => .refined

/-- Exactly two arms prune: a no-target binding's non-null edge and a known
non-null binding's null edge. -/
theorem infeasible_iff (b : Binding) (assumeNull : Bool) :
    refine b assumeNull = .infeasible ↔
      (b = .emptyTargets ∧ assumeNull = false) ∨
        (b = .knownNonNull ∧ assumeNull = true) := by
  cases b <;> cases assumeNull <;> simp [refine]

/-- A pruning binding carries a must-fact: it is one of the two arms. -/
theorem only_the_two_must_facts_prune (b : Binding) (assumeNull : Bool)
    (h : refine b assumeNull = .infeasible) :
    b = .emptyTargets ∨ b = .knownNonNull := by
  rcases (infeasible_iff b assumeNull).1 h with ⟨hb, _⟩ | ⟨hb, _⟩
  · exact Or.inl hb
  · exact Or.inr hb

/-- An unbound name prunes nothing. Rule 11h's `settle_volatile` leaves every
`volatile` object in this class, so a test of a `volatile` object refines no
edge. -/
theorem a_volatile_test_prunes_nothing (assumeNull : Bool) :
    refine .unbound assumeNull ≠ .infeasible := by
  cases assumeNull <;> simp [refine]

/-- A pruning edge's sibling is never pruned too: a two-way test always keeps
one edge, so an `if` never loses both arms. -/
theorem a_test_keeps_one_edge (b : Binding) :
    refine b true ≠ .infeasible ∨ refine b false ≠ .infeasible := by
  cases b <;> simp [refine]

/-! ### What the binding claims about the concrete value -/

/-- The must-fact a binding states about the tested value's nullness (`true`
for null or zero). A no-target binding says the value is null; a known
non-null one says it is not; every other binding claims nothing. -/
def Sound : Binding → Bool → Prop
  | .emptyTargets, isNull => isNull = true
  | .knownNonNull, isNull => isNull = false
  | _, _ => True

/-- The edge the C takes: the one whose null assumption matches the value. -/
def taken (assumeNull isNull : Bool) : Prop := assumeNull = isNull

/-- The edge-level statement: when the binding's fact is true of the concrete
value, the edge the value route prunes is not the edge the C takes. -/
theorem a_pruned_arm_is_never_taken (b : Binding) (assumeNull isNull : Bool)
    (hs : Sound b isNull) (hp : refine b assumeNull = .infeasible) :
    ¬ taken assumeNull isNull := by
  intro ht
  unfold taken at ht
  subst ht
  rcases (infeasible_iff b assumeNull).1 hp with ⟨hb, ha⟩ | ⟨hb, ha⟩
  · subst hb; subst ha; simp [Sound] at hs
  · subst hb; subst ha; simp [Sound] at hs

/-- An unbound test is sound for every value. -/
theorem an_unbound_test_is_always_sound (isNull : Bool) : Sound .unbound isNull :=
  trivial

/-! ### The premise's two halves: what a write does to the fact -/

/-- How a statement that may write the tested name reaches the abstract state:
a write the gateway models (it sets the binding to what was written), a refused
statement that may write the name (constraint 10a poisons it to `unknown`), a
refused statement whose text has no write position for the name (10a spares
it), and no write at all. -/
inductive Write where
  | modelled (written : Binding)
  | poisoned
  | spared
  | none
  deriving DecidableEq, Repr

/-- The binding after the statement. -/
def afterWrite : Write → Binding → Binding
  | .modelled written, _ => written
  | .poisoned, _ => .unknownOrMulti
  | .spared, b => b
  | .none, b => b

/-- Whether the statement can change the concrete value. A spared statement
can, exactly when constraint 10a's frame premise is false. That premise says a
refused text with no write position for an automatic, never address-taken name
does not write it, under the no-undefined-behaviour reading. -/
def Honest : Write → Bool → Prop
  | .spared, wrote => wrote = false
  | .none, wrote => wrote = false
  | _, _ => True

/-- Every write class keeps the binding's fact true, given the frame premise.
A modelled write is assumed to bind a fact true of what it wrote. -/
theorem every_write_keeps_the_fact_true (w : Write) (b : Binding)
    (before after : Bool) (wrote : Bool)
    (hb : Sound b before) (hh : Honest w wrote)
    (hv : wrote = false → after = before)
    (hm : ∀ written, w = .modelled written → Sound written after) :
    Sound (afterWrite w b) after := by
  cases w with
  | modelled written => exact hm written rfl
  | poisoned => exact trivial
  | spared =>
      simp only [Honest] at hh
      rw [hv hh]
      exact hb
  | none =>
      simp only [Honest] at hh
      rw [hv hh]
      exact hb

/-- The frame premise is needed: a spared statement that did write the name
leaves a false fact standing. -/
theorem a_spared_write_that_wrote_breaks_it :
    Sound .emptyTargets true ∧ ¬ Sound (afterWrite .spared .emptyTargets) false := by
  simp [Sound, afterWrite]

/-! ### The CFG: pruning loses no reachable node -/

/-- A branch node of the custody work list's CFG: its edge count and targets,
the binding its test reads at the settled state, each edge's null assumption,
and `LegacyCfgNode::loop_exit_edge`. A node that tests nothing is a node whose
binding is `unbound`. -/
structure Node where
  edgeCount : Nat
  target : Nat → Nat
  binding : Binding
  assumeNull : Nat → Bool
  loopExitEdge : Option Nat

/-- The work list's propagation rule: an edge is taken unless the value route
prunes it, and a loop header's exit edge is always taken. -/
def propagates (n : Node) (e : Nat) : Prop :=
  e < n.edgeCount ∧
    (refine n.binding (n.assumeNull e) ≠ .infeasible ∨ n.loopExitEdge = some e)

/-- The nodes the analysis visits. -/
inductive Reach (c : Nat → Node) (entry : Nat) : Nat → Prop where
  | start : Reach c entry entry
  | step {n e : Nat} : Reach c entry n → propagates (c n) e →
      Reach c entry ((c n).target e)

/-- Concrete execution. `S` is the concrete state. `isNull n σ` is the value
node `n`'s test reads, and `post n e σ σ'` is any effect of the statements
between the edge and the next node. A test takes exactly the edge whose
assumption matches the value. -/
inductive ConcreteReach {S : Type} (c : Nat → Node) (entry : Nat) (init : S → Prop)
    (isNull : Nat → S → Bool) (post : Nat → Nat → S → S → Prop) : Nat → S → Prop where
  | start {σ : S} : init σ → ConcreteReach c entry init isNull post entry σ
  | step {n e : Nat} {σ σ' : S} :
      ConcreteReach c entry init isNull post n σ →
      e < (c n).edgeCount →
      (c n).assumeNull e = isNull n σ →
      post n e σ σ' →
      ConcreteReach c entry init isNull post ((c n).target e) σ'

/-- **The premise.** The settled binding each test reads is true of every
concrete state that reaches the test. It holds when (i) no object the gateway
holds a value fact about is modified asynchronously, and (ii) constraint 10a's
frame premise holds (`every_write_keeps_the_fact_true`). -/
def AbstractionSound {S : Type} (c : Nat → Node) (entry : Nat) (init : S → Prop)
    (isNull : Nat → S → Bool) (post : Nat → Nat → S → S → Prop) : Prop :=
  ∀ n σ, ConcreteReach c entry init isNull post n σ → Sound (c n).binding (isNull n σ)

/-- Every concretely reachable node is analysed. -/
theorem concrete_reach_is_analysed {S : Type} (c : Nat → Node) (entry : Nat)
    (init : S → Prop) (isNull : Nat → S → Bool) (post : Nat → Nat → S → S → Prop)
    (hsound : AbstractionSound c entry init isNull post)
    (n : Nat) (σ : S) (h : ConcreteReach c entry init isNull post n σ) :
    Reach c entry n := by
  induction h with
  | start _ => exact Reach.start
  | @step m e τ τ' hr hlt hmatch _ ih =>
      refine Reach.step ih ⟨hlt, Or.inl ?_⟩
      intro hp
      exact a_pruned_arm_is_never_taken (c m).binding ((c m).assumeNull e) (isNull m τ)
        (hsound m τ hr) hp hmatch

/-- A diagnostic a concretely reachable node emits is reported: pruning
withdraws none. -/
theorem no_reachable_diagnostic_is_pruned {S : Type} (c : Nat → Node) (entry : Nat)
    (init : S → Prop) (isNull : Nat → S → Bool) (post : Nat → Nat → S → S → Prop)
    (hsound : AbstractionSound c entry init isNull post)
    (emits : Nat → Nat → Prop) (d : Nat)
    (h : ∃ n σ, ConcreteReach c entry init isNull post n σ ∧ emits n d) :
    ∃ n, Reach c entry n ∧ emits n d := by
  obtain ⟨n, σ, hr, he⟩ := h
  exact ⟨n, concrete_reach_is_analysed c entry init isNull post hsound n σ hr, he⟩

/-- Invariant 1, stated. Under the premise, a function the analysis calls
`Safe` (no diagnostic at any analysed node) has no concretely reachable
diagnostic. -/
theorem safe_is_sound_under_the_premise {S : Type} (c : Nat → Node) (entry : Nat)
    (init : S → Prop) (isNull : Nat → S → Bool) (post : Nat → Nat → S → S → Prop)
    (hsound : AbstractionSound c entry init isNull post)
    (emits : Nat → Nat → Prop)
    (safe : ¬ ∃ d n, Reach c entry n ∧ emits n d) :
    ¬ ∃ d n σ, ConcreteReach c entry init isNull post n σ ∧ emits n d := by
  rintro ⟨d, h⟩
  exact safe ⟨d, no_reachable_diagnostic_is_pruned c entry init isNull post hsound emits d h⟩

/-! ### Non-vacuity: the premise is needed -/

/-- `void *p = q_alloc(); if (!p) return; ... if (p) {} else { q_free(p);
q_free(p); }` with the second test's binding known non-null. Node 0 is that
test: edge 0 assumes null and leads to node 1, the double release; edge 1
leads to node 2. -/
def witness : Nat → Node := fun n =>
  if n = 0 then
    { edgeCount := 2, target := fun e => if e = 0 then 1 else 2,
      binding := .knownNonNull, assumeNull := fun e => e = 0, loopExitEdge := none }
  else
    { edgeCount := 0, target := fun _ => n, binding := .unbound,
      assumeNull := fun _ => false, loopExitEdge := none }

/-- The analysis never visits the double release. -/
theorem the_witness_prunes_the_null_arm : ¬ Reach witness 0 1 := by
  intro h
  generalize hm : (1 : Nat) = m at h
  induction h with
  | start => exact absurd hm (by decide)
  | @step n e hr hp _ =>
      by_cases hn : n = 0
      · subst hn
        have he : e < 2 := hp.1
        rcases hp.2 with hr' | hx
        · have : e ≠ 0 := by
            intro he0
            subst he0
            exact hr' (by simp [witness, refine])
          have : e = 1 := by omega
          subst this
          simp [witness] at hm
        · simp [witness] at hx
      · have : e < 0 := by
          have hp1 := hp.1
          simp [witness, hn] at hp1
        omega

/-- If the tested value can be null at the test, which the binding denies, the
C takes the pruned arm. That happens exactly when the premise is false, for
example when a write the analysis spared changed the value. The diagnostic
there is lost. -/
theorem the_premise_is_needed :
    ConcreteReach (S := Bool) witness 0 (fun σ => σ = true) (fun _ σ => σ)
      (fun _ _ σ σ' => σ' = σ) 1 true ∧ ¬ Reach witness 0 1 := by
  refine ⟨?_, the_witness_prunes_the_null_arm⟩
  have h0 : ConcreteReach (S := Bool) witness 0 (fun σ => σ = true) (fun _ σ => σ)
      (fun _ _ σ σ' => σ' = σ) 0 true := ConcreteReach.start rfl
  have h1 := ConcreteReach.step (e := 0) (σ' := true) h0 (by simp [witness])
    (by simp [witness]) rfl
  simpa [witness] using h1

/-- And under the premise the same CFG loses nothing. The witness test's value
is non-null on every concrete run, so the double release is unreachable in the
C as well. -/
theorem the_witness_is_sound_when_the_value_is_non_null :
    AbstractionSound (S := Bool) witness 0 (fun σ => σ = false) (fun _ σ => σ)
      (fun _ _ σ σ' => σ' = σ) := by
  intro n σ h
  have hσ : σ = false := by
    induction h with
    | start hi => exact hi
    | step _ _ _ hpost ih => rw [hpost]; exact ih
  by_cases hn : n = 0
  · subst hn; subst hσ; simp [witness, Sound]
  · simp [witness, hn, Sound]

end QCore.ScalarRouteBranchPruning

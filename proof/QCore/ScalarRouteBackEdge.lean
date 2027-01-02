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

namespace QCore.ScalarRouteBackEdge

/-! Card `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`: a loop header's body/back edge
is never removed from a modelled value unless the condition variable is proved
loop-invariant across the loop body.

Card `SCALAR-ROUTE-EXIT-EDGE` (wave 37) restricted the EXIT direction of
`refine_pointer_null`'s `Infeasible` arm and deliberately left the sibling
BODY/BACK edge untouched. A positively spelled loop header (`while (flag)` with
a known-null binding, `while (!p)` with a known-non-null one) still dropped its
body edge from a modelled value, on the same two unverifiable premises:
asynchronous modification (`volatile`, address-taken, or non-automatic objects)
and body writes or spared refusals (`SCALAR-ROUTE-POISON-DEPENDENCE`).

This module models the extended retention rule implemented in
`crates/qcore-c-gateway/src/legacy_transfer.rs` (`loop_body_edge_retained`) and
mirrored in `crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs`:

* A loop header's **exit** edge is still never removed
  (`the_exit_edge_is_still_never_removed`).
* A loop header's **body/back** edge is retained whenever the static
  loop-invariance check `bodyConditionInvariant` does not hold
  (`an_unproved_body_edge_is_never_removed`).
* Conservativity: `propagation_only_grows`, `exit_only_reach_implies_reach`,
  `no_diagnostic_is_withdrawn`, and `the_rule_never_promotes_to_safe`
  (invariant 1).
* Boundary: ordinary `if` branches (`a_branch_is_unchanged`) and loop headers
  whose condition variable is proved loop-invariant
  (`a_proved_invariant_body_edge_is_unchanged`) behave exactly as before,
  preserving path sensitivity and the pinned `do { q_free(p); } while (flag);`
  boundary.
* Premise decomposition: `bodyInvariant` holds iff the variable is non-volatile,
  not mutated in the body, and no spared/unmodeled instruction can write it
  (`body_invariant_iff_all_three_clear`, `retention_covers_unproved_bodies`).
-/

/-! ### The pruning site -/

/-- The three answers `refine_pointer_null` gives for one edge. -/
inductive Refinement where
  | refined
  | infeasible
  | unknown
  deriving DecidableEq, Repr

/-- A branch node of the custody work list's CFG. `loopExitEdge` is
`LegacyCfgNode::loop_exit_edge` (`none` for non-loop branches such as `if`);
`bodyConditionInvariant` is the static result of checking that the tested
variable is in `conditional_names` (unshadowed, non-address-taken automatic
local, non-volatile) and every node in the loop body preserves it without
unmodeled/spared instructions. -/
structure Header where
  edgeCount : Nat
  target : Nat → Nat
  loopExitEdge : Option Nat
  bodyConditionInvariant : Bool
  refine : Nat → Refinement

/-- An edge is a loop header's exit edge. -/
def exitEdgeRetained (h : Header) (edge : Nat) : Prop :=
  h.loopExitEdge = some edge

/-- An edge is a loop header's body/back edge whose condition variable is not
proved loop-invariant (`loop_body_edge_retained`). -/
def bodyEdgeRetained (h : Header) (edge : Nat) : Prop :=
  ∃ x, h.loopExitEdge = some x ∧ edge ≠ x ∧ h.bodyConditionInvariant = false

/-- The propagation rule **before** this card (`SCALAR-ROUTE-EXIT-EDGE`):
retains a loop header's exit edge, but drops any other `Infeasible` edge. -/
def exitOnlyPropagates (h : Header) (edge : Nat) : Prop :=
  edge < h.edgeCount ∧
    (h.refine edge ≠ Refinement.infeasible ∨ exitEdgeRetained h edge)

/-- The propagation rule **this card** lands: retains a loop header's exit
edge and also retains a loop header's body/back edge whenever the condition
variable is not proved loop-invariant. -/
def propagates (h : Header) (edge : Nat) : Prop :=
  edge < h.edgeCount ∧
    (h.refine edge ≠ Refinement.infeasible ∨
      exitEdgeRetained h edge ∨
      bodyEdgeRetained h edge)

/-! ### The rules -/

/-- A loop header's exit edge is still never removed. -/
theorem the_exit_edge_is_still_never_removed (h : Header) (e : Nat)
    (hx : h.loopExitEdge = some e) (hlt : e < h.edgeCount) :
    propagates h e :=
  ⟨hlt, Or.inr (Or.inl hx)⟩

/-- A loop header's body/back edge is never removed when its condition variable
is not proved loop-invariant. -/
theorem an_unproved_body_edge_is_never_removed (h : Header) (e x : Nat)
    (hx : h.loopExitEdge = some x) (hne : e ≠ x)
    (hinv : h.bodyConditionInvariant = false) (hlt : e < h.edgeCount) :
    propagates h e :=
  ⟨hlt, Or.inr (Or.inr ⟨x, hx, hne, hinv⟩)⟩

/-- Conservativity at the edge level: the propagated edge set only grows. -/
theorem propagation_only_grows (h : Header) (e : Nat)
    (hb : exitOnlyPropagates h e) :
    propagates h e := by
  rcases hb with ⟨hlt, hr | hx⟩
  · exact ⟨hlt, Or.inl hr⟩
  · exact ⟨hlt, Or.inr (Or.inl hx)⟩

/-! ### The boundary: what did not move -/

/-- An ordinary `if` branch (`loopExitEdge = none`) is completely unchanged,
preserving path sensitivity. -/
theorem a_branch_is_unchanged (h : Header) (hn : h.loopExitEdge = none) (e : Nat) :
    propagates h e ↔ exitOnlyPropagates h e := by
  constructor
  · rintro ⟨hlt, hr | hx | ⟨x, hx, _, _⟩⟩
    · exact ⟨hlt, Or.inl hr⟩
    · rw [exitEdgeRetained, hn] at hx
      exact absurd hx (by simp)
    · rw [hn] at hx
      exact absurd hx (by simp)
  · exact propagation_only_grows h e

/-- A loop header whose condition variable *is* proved loop-invariant
(`bodyConditionInvariant = true`) keeps the same body-edge behaviour as before,
preserving the pinned `do { q_free(p); } while (flag);` boundary. -/
theorem a_proved_invariant_body_edge_is_unchanged (h : Header) (e x : Nat)
    (_hx : h.loopExitEdge = some x) (_hne : e ≠ x)
    (hinv : h.bodyConditionInvariant = true) :
    propagates h e ↔ exitOnlyPropagates h e := by
  constructor
  · rintro ⟨hlt, hr | hex | ⟨_, _, _, hfalse⟩⟩
    · exact ⟨hlt, Or.inl hr⟩
    · exact ⟨hlt, Or.inr hex⟩
    · rw [hinv] at hfalse
      exact absurd hfalse (by decide)
  · exact propagation_only_grows h e

/-! ### Nothing is lost (Invariant 1) -/

/-- Reachability under the prior (`SCALAR-ROUTE-EXIT-EDGE`) rule. -/
inductive ExitOnlyReach (c : Nat → Header) (entry : Nat) : Nat → Prop where
  | start : ExitOnlyReach c entry entry
  | step {n e : Nat} : ExitOnlyReach c entry n → exitOnlyPropagates (c n) e →
      ExitOnlyReach c entry ((c n).target e)

/-- Reachability under this card's rule. -/
inductive Reach (c : Nat → Header) (entry : Nat) : Nat → Prop where
  | start : Reach c entry entry
  | step {n e : Nat} : Reach c entry n → propagates (c n) e →
      Reach c entry ((c n).target e)

/-- Every node reached before is still reached now. -/
theorem exit_only_reach_implies_reach (c : Nat → Header) (entry n : Nat)
    (h : ExitOnlyReach c entry n) : Reach c entry n := by
  induction h with
  | start => exact Reach.start
  | step _ hp ih => exact Reach.step ih (propagation_only_grows _ _ hp)

/-- No diagnostic reported before is withdrawn. -/
theorem no_diagnostic_is_withdrawn (c : Nat → Header) (entry : Nat)
    (emits : Nat → Nat → Prop) (d : Nat)
    (h : ∃ n, ExitOnlyReach c entry n ∧ emits n d) :
    ∃ n, Reach c entry n ∧ emits n d := by
  obtain ⟨n, hr, he⟩ := h
  exact ⟨n, exit_only_reach_implies_reach c entry n hr, he⟩

/-- Invariant 1: if a function is `Safe` (no diagnostic) after this card, it
was `Safe` before it. -/
theorem the_rule_never_promotes_to_safe (c : Nat → Header) (entry : Nat)
    (emits : Nat → Nat → Prop)
    (safeAfter : ¬ ∃ d n, Reach c entry n ∧ emits n d) :
    ¬ ∃ d n, ExitOnlyReach c entry n ∧ emits n d := by
  rintro ⟨d, n, hr, he⟩
  exact safeAfter ⟨d, n, exit_only_reach_implies_reach c entry n hr, he⟩

/-! ### Non-vacuity witnesses -/

/-- A loop header (`while (flag) { flag = 1; q_free(p); q_free(p); }`) whose
body edge (`0`) is called infeasible on entry and whose condition variable is
mutated in the body (`bodyConditionInvariant = false`). -/
def mutatedBodyHeader : Header where
  edgeCount := 2
  target := fun e => if e = 1 then 20 else 10
  loopExitEdge := some 1
  bodyConditionInvariant := false
  refine := fun e => if e = 0 then Refinement.infeasible else Refinement.refined

/-- The prior rule dropped the body edge of `mutatedBodyHeader`. -/
theorem the_exit_only_rule_drops_the_body_edge
    (h : exitOnlyPropagates mutatedBodyHeader 0) : False := by
  rcases h with ⟨_, hr | hx⟩
  · exact hr (by simp [mutatedBodyHeader])
  · exact absurd hx (by simp [exitEdgeRetained, mutatedBodyHeader])

/-- This card's rule retains the body edge of `mutatedBodyHeader`. -/
theorem the_new_rule_keeps_the_body_edge : propagates mutatedBodyHeader 0 :=
  an_unproved_body_edge_is_never_removed mutatedBodyHeader 0 1 rfl (by decide) rfl (by decide)

/-- Both rules agree on the exit edge (`1`) of `mutatedBodyHeader`. -/
theorem the_witness_agrees_on_the_exit_edge :
    exitOnlyPropagates mutatedBodyHeader 1 ∧ propagates mutatedBodyHeader 1 :=
  ⟨⟨by decide, Or.inl (by simp [mutatedBodyHeader])⟩,
   ⟨by decide, Or.inl (by simp [mutatedBodyHeader])⟩⟩

/-- A loop header (`do { q_free(p); } while (flag);`) whose condition variable
is proved loop-invariant (`bodyConditionInvariant = true`). -/
def invariantBodyHeader : Header where
  edgeCount := 2
  target := fun e => if e = 1 then 20 else 10
  loopExitEdge := some 1
  bodyConditionInvariant := true
  refine := fun e => if e = 0 then Refinement.infeasible else Refinement.refined

/-- The proved-invariant body edge stays pruned, matching the pinned
`scalar_route_exit_edge` / `constant_do_while` boundary. -/
theorem the_invariant_body_edge_stays_pruned
    (h : propagates invariantBodyHeader 0) : False := by
  rcases h with ⟨_, hr | hx | ⟨_, _, _, hfalse⟩⟩
  · exact hr (by simp [invariantBodyHeader])
  · exact absurd hx (by simp [exitEdgeRetained, invariantBodyHeader])
  · exact absurd hfalse (by simp [invariantBodyHeader])

/-! ### Premise decomposition: volatile, body mutation, and spared writes -/

/-- The three hazards that defeat loop-invariance of a loop header's condition
variable: `volatile` / non-automatic / address-taken (`volatileOrAliased`),
a modelled write to the variable in the loop body (`bodyMutates`), or an
unmodeled / spared instruction in the loop body (`sparedWrite`). -/
structure BodyPremise where
  volatileOrAliased : Bool
  bodyMutates : Bool
  sparedWrite : Bool
  deriving DecidableEq, Repr

/-- The static loop-invariance certificate holds only when all three hazards
are ruled out. -/
def bodyInvariant (p : BodyPremise) : Bool :=
  !p.volatileOrAliased && !p.bodyMutates && !p.sparedWrite

theorem volatile_forces_body_retention (p : BodyPremise)
    (hv : p.volatileOrAliased = true) :
    bodyInvariant p = false := by
  simp [bodyInvariant, hv]

theorem body_mutation_forces_body_retention (p : BodyPremise)
    (hm : p.bodyMutates = true) :
    bodyInvariant p = false := by
  simp [bodyInvariant, hm]

theorem spared_write_forces_body_retention (p : BodyPremise)
    (hs : p.sparedWrite = true) :
    bodyInvariant p = false := by
  simp [bodyInvariant, hs]

theorem body_invariant_iff_all_three_clear (p : BodyPremise) :
    bodyInvariant p = true ↔
      p.volatileOrAliased = false ∧ p.bodyMutates = false ∧ p.sparedWrite = false := by
  cases p with
  | mk v m s => cases v <;> cases m <;> cases s <;> decide

/-- Whenever any of the three hazards is present and the header certifies
`bodyConditionInvariant = bodyInvariant p`, the body edge is guaranteed to be
retained. -/
theorem retention_covers_unproved_bodies (h : Header) (p : BodyPremise) (e x : Nat)
    (hcert : h.bodyConditionInvariant = bodyInvariant p)
    (hx : h.loopExitEdge = some x) (hne : e ≠ x) (hlt : e < h.edgeCount)
    (hhazard : p.volatileOrAliased = true ∨ p.bodyMutates = true ∨ p.sparedWrite = true) :
    propagates h e := by
  apply an_unproved_body_edge_is_never_removed h e x hx hne _ hlt
  rw [hcert]
  rcases hhazard with hv | hm | hs
  · exact volatile_forces_body_retention p hv
  · exact body_mutation_forces_body_retention p hm
  · exact spared_write_forces_body_retention p hs

/-! ### A body that only clears the variable -/

/-- What one loop-body instruction does to the tested variable. -/
inductive BodyStep where
  | preserve
  | clear
  | write (value : Nat)
  deriving DecidableEq, Repr

/-- The variable's value after one instruction (`0` is null). -/
def BodyStep.apply : BodyStep → Nat → Nat
  | .preserve, v => v
  | .clear, _ => 0
  | .write value, _ => value

/-- One walk through the loop body. -/
def runBody (steps : List BodyStep) (v : Nat) : Nat :=
  steps.foldl (fun v step => step.apply v) v

/-- The per-instruction check of `loop_body_edge_retained`: a clear is
admitted only when the pruned edge assumes the variable non-null. -/
def stepAdmitted (edgeAssumesNonNull : Bool) : BodyStep → Bool
  | .preserve => true
  | .clear => edgeAssumesNonNull
  | .write _ => false

/-- An admitted body keeps a null variable null. -/
theorem an_admitted_body_keeps_null (b : Bool) (steps : List BodyStep)
    (h : steps.all (stepAdmitted b) = true) : runBody steps 0 = 0 := by
  induction steps with
  | nil => rfl
  | cons s rest ih =>
      simp only [List.all_cons, Bool.and_eq_true] at h
      cases s with
      | preserve => simpa [runBody, BodyStep.apply] using ih h.2
      | clear => simpa [runBody, BodyStep.apply] using ih h.2
      | write _ => simp [stepAdmitted] at h

/-- Over any number of iterations of admitted bodies, a variable that is null
at the header never takes the edge that assumes it non-null. -/
theorem a_clearing_body_never_takes_the_non_null_edge (walks : List (List BodyStep))
    (h : ∀ steps ∈ walks, steps.all (stepAdmitted true) = true) :
    ¬ walks.foldl (fun v steps => runBody steps v) 0 ≠ 0 := by
  intro hne
  apply hne
  clear hne
  induction walks with
  | nil => rfl
  | cons steps rest ih =>
      have hs := an_admitted_body_keeps_null true steps (h steps (by simp))
      simp only [List.foldl_cons, hs]
      exact ih (fun s hm => h s (by simp [hm]))

/-- When the pruned edge assumes the variable null, the body must preserve it
exactly: a clear is not admitted. -/
theorem a_clear_is_refused_on_the_null_edge : stepAdmitted false .clear = false := rfl

/-- A write of any other value is never admitted. -/
theorem any_other_write_is_refused (b : Bool) (v : Nat) :
    stepAdmitted b (.write v) = false := rfl

/-- An admitted body on the null edge leaves every value unchanged. -/
theorem the_null_edge_needs_an_exact_body (steps : List BodyStep) (v : Nat)
    (h : steps.all (stepAdmitted false) = true) : runBody steps v = v := by
  induction steps with
  | nil => rfl
  | cons s rest ih =>
      simp only [List.all_cons, Bool.and_eq_true] at h
      cases s with
      | preserve => simpa [runBody, BodyStep.apply] using ih h.2
      | clear => simp [stepAdmitted] at h
      | write _ => simp [stepAdmitted] at h

end QCore.ScalarRouteBackEdge

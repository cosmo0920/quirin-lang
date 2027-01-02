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

import QCore.JoinedProvenanceCycles

/-!
# Entry-agreement condition for acyclic fixed-point uniqueness
(card `JPC-UNIQUENESS-ENTRY-AGREEMENT-UNSTATED`)

`QCore.JoinedProvenanceCycles.acyclic_solution_is_unique` proves that on an
acyclic graph, any two fixed-point solutions `a` and `b` agree everywhere
**provided** they agree at the entry (`a g.entry = b g.entry`). Citing that
theorem as "the fixed-point equation has exactly one solution on an acyclic
graph" omits the entry-agreement hypothesis and is false as stated: distinct
entry claims yield distinct fixed-point solutions on the same acyclic graph.

This module discharges `JPC-UNIQUENESS-ENTRY-AGREEMENT-UNSTATED` by proving:

1. **Necessity of entry agreement (explicit counterexample):** on the two-node
   acyclic graph `0 -> 1` with identity transfer (`counterexampleGraph`),
   every entry claim `c₀ : Claim` extends to a fixed-point solution
   `solForEntry c₀` (`solForEntry_is_fixed_point`). In particular, `solEmpty`
   (entry `False`) and `solClaiming name` (entry `fun m => m = name`) are both
   fixed-point solutions on the same acyclic graph that disagree at both entry
   `0` and non-entry node `1` (`uniqueness_fails_without_entry_agreement`).
2. **Sufficiency and exact equivalence on acyclic graphs:** among fixed-point
   solutions on an acyclic graph `g`, global agreement (`∀ n, a n = b n`) holds
   **if and only if** the solutions agree at entry (`a g.entry = b g.entry`)
   (`acyclic_solutions_agree_iff_entry_agrees`).
3. **Two-route conservative extension under canonical empty-entry seeding:**
   when the acyclic topological pass (`derive`) and the cyclic fixed-point pass
   (`iterate`) both seed `g.entry` to `emptyEntry := fun _ => False` (matching
   `legacy_joined_provenance::entry_facts`), they agree at every node of every
   acyclic graph (`two_routes_with_empty_entry_agree`).
4. **Entry-state pinning soundness with back edges to entry:** pinning
   `value g.entry = emptyEntry` (matching `if node == cfg.entry { continue; }`
   in `legacy_joined_provenance::iterate`) satisfies the fixed-point inequality
   even if a cyclic graph has back edges returning directly to `g.entry`
   (`pinned_empty_entry_sound_with_back_edges_to_entry`).
-/

namespace QCore.JpcUniquenessEntryAgreement

open QCore.CGatewayRefinements
open QCore.JoinedProvenanceCycles

/-! ## Predicates for acyclicity, fixed-point solutions, and entry seeding -/

/-- A graph is acyclic when its edges strictly increase a `Nat` rank. -/
def IsAcyclic (g : Graph) (rank : Node → Nat) : Prop :=
  ∀ p n, n ∈ g.succ p → rank p < rank n

/-- `v` satisfies the non-entry fixed-point equation of `g`: every node other
    than `g.entry` equals the meet of its predecessors' transferred claims. -/
def IsFixedPoint (g : Graph) (v : Node → Claim) : Prop :=
  ∀ n, n ≠ g.entry → v n = meetPreds g v n

/-- The canonical empty entry claim (`Facts::default()` in
    `legacy_joined_provenance.rs`): no caller resource is seeded at entry. -/
def emptyEntry : Claim := fun _ => False

theorem emptyEntry_is_sound (site : Nat) (w : World) :
    soundAt site w emptyEntry :=
  claiming_nothing_is_sound site w

/-! ## Part (a): Entry agreement is necessary for uniqueness -/

/-- Minimal two-node acyclic graph `0 -> 1` with entry `0` and identity
    transfer. -/
def counterexampleGraph : Graph where
  succ
    | 0 => [1]
    | _ => []
  entry := 0
  transfer _ w := w
  abstractOut _ _ c := c

/-- `counterexampleGraph` is acyclic, witnessed by `rank := id`. -/
theorem counterexampleGraph_acyclic : IsAcyclic counterexampleGraph id := by
  intro p n hmem
  cases p with
  | zero =>
      simp [counterexampleGraph] at hmem
      subst hmem
      exact Nat.zero_lt_one
  | succ k =>
      simp [counterexampleGraph] at hmem

/-- For any entry claim `c₀`, the unique fixed-point solution on
    `counterexampleGraph` seeded with `c₀` at entry `0`:
    - node `0` carries `c₀`,
    - node `1` carries `c₀` (its sole predecessor is `0` with identity transfer),
    - unreachable nodes `≥ 2` have no predecessors, so their vacuous meet is `True`. -/
def solForEntry (c₀ : Claim) : Node → Claim
  | 0 => c₀
  | 1 => c₀
  | _ => fun _ => True

theorem solForEntry_entry (c₀ : Claim) :
    solForEntry c₀ counterexampleGraph.entry = c₀ := rfl

theorem solForEntry_is_fixed_point (c₀ : Claim) :
    IsFixedPoint counterexampleGraph (solForEntry c₀) := by
  intro n hne
  cases n with
  | zero => exact absurd rfl hne
  | succ k =>
      cases k with
      | zero =>
          funext m
          apply propext
          simp only [solForEntry, meetPreds]
          constructor
          · intro hc p hmem
            cases p with
            | zero => exact hc
            | succ j => simp [counterexampleGraph] at hmem
          · intro h
            exact h 0 (by simp [counterexampleGraph])
      | succ k' =>
          funext m
          apply propext
          simp only [solForEntry, meetPreds]
          constructor
          · intro _ p hmem
            cases p with
            | zero => simp [counterexampleGraph] at hmem
            | succ j => simp [counterexampleGraph] at hmem
          · intro _
            trivial

/-- Concrete solution seeded with `emptyEntry` (`False`). -/
def solEmpty : Node → Claim := solForEntry emptyEntry

/-- Concrete solution seeded with a singleton claim `{name}`. -/
def solClaiming (name : Nat) : Node → Claim := solForEntry (fun m => m = name)

theorem solEmpty_is_fixed_point : IsFixedPoint counterexampleGraph solEmpty :=
  solForEntry_is_fixed_point emptyEntry

theorem solClaiming_is_fixed_point (name : Nat) :
    IsFixedPoint counterexampleGraph (solClaiming name) :=
  solForEntry_is_fixed_point (fun m => m = name)

theorem solEmpty_ne_solClaiming_at_entry (name : Nat) :
    solEmpty counterexampleGraph.entry ≠ solClaiming name counterexampleGraph.entry := by
  intro heq
  have h : (solEmpty 0) name = (solClaiming name 0) name := congrFun heq name
  have htrue : (solClaiming name 0) name := rfl
  rw [← h] at htrue
  exact htrue

theorem solEmpty_ne_solClaiming_at_node1 (name : Nat) :
    solEmpty 1 ≠ solClaiming name 1 := by
  intro heq
  have h : (solEmpty 1) name = (solClaiming name 1) name := congrFun heq name
  have htrue : (solClaiming name 1) name := rfl
  rw [← h] at htrue
  exact htrue

/-- **Necessity of entry agreement:** without requiring `a g.entry = b g.entry`,
    an acyclic graph can admit distinct fixed-point solutions that disagree
    both at the entry and at reachable non-entry nodes. -/
theorem uniqueness_fails_without_entry_agreement :
    ∃ (g : Graph) (rank : Node → Nat) (a b : Node → Claim),
      IsAcyclic g rank ∧
      IsFixedPoint g a ∧
      IsFixedPoint g b ∧
      a g.entry ≠ b g.entry ∧
      ∃ n, n ≠ g.entry ∧ a n ≠ b n :=
  ⟨counterexampleGraph, id, solEmpty, solClaiming 0,
    counterexampleGraph_acyclic,
    solEmpty_is_fixed_point,
    solClaiming_is_fixed_point 0,
    solEmpty_ne_solClaiming_at_entry 0,
    ⟨1, Nat.one_ne_zero, solEmpty_ne_solClaiming_at_node1 0⟩⟩

/-! ## Part (b): Uniqueness among fixed-point solutions agreeing at entry -/

/-- **Uniqueness given entry agreement:** on any acyclic graph `g`, any two
    fixed-point solutions `a` and `b` that agree at `g.entry` agree at every
    node. -/
theorem acyclic_unique_given_entry_agreement
    (g : Graph) (rank : Node → Nat)
    (hacyc : IsAcyclic g rank)
    (a b : Node → Claim)
    (ha : IsFixedPoint g a)
    (hb : IsFixedPoint g b)
    (hentry : a g.entry = b g.entry) :
    ∀ n, a n = b n :=
  acyclic_solution_is_unique g rank hacyc a b hentry ha hb

/-- Functional equality form of `acyclic_unique_given_entry_agreement`. -/
theorem acyclic_unique_funext
    (g : Graph) (rank : Node → Nat)
    (hacyc : IsAcyclic g rank)
    (a b : Node → Claim)
    (ha : IsFixedPoint g a)
    (hb : IsFixedPoint g b)
    (hentry : a g.entry = b g.entry) :
    a = b :=
  funext (acyclic_unique_given_entry_agreement g rank hacyc a b ha hb hentry)

/-- **Exact characterization on acyclic graphs:** two fixed-point solutions
    agree everywhere if and only if they agree at the entry. -/
theorem acyclic_solutions_agree_iff_entry_agrees
    (g : Graph) (rank : Node → Nat)
    (hacyc : IsAcyclic g rank)
    (a b : Node → Claim)
    (ha : IsFixedPoint g a)
    (hb : IsFixedPoint g b) :
    (∀ n, a n = b n) ↔ a g.entry = b g.entry :=
  ⟨fun hall => hall g.entry,
   acyclic_unique_given_entry_agreement g rank hacyc a b ha hb⟩

/-! ## Two-route agreement and entry-state pinning -/

/-- **Conservative extension with explicit entry-seed agreement:** when the
    acyclic topological pass `topo` and the cyclic fixed-point pass `gfp` both
    seed `g.entry` to `emptyEntry` (matching `legacy_joined_provenance::entry_facts`),
    they compute the exact same claim at every node of every acyclic graph. -/
theorem two_routes_with_empty_entry_agree
    (g : Graph) (rank : Node → Nat)
    (hacyc : IsAcyclic g rank)
    (topo gfp : Node → Claim)
    (htopo_fp : IsFixedPoint g topo)
    (hgfp_fp : IsFixedPoint g gfp)
    (htopo_entry : topo g.entry = emptyEntry)
    (hgfp_entry : gfp g.entry = emptyEntry) :
    ∀ n, topo n = gfp n :=
  acyclic_unique_given_entry_agreement g rank hacyc topo gfp htopo_fp hgfp_fp
    (htopo_entry.trans hgfp_entry.symm)

/-- **Entry-state pinning soundness even with back edges to `g.entry`:**
    pinning `value g.entry = emptyEntry` (matching
    `if node == cfg.entry { continue; }` in `legacy_joined_provenance::iterate`)
    satisfies `fixed_point_is_sound`'s inequality at `g.entry` vacuously, so
    soundness over `Reach` holds even when a cycle jumps directly back to the
    entry node. -/
theorem pinned_empty_entry_sound_with_back_edges_to_entry
    (g : Graph) (w₀ : World) (site : Nat) (value : Node → Claim)
    (transfers : ∀ p n, TransferSound g site p n)
    (entry_pinned : value g.entry = emptyEntry)
    (non_entry_fp : ∀ p n, n ≠ g.entry → n ∈ g.succ p →
      ∀ m, value n m → g.abstractOut p n (value p) m) :
    ∀ n w, Reach g w₀ n w → soundAt site w (value n) := by
  apply fixed_point_is_sound g w₀ site value transfers
  · rw [entry_pinned]
    exact emptyEntry_is_sound site w₀
  · intro p n hmem m hm
    by_cases hentry : n = g.entry
    · subst hentry
      rw [entry_pinned] at hm
      exact False.elim hm
    · exact non_entry_fp p n hentry hmem m hm

end QCore.JpcUniquenessEntryAgreement

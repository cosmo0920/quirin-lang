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
# Per-node off-cycle execution property over `Reach`
(card `JPC-OFF-CYCLE-THEOREM-ACYCLIC-ONLY`)

`QCore.JoinedProvenanceCycles.an_off_cycle_node_does_not_return` assumed a
global strictly increasing `rank` over *every* edge of `g`, which asserts
whole-graph acyclicity and is therefore vacuous on graphs that contain cycles
elsewhere — the exact graphs `legacy_joined_provenance.rs`'s `fixed_point` and
per-node `acyclic_sites` / `on_cycle` test operate on. Moreover, it was stated
only over graph reachability `Steps`, not over the execution relation `Reach`.

This module discharges `JPC-OFF-CYCLE-THEOREM-ACYCLIC-ONLY` by proving the
**per-node** off-cycle execution property directly over `Reach` (and faithful
execution traces `Trace`) for **arbitrary graphs that may contain cycles
elsewhere**:

1. **`ReachPlus` (non-empty concrete execution continuation):** connects
   concrete `World`-carrying execution steps to `Reach` (`reachPlus_extends_reach`)
   and to graph reachability `Steps` (`reachPlus_implies_steps`,
   `steps_implies_reachPlus`).
2. **Per-node non-reentry over execution (`off_cycle_node_cannot_reenter_in_execution`):**
   for any graph `g` (possibly cyclic elsewhere), if `¬ Steps g n n` (matching
   `!on_cycle(n)` in `legacy_joined_provenance::acyclic_sites`), then no
   execution arriving at `(n, w)` via `Reach g w₀ n w` can ever take one or
   more concrete steps back to `n` in any world `w'`.
3. **At-most-once execution per call (`off_cycle_node_visited_at_most_once`):**
   every `Reach` state is witnessed by a concrete execution trace `Trace g w₀`
   (`reach_iff_exists_trace`), and for any off-cycle node `n` (`¬ Steps g n n`),
   `visits n tr ≤ 1` in every execution trace `tr` — regardless of cycles
   elsewhere in `g`.
4. **Non-vacuity on a cyclic graph (`cyclicExample`):** on the concrete cyclic
   graph `0 -> 1 -> 2 -> {1, 3}` (matching `cyclic_cfg` in
   `legacy_joined_provenance.rs`), no global rank exists, on-cycle node `1`
   can be visited twice in a single execution trace (`visits 1 tr = 2`), while
   off-cycle nodes `0` (before the cycle) and `3` (after the cycle) are each
   visited at most once in every execution trace.
5. **Per-node fixed-point soundness on cyclic graphs:** restricting a sound
   greatest-fixed-point claim to sites whose creating node satisfies
   `¬ Steps g creator creator` preserves `soundAt` over `Reach` while
   guaranteeing that every admitted site's creator executes at most once per
   call.
-/

namespace QCore.JpcOffCycleReach

open QCore.CGatewayRefinements
open QCore.JoinedProvenanceCycles

/-! ## Non-empty concrete execution continuations (`ReachPlus`) -/

/-- One or more concrete `World`-carrying execution steps from `(p, w)` to
    `(n, w')` along edges of `g`. -/
inductive ReachPlus (g : Graph) : Node → World → Node → World → Prop where
  | one {p n : Node} {w : World} :
      n ∈ g.succ p → ReachPlus g p w n (g.transfer p w)
  | step {p m n : Node} {w w' : World} :
      ReachPlus g p w m w' → n ∈ g.succ m → ReachPlus g p w n (g.transfer m w')

/-- Extending a reachable state `(p, w)` by a concrete continuation `ReachPlus`
    yields a `Reach` state. -/
theorem reachPlus_extends_reach
    (g : Graph) (w₀ : World) {p n : Node} {w w' : World}
    (hreach : Reach g w₀ p w) (hplus : ReachPlus g p w n w') :
    Reach g w₀ n w' := by
  induction hplus with
  | one hmem => exact Reach.step hreach hmem
  | step _ hmem ih => exact Reach.step (ih hreach) hmem

/-- Every concrete execution continuation projects to a non-empty graph path. -/
theorem reachPlus_implies_steps
    (g : Graph) {p n : Node} {w w' : World}
    (hplus : ReachPlus g p w n w') :
    Steps g p n := by
  induction hplus with
  | one hmem => exact Steps.one hmem
  | step _ hmem ih => exact Steps.trans ih hmem

/-- Conversely, every non-empty graph path induces a concrete execution
    continuation from any starting world `w`. -/
theorem steps_implies_reachPlus
    (g : Graph) {p n : Node} (w : World) (hsteps : Steps g p n) :
    ∃ w', ReachPlus g p w n w' := by
  induction hsteps with
  | one hmem => exact ⟨g.transfer _ w, ReachPlus.one hmem⟩
  | trans _ hmem ih =>
      obtain ⟨w', hw'⟩ := ih
      exact ⟨g.transfer _ w', ReachPlus.step hw' hmem⟩

/-- **Per-node off-cycle non-reentry over execution `Reach`:**
    in ANY graph `g` (which may contain cycles elsewhere), if a node `n` passes
    the per-node off-cycle test `¬ Steps g n n` (`!on_cycle(n)`), then once an
    execution reaches `(n, w)` via `Reach g w₀ n w`, no non-empty concrete
    continuation can return to `n` in any world `w'`. -/
theorem off_cycle_node_cannot_reenter_in_execution
    (g : Graph) (w₀ : World) (n : Node) (w w' : World)
    (hoff : ¬ Steps g n n)
    (_hreach : Reach g w₀ n w) :
    ¬ ReachPlus g n w n w' := by
  intro hplus
  exact hoff (reachPlus_implies_steps g hplus)

/-! ## Execution traces (`Trace`) and at-most-once execution per call -/

/-- A concrete execution trace from `(g.entry, w₀)`, stored in
    reverse-chronological order (head is the current `(Node, World)` state). -/
inductive Trace (g : Graph) (w₀ : World) : List (Node × World) → Prop where
  | start : Trace g w₀ [(g.entry, w₀)]
  | step {tr : List (Node × World)} {p n : Node} {w : World} :
      Trace g w₀ ((p, w) :: tr) →
      n ∈ g.succ p →
      Trace g w₀ ((n, g.transfer p w) :: (p, w) :: tr)

/-- Every state appearing in a `Trace` is `Reach`-able from `(g.entry, w₀)`. -/
theorem trace_mem_implies_reach
    (g : Graph) (w₀ : World) {tr : List (Node × World)}
    (htr : Trace g w₀ tr) :
    ∀ {n w}, (n, w) ∈ tr → Reach g w₀ n w := by
  induction htr with
  | start =>
      intro n w hmem
      simp only [List.mem_singleton, Prod.mk.injEq] at hmem
      rcases hmem with ⟨rfl, rfl⟩
      exact Reach.start
  | step hprev hedge ih =>
      intro n w hmem
      cases hmem with
      | head => exact Reach.step (ih (List.mem_cons_self ..)) hedge
      | tail _ htail => exact ih htail

/-- `Trace` is an exact witness of `Reach`: `(n, w)` is reachable iff it is
    the head of some concrete execution trace from `(g.entry, w₀)`. -/
theorem reach_iff_exists_trace (g : Graph) (w₀ : World) (n : Node) (w : World) :
    Reach g w₀ n w ↔ ∃ tr, Trace g w₀ ((n, w) :: tr) := by
  constructor
  · intro hreach
    induction hreach with
    | start => exact ⟨[], Trace.start⟩
    | step _ hedge ih =>
        obtain ⟨tr, htr⟩ := ih
        exact ⟨_ :: tr, Trace.step htr hedge⟩
  · rintro ⟨tr, htr⟩
    exact trace_mem_implies_reach g w₀ htr (List.mem_cons_self ..)

/-- Any earlier state `(m, w')` in a trace reaches the current head `(n, w)`
    in one or more concrete execution steps (`ReachPlus`). -/
theorem trace_head_reachable_from_tail
    (g : Graph) (w₀ : World) {n : Node} {w : World} {tr : List (Node × World)}
    (htr : Trace g w₀ ((n, w) :: tr)) :
    ∀ {m w'}, (m, w') ∈ tr → ReachPlus g m w' n w := by
  generalize hlist : (n, w) :: tr = states at htr
  induction htr generalizing n w tr with
  | start =>
      injection hlist with _ hnil
      subst hnil
      intro _ _ hmem
      cases hmem
  | step hprev hedge ih =>
      injection hlist with hhead htail
      injection hhead with hn hw
      subst hn hw htail
      intro m w' hmem
      simp only [List.mem_cons, Prod.mk.injEq] at hmem
      rcases hmem with ⟨rfl, rfl⟩ | hrest
      · exact ReachPlus.one hedge
      · exact ReachPlus.step (ih rfl hrest) hedge

/-- Number of times node `n` is visited in an execution trace `tr`. -/
def visits (n : Node) : List (Node × World) → Nat
  | [] => 0
  | (m, _) :: rest => (if m = n then 1 else 0) + visits n rest

theorem visits_eq_zero_of_not_mem (n : Node) :
    ∀ {tr : List (Node × World)}, (∀ w, (n, w) ∉ tr) → visits n tr = 0
  | [], _ => rfl
  | (m, w) :: rest, hnot => by
      have hne : m ≠ n := by
        intro heq
        subst heq
        exact hnot w (List.mem_cons_self ..)
      have hrest : ∀ w', (n, w') ∉ rest := fun w' hm =>
        hnot w' (List.mem_cons_of_mem _ hm)
      simp [visits, hne, visits_eq_zero_of_not_mem n hrest]

theorem exists_mem_of_visits_pos (n : Node) :
    ∀ {tr : List (Node × World)}, 0 < visits n tr → ∃ w, (n, w) ∈ tr
  | [], h => by simp [visits] at h
  | (m, w) :: rest, h => by
      by_cases heq : m = n
      · subst heq
        exact ⟨w, List.mem_cons_self ..⟩
      · simp only [visits, heq, ↓reduceIte, Nat.zero_add] at h
        obtain ⟨w', hw'⟩ := exists_mem_of_visits_pos n h
        exact ⟨w', List.mem_cons_of_mem _ hw'⟩

/-- **Per-node at-most-once execution per call:**
    in ANY graph `g` (which may contain cycles elsewhere), if `¬ Steps g n n`,
    then every concrete execution trace `Trace g w₀ tr` visits `n` at most once. -/
theorem off_cycle_node_visited_at_most_once
    (g : Graph) (w₀ : World) (n : Node) (hoff : ¬ Steps g n n)
    {tr : List (Node × World)} (htr : Trace g w₀ tr) :
    visits n tr ≤ 1 := by
  induction htr with
  | start =>
      simp only [visits, Nat.add_zero]
      split <;> decide
  | step hprev hedge ih =>
      rename_i tr' p m w
      by_cases heq : m = n
      · subst heq
        have hnot_in_tail : ∀ w', (m, w') ∉ (p, w) :: tr' := by
          intro w' hmem
          have hplus :=
            trace_head_reachable_from_tail g w₀ (Trace.step hprev hedge) hmem
          exact hoff (reachPlus_implies_steps g hplus)
        have hzero := visits_eq_zero_of_not_mem m hnot_in_tail
        show (if m = m then 1 else 0) + visits m ((p, w) :: tr') ≤ 1
        rw [hzero]
        simp
      · show (if m = n then 1 else 0) + visits n ((p, w) :: tr') ≤ 1
        simp only [heq, ↓reduceIte, Nat.zero_add]
        exact ih

/-! ## Per-node soundness for `acyclic_sites` on cyclic graphs -/

/-- Filtered claim matching `legacy_joined_provenance.rs`'s `acyclic_sites`
    restriction (`bindings.retain(|site, _| sites.contains(site))`): a site
    created at `creator` publishes `value` iff `¬ Steps g creator creator`. -/
def offCycleFilteredClaim
    (g : Graph) (creator : Node) (value : Node → Claim) : Node → Claim :=
  fun n m => ¬ Steps g creator creator ∧ value n m

/-- **Per-node soundness on cyclic graphs:** if a fixed-point `value` satisfies
    the entry and edge-transfer conditions on a (possibly cyclic) graph `g`,
    then for any site whose creating node `creator` passes `¬ Steps g creator creator`:
    1. `creator` executes at most once in every `Trace g w₀ tr`, and
    2. `offCycleFilteredClaim g creator value n` is sound at every `Reach g w₀ n w`. -/
theorem off_cycle_site_sound_in_cyclic_graph
    (g : Graph) (w₀ : World) (site : Nat) (creator : Node) (value : Node → Claim)
    (hoff : ¬ Steps g creator creator)
    (transfers : ∀ p n, TransferSound g site p n)
    (entry_sound : soundAt site w₀ (value g.entry))
    (fp : ∀ p n, n ∈ g.succ p → ∀ m, value n m → g.abstractOut p n (value p) m) :
    (∀ tr, Trace g w₀ tr → visits creator tr ≤ 1) ∧
    (∀ n w, Reach g w₀ n w → soundAt site w (offCycleFilteredClaim g creator value n)) := by
  refine ⟨fun tr htr => off_cycle_node_visited_at_most_once g w₀ creator hoff htr, ?_⟩
  intro n w hreach
  exact weakening_stays_sound site w (value n) (offCycleFilteredClaim g creator value n)
    (fun _ h => h.2)
    (fixed_point_is_sound g w₀ site value transfers entry_sound fp n w hreach)

/-- Any site created on a cycle (`Steps g creator creator`) derives no claim
    under `offCycleFilteredClaim` and is vacuously sound at every world. -/
theorem on_cycle_site_filtered_vacuously_sound
    (g : Graph) (site : Nat) (creator : Node) (value : Node → Claim)
    (hcyc : Steps g creator creator) (n : Node) (w : World) :
    (∀ m, ¬ offCycleFilteredClaim g creator value n m) ∧
    soundAt site w (offCycleFilteredClaim g creator value n) := by
  refine ⟨fun _ h => h.1 hcyc, ?_⟩
  exact weakening_stays_sound site w (fun _ => False) (offCycleFilteredClaim g creator value n)
    (fun _ h => False.elim (h.1 hcyc))
    (claiming_nothing_is_sound site w)

/-! ## Non-vacuity witness: a graph WITH a cycle (`0 -> 1 -> 2 -> {1, 3}`) -/

/-- Concrete cyclic graph matching `cyclic_cfg` in
    `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`:
    `0 -> 1 -> 2 -> {1, 3}`, entry `0`.
    Nodes `1` and `2` lie on a cycle; nodes `0` (before the cycle) and `3`
    (after the cycle) are off-cycle. -/
def cyclicExample : Graph where
  succ
    | 0 => [1]
    | 1 => [2]
    | 2 => [1, 3]
    | _ => []
  entry := 0
  transfer := fun _ w => w
  abstractOut := fun _ _ c => c

theorem cyclicExample_node1_on_cycle : Steps cyclicExample 1 1 :=
  Steps.trans (Steps.one (by decide : 2 ∈ cyclicExample.succ 1))
    (by decide : 1 ∈ cyclicExample.succ 2)

theorem cyclicExample_node2_on_cycle : Steps cyclicExample 2 2 :=
  Steps.trans (Steps.one (by decide : 1 ∈ cyclicExample.succ 2))
    (by decide : 2 ∈ cyclicExample.succ 1)

/-- No global strictly increasing rank exists on `cyclicExample`, proving that
    `JoinedProvenanceCycles.an_off_cycle_node_does_not_return` is inapplicable
    to this graph. -/
theorem cyclicExample_has_no_global_rank :
    ¬ ∃ rank : Node → Nat, ∀ p n, n ∈ cyclicExample.succ p → rank p < rank n := by
  rintro ⟨rank, hinc⟩
  have hlt := steps_increase_rank cyclicExample rank hinc 1 1 cyclicExample_node1_on_cycle
  exact Nat.lt_irrefl _ hlt

/-- Node `0` (before the cycle) is off-cycle in `cyclicExample`. -/
theorem cyclicExample_node0_off_cycle : ¬ Steps cyclicExample 0 0 := by
  intro hsteps
  cases hsteps with
  | one hmem => simp [cyclicExample] at hmem
  | trans hpre hmem =>
      -- Any node with `0 ∈ succ m` does not exist in `cyclicExample`.
      rename_i m
      match m, hmem with
      | 0, h => simp [cyclicExample] at h
      | 1, h => simp [cyclicExample] at h
      | 2, h => simp [cyclicExample] at h
      | _ + 3, h => simp [cyclicExample] at h

/-- Node `3` (after the cycle) is off-cycle in `cyclicExample`. -/
theorem cyclicExample_node3_off_cycle : ¬ Steps cyclicExample 3 3 := by
  intro hsteps
  have hge : ∀ p n, Steps cyclicExample p n → p = 3 → False := by
    intro p n hs
    induction hs with
    | one hmem =>
        intro hp; subst hp; simp [cyclicExample] at hmem
    | trans _ _ ih =>
        intro hp; exact ih hp
  exact hge 3 3 hsteps rfl

/-- **Non-vacuity for off-cycle node before a cycle:**
    in `cyclicExample` (which has a cycle `1 <-> 2`), node `0` is visited at
    most once in every concrete execution trace. -/
theorem cyclicExample_node0_visited_at_most_once
    (w₀ : World) {tr : List (Node × World)} (htr : Trace cyclicExample w₀ tr) :
    visits 0 tr ≤ 1 :=
  off_cycle_node_visited_at_most_once cyclicExample w₀ 0 cyclicExample_node0_off_cycle htr

/-- **Non-vacuity for off-cycle node after a cycle:**
    in `cyclicExample` (which has a cycle `1 <-> 2`), node `3` is visited at
    most once in every concrete execution trace. -/
theorem cyclicExample_node3_visited_at_most_once
    (w₀ : World) {tr : List (Node × World)} (htr : Trace cyclicExample w₀ tr) :
    visits 3 tr ≤ 1 :=
  off_cycle_node_visited_at_most_once cyclicExample w₀ 3 cyclicExample_node3_off_cycle htr

/-- **Contrast for on-cycle node:** in the same `cyclicExample`, on-cycle node
    `1` CAN be visited twice in a single concrete execution trace
    (`0 -> 1 -> 2 -> 1`). -/
theorem cyclicExample_node1_can_be_visited_twice (w₀ : World) :
    ∃ tr, Trace cyclicExample w₀ tr ∧ visits 1 tr = 2 := by
  have h0 : Trace cyclicExample w₀ [(0, w₀)] := Trace.start
  have h1 : Trace cyclicExample w₀ [(1, w₀), (0, w₀)] :=
    Trace.step h0 (by decide : 1 ∈ cyclicExample.succ 0)
  have h2 : Trace cyclicExample w₀ [(2, w₀), (1, w₀), (0, w₀)] :=
    Trace.step h1 (by decide : 2 ∈ cyclicExample.succ 1)
  have h3 : Trace cyclicExample w₀ [(1, w₀), (2, w₀), (1, w₀), (0, w₀)] :=
    Trace.step h2 (by decide : 1 ∈ cyclicExample.succ 2)
  exact ⟨_, h3, rfl⟩

end QCore.JpcOffCycleReach

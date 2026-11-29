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

import QCore.SlotMove

/-!
# Slot-move summaries (card SLOT-MOVE-SUMMARY-INFERENCE, rule 12x amended)

The abstract rule implemented by `crates/qcore-c-gateway/src/slot_move_summary.rs`
(`forwarded`, `decide`, `SUMMARY_VECTORS`) and its route-G reading
`legacy_slot_move_summary.rs`.

A helper whose slot formal is mentioned only as whole actuals at slot-moving
positions (rule 12x's caller's slot passed through) publishes its validated
summary with `resource_slot_moved(s, n)` on that formal, `n` nullable only
when every forwarded position is; a body that does not validate, or lies in a
recursive component, publishes nothing; a body with no passed-through formal
publishes as before.

## The theorems

* `a_summary_needs_every_mention_forwarded`,
  `a_nullable_summary_needs_every_forward_nullable`: what `forwarded` reads.
* `a_published_move_needs_a_validated_nonrecursive_body`,
  `no_passed_through_formal_is_ordinary`: what `decide` publishes.
* `two_moves_are_one`: two consecutive moves of one slot are one move that
  failed only if both did.
* **`the_summary_agrees_with_the_declared_clause`**: on every state and every
  failure pattern of a non-empty sequence of forwarded calls, the forwarded
  calls have exactly the effect of the one declared clause
  (`QCore.SlotMove.step` of `.move slot failed`), whose failure arm is the
  pattern where every forwarded call failed. So the caller's reading of the
  summary is the declared clause's reading, and `QCore.SlotMove`'s theorems
  (the slot keeps its identity and obligation, every old alias is invalid, a
  use of one is refused) hold for the helper's call.
* `the_helper_keeps_the_slot_and_its_obligation`: the corollary.
* `a_path_without_a_forward_is_the_failure_arm`: a path of the helper that
  forwards nothing (a branch not taken) is the declared clause's failure arm.
* `a_null_slot_moves_nothing_through_a_nullable_summary`: under a nullable
  summary each forwarded clause takes a NULL slot as nothing.
* `summary_vectors_hold`: the table shared with Rust.

## What this is not

That the gateway reads every mention of the formal, that a whole actual at a
slot-moving position hands the callee exactly the caller's slot, that the W4
gate validates the rest of the body, and the correspondence with the compiled
Rust, are review premises (trust boundary 28), pinned by the shared vectors and
`crates/qcore-c-gateway/tests/slot_move_interior_borrow/slot_move_summary.rs`.
-/

namespace QCore.SlotMoveSummary

open QCore.SlotMove

inductive Mention where
  | forward (nullable : Bool)
  | other
  deriving DecidableEq, Repr

/-- Every mention forwards; the conjunction of their nullability. -/
def allForward : List Mention → Option Bool
  | [] => some true
  | .forward h :: ms => (allForward ms).map (h && ·)
  | .other :: _ => none

/-- `slot_move_summary::forwarded`: a mention, and every mention forwards. -/
def forwarded (ms : List Mention) : Option Bool :=
  if ms.isEmpty then none else allForward ms

inductive Publication where
  | ordinary
  | nothing
  | slotMove (moves : List (Nat × Bool))
  deriving DecidableEq, Repr

/-- The passed-through formals from index `i` on, with their nullability. -/
def movesFrom : Nat → List (List Mention) → List (Nat × Bool)
  | _, [] => []
  | i, ms :: rest =>
      match forwarded ms with
      | some n => (i, n) :: movesFrom (i + 1) rest
      | none => movesFrom (i + 1) rest

/-- `slot_move_summary::decide`. -/
def decide (formals : List (List Mention)) (recursive validated : Bool) : Publication :=
  match movesFrom 0 formals with
  | [] => .ordinary
  | moves => if recursive || !validated then .nothing else .slotMove moves

theorem allForward_some {ms : List Mention} {n : Bool} (h : allForward ms = some n) :
    (∀ m ∈ ms, ∃ k, m = .forward k) ∧ (n = true ↔ ∀ m ∈ ms, m = .forward true) := by
  induction ms generalizing n with
  | nil => simp [allForward] at h; subst h; simp
  | cons m ms ih =>
      cases m with
      | other => simp [allForward] at h
      | forward k =>
          simp only [allForward, Option.map_eq_some_iff] at h
          obtain ⟨n', hn', rfl⟩ := h
          obtain ⟨hall, hiff⟩ := ih hn'
          refine ⟨?_, ?_⟩
          · intro x hx
            simp only [List.mem_cons] at hx
            rcases hx with rfl | hx
            · exact ⟨k, rfl⟩
            · exact hall x hx
          · cases k <;> simp [hiff]

/-- **A summary needs a mention, and every mention forwarded.** -/
theorem a_summary_needs_every_mention_forwarded {ms : List Mention} {n : Bool}
    (h : forwarded ms = some n) : ms ≠ [] ∧ ∀ m ∈ ms, ∃ k, m = .forward k := by
  unfold forwarded at h
  cases ms with
  | nil => simp at h
  | cons m ms =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte] at h
      exact ⟨List.cons_ne_nil _ _, (allForward_some h).1⟩

/-- **A nullable summary needs every forwarded clause nullable.** -/
theorem a_nullable_summary_needs_every_forward_nullable {ms : List Mention}
    (h : forwarded ms = some true) : ∀ m ∈ ms, m = .forward true := by
  unfold forwarded at h
  cases ms with
  | nil => simp at h
  | cons m ms =>
      simp only [List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte] at h
      exact (allForward_some h).2.mp rfl

/-- **Only a validated, non-recursive body publishes a move.** -/
theorem a_published_move_needs_a_validated_nonrecursive_body
    (formals : List (List Mention)) (r v : Bool) (moves : List (Nat × Bool))
    (h : decide formals r v = .slotMove moves) : r = false ∧ v = true := by
  unfold decide at h
  split at h
  · simp at h
  · cases r <;> cases v <;> simp_all

/-- **No passed-through formal: the ordinary routes, unchanged.** -/
theorem no_passed_through_formal_is_ordinary (formals : List (List Mention)) (r v : Bool)
    (h : movesFrom 0 formals = []) : decide formals r v = .ordinary := by
  simp [decide, h]

/-- The aliases filtered out stay out. -/
theorem filter_alias_idem (b : List (Nat × Nat)) (slot s : Nat) :
    (b.filter fun p => !isAlias slot s p).filter (fun p => !isAlias slot s p) =
      b.filter fun p => !isAlias slot s p := by
  rw [List.filter_filter]
  congr 1
  funext p
  simp

/-- No alias is left after a move. -/
theorem filter_alias_none (b : List (Nat × Nat)) (slot s : Nat) :
    (b.filter fun p => !isAlias slot s p).filter (isAlias slot s) = [] := by
  rw [List.filter_filter]
  apply List.filter_eq_nil_iff.mpr
  intro p _
  simp

/-- **Two moves of one slot are one move**, failed only if both failed. -/
theorem two_moves_are_one (st : State) (slot : Nat) (b c : Bool) :
    step (step st (.move slot b)) (.move slot c) = step st (.move slot (b && c)) := by
  cases hl : lookup st.bound slot with
  | none =>
      simp [step, hl]
  | some s =>
      cases b with
      | true =>
          have h1 : step st (.move slot true) = st := the_failure_arm_keeps_the_original st slot s hl
          simp [h1]
      | false =>
          have hk : lookup (st.bound.filter fun p => !isAlias slot s p) slot = some s :=
            (lookup_filter_keeps_slot st.bound slot s).trans hl
          cases c with
          | true =>
              rw [Bool.false_and, step_move st slot s hl]
              exact the_failure_arm_keeps_the_original _ slot s hk
          | false =>
              rw [Bool.false_and, step_move st slot s hl, step_move _ slot s hk]
              simp only [filter_alias_idem, filter_alias_none, List.map_nil, List.nil_append]

/-- **The forwarded calls have the declared clause's effect**: on every state
and every failure pattern of a non-empty sequence of forwarded calls, the
sequence is the one declared move, failed exactly when every call failed. -/
theorem the_summary_agrees_with_the_declared_clause (st : State) (slot : Nat)
    (outs : List Bool) (hne : outs ≠ []) :
    run st (outs.map fun failed => .move slot failed) =
      step st (.move slot (outs.all id)) := by
  induction outs generalizing st with
  | nil => exact absurd rfl hne
  | cons b rest ih =>
      cases rest with
      | nil => simp [run]
      | cons c rest' =>
          have ih' := ih (step st (.move slot b)) (List.cons_ne_nil _ _)
          show run (step st (.move slot b)) ((c :: rest').map fun failed => .move slot failed) = _
          rw [ih', two_moves_are_one]
          simp [List.all_cons]

/-- **A path of the helper that forwards nothing is the declared clause's
failure arm**: on a bound slot, no forwarded call leaves the state as the
failed move does, so the summary also covers a helper's path that moves
nothing (a forward under a branch not taken). -/
theorem a_path_without_a_forward_is_the_failure_arm (st : State) (slot s : Nat)
    (h : lookup st.bound slot = some s) :
    run st (([] : List Bool).map fun failed => .move slot failed) = step st (.move slot true) := by
  rw [the_failure_arm_keeps_the_original st slot s h]
  rfl

/-- **The helper's call keeps the slot's identity and its obligation.** -/
theorem the_helper_keeps_the_slot_and_its_obligation (st : State) (slot s : Nat)
    (h : lookup st.bound slot = some s) (outs : List Bool) (hne : outs ≠ []) :
    lookup (run st (outs.map fun failed => .move slot failed)).bound slot = some s ∧
      (run st (outs.map fun failed => .move slot failed)).live = st.live := by
  rw [the_summary_agrees_with_the_declared_clause st slot outs hne]
  exact the_slot_keeps_its_identity_and_its_obligation st slot s h _

/-- **Under a nullable summary, each forwarded clause takes a NULL slot as
nothing**; under a nonnull one the caller's table refuses it. -/
theorem a_null_slot_moves_nothing_through_a_nullable_summary {ms : List Mention}
    (h : forwarded ms = some true) :
    ∀ m ∈ ms, ∃ k, m = .forward k ∧ decideSlot .definitelyNull k = .nothing := by
  intro m hm
  exact ⟨true, a_nullable_summary_needs_every_forward_nullable h m hm, rfl⟩

theorem a_null_slot_under_a_nonnull_summary_is_refused :
    decideSlot .definitelyNull false = .refuse := rfl

/-! ## Shared vectors -/

/-- `SUMMARY_VECTORS` of `slot_move_summary.rs`, row by row (`"n"` a
nullable forward, `"f"` a nonnull one, `"o"` another mention). -/
def summaryVectors : List (List (List Mention) × Bool × Bool × Publication) := [
  ([[.forward true, .forward true]], false, true, .slotMove [(0, true)]),
  ([[.forward true, .forward false]], false, true, .slotMove [(0, false)]),
  ([[], [.forward true]], false, true, .slotMove [(1, true)]),
  ([[.forward true], [.forward false]], false, true, .slotMove [(0, true), (1, false)]),
  ([[.forward true, .other]], false, true, .ordinary),
  ([[.other]], false, true, .ordinary),
  ([[]], false, true, .ordinary),
  ([[.forward true]], false, false, .nothing),
  ([[.forward true]], true, true, .nothing),
  ([[.forward true], [.other]], false, true, .slotMove [(0, true)]),
  ([[.forward true], [.other]], false, false, .nothing),
  ([[.other], [.other]], true, false, .ordinary)
]

theorem summary_vectors_hold :
    summaryVectors.all (fun (f, r, v, p) => decide f r v == p) = true := by
  decide

/-- `AGREEMENT_VECTORS`: a path before the helper's call and the forwarded
calls' failure pattern, on slot `0`. -/
def agreementVectors : List (List Event × List Bool) := [
  ([.bind 0 1, .bind 1 1], [false, false]),
  ([.bind 0 1, .bind 1 1], [true, true]),
  ([.bind 0 1, .bind 1 1], [true, false]),
  ([.bind 0 1, .bind 1 1, .bind 2 2], [false, true, false]),
  ([.bind 1 1], [false, false]),
  ([.bind 0 1, .bind 1 1], [false])
]

theorem agreement_vectors_hold :
    agreementVectors.all (fun (path, outs) =>
      run State.empty (path ++ outs.map fun failed => .move 0 failed) ==
        run State.empty (path ++ [.move 0 (outs.all id)])) = true := by
  decide

end QCore.SlotMoveSummary

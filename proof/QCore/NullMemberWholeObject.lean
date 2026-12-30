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

import QCore.NullTriage
import QCore.NullMemberScope

/-!
# Whole-object writes of a declared member (card FQ-64, gateway rule 14t amended)

Follow-up NULL-MEMBER-WHOLE-OBJECT-WRITES. Rule 14x already examined a
stable member's whole-object writes (a struct assignment of a `struct TAG`
lvalue, a `memset`/`memcpy`/`memmove`/`bzero` whose destination, casts
stripped, is typed `struct TAG *`) as stores never proved. Rule 14t's
declared members did not record them: a struct copy or fill of an existing
object was covered only by their `construction` premise. This module models
the run fold's count of one recorded store,
`crates/qcore-audit/src/null_member_scope_fold.rs` (`store_counts`), for
both clauses, and proves:

* **A whole-object write is never kept** (`a_whole_object_write_fails`),
  whatever the stored value's check class: the walk cannot see what the
  write put in the member.
* **It withdraws the declaration** (`a_whole_object_write_withdraws_a_member`,
  `..._a_stable_member`), through `QCore.NullTriage.memberStanding` and
  `QCore.NullMemberScope.stableStanding`, so a row resting on it is never
  `Safe` (`QCore.NullTriage.a_withdrawn_dependency_is_never_safe`).
* **Why**: a whole-object write is an unproved store of the member trace
  model (`asEvent`), and one unproved store may make a later read see NULL
  (`a_whole_object_write_can_null_the_member`); conversely a trace whose
  recorded stores are all kept satisfies the member invariant
  (`kept_stores_give_the_invariant`).
* **Recording more never restores** (`more_stores_never_unwithdraw`): the
  count of failed stores only grows, so the fold stays fail-closed.
* **Only the stable clause exempts an initializer list**
  (`a_stable_initializer_is_not_examined`,
  `a_member_initializer_is_examined`): rule 14t keeps checking initializer
  lists, as before.

## What this is not

A model of C or of Clang's AST. That the walk records every attributable
whole-object write, and that a write through an untyped pointer (sized in
`untyped_whole_object_writes`, deciding nothing) or into an enclosing object
stays a premise (`construction`, `whole-object`), are review premises (trust
boundary 28), pinned by
`crates/qcore-c-gateway/tests/null_member_whole_object.rs`. The vectors of
`crates/qcore-audit/tests/vectors/null_member_whole_object.vectors.json` bind
`count` to `store_counts`.
-/

namespace QCore.NullMemberWholeObject

/-- Which declaration's stores: rule 14t's (`member_stores`) or rule 14x's
(`stable_stores`). -/
inductive Clause where
  | member | stable
  deriving DecidableEq, Repr

/-- The store's kind as the walk records it. -/
inductive Kind where
  | assignment | initializer | wholeObject
  deriving DecidableEq, Repr

/-- The stored value's check class. -/
inductive Outcome where
  | proved | moved | excluded | candidate | violation
  deriving DecidableEq, Repr

/-- How the fold counts one store. -/
inductive Count where
  | notExamined | kept | failed
  deriving DecidableEq, Repr

def discharged : Outcome → Bool
  | .proved | .moved | .excluded => true
  | _ => false

/-- `null_member_scope_fold::store_counts`. -/
def count (c : Clause) (k : Kind) (o : Outcome) (relied : Bool) : Count :=
  if c = .stable ∧ k = .initializer then .notExamined
  else if k = .wholeObject ∨ !discharged o ∨ relied then .failed
  else .kept

/-! ## A whole-object write -/

theorem a_whole_object_write_fails (c : Clause) (o : Outcome) (r : Bool) :
    count c .wholeObject o r = .failed := by
  cases c <;> simp [count]

theorem a_whole_object_write_is_never_kept (c : Clause) (o : Outcome) (r : Bool) :
    count c .wholeObject o r ≠ .kept := by
  rw [a_whole_object_write_fails]; decide

/-- Every store of a declared member is examined (rule 14t). -/
theorem a_member_store_is_examined (k : Kind) (o : Outcome) (r : Bool) :
    count .member k o r ≠ .notExamined := by
  cases k <;> cases o <;> cases r <;> decide

theorem a_member_initializer_is_examined (o : Outcome) (r : Bool) :
    count .member .initializer o r ≠ .notExamined :=
  a_member_store_is_examined .initializer o r

theorem a_stable_initializer_is_not_examined (o : Outcome) (r : Bool) :
    count .stable .initializer o r = .notExamined := by
  simp [count]

/-- A kept store is an examined, discharged store of a kind the walk can
see, resting on no withdrawn declaration. -/
theorem a_kept_store_is_discharged (c : Clause) (k : Kind) (o : Outcome) (r : Bool)
    (h : count c k o r = .kept) : k ≠ .wholeObject ∧ discharged o = true ∧ r = false := by
  unfold count at h
  split at h
  · cases h
  · split at h
    · cases h
    · rename_i h2
      simp only [not_or, Bool.not_eq_true', Bool.not_eq_false] at h2
      refine ⟨h2.1, ?_, ?_⟩
      · cases ho : discharged o <;> simp_all
      · cases hr : r <;> simp_all

/-! ## Standing -/

/-- The failed stores of a list of recorded stores. -/
def failedCount (c : Clause) : List (Kind × Outcome × Bool) → Nat
  | [] => 0
  | (k, o, r) :: rest =>
      (if count c k o r = .failed then 1 else 0) + failedCount c rest

theorem failed_count_pos_of_whole_object (c : Clause) (stores : List (Kind × Outcome × Bool))
    (o : Outcome) (r : Bool) (h : (Kind.wholeObject, o, r) ∈ stores) :
    failedCount c stores > 0 := by
  induction stores with
  | nil => cases h
  | cons s rest ih =>
      rcases List.mem_cons.mp h with h | h
      · subst h; simp only [failedCount, a_whole_object_write_fails, ite_true]; omega
      · have := ih h; simp only [failedCount]; omega

/-- **A whole-object write withdraws a declared member** (rule 14t). -/
theorem a_whole_object_write_withdraws_a_member (stores : List (Kind × Outcome × Bool))
    (o : Outcome) (r : Bool) (h : (Kind.wholeObject, o, r) ∈ stores) (examined : Nat) :
    QCore.NullTriage.memberStanding examined (failedCount .member stores) = "withdrawn" :=
  QCore.NullTriage.a_failed_store_withdraws examined _
    (failed_count_pos_of_whole_object .member stores o r h)

/-- **And a stable member** (rule 14x, unchanged). -/
theorem a_whole_object_write_withdraws_a_stable_member (stores : List (Kind × Outcome × Bool))
    (o : Outcome) (r : Bool) (h : (Kind.wholeObject, o, r) ∈ stores) (examined : Nat) :
    QCore.NullMemberScope.stableStanding examined (failedCount .stable stores) = "withdrawn" :=
  QCore.NullMemberScope.a_failed_store_withdraws_it examined _
    (failed_count_pos_of_whole_object .stable stores o r h)

/-- **Recording more stores never restores a withdrawn declaration.** -/
theorem more_stores_never_unwithdraw (c : Clause) (stores more : List (Kind × Outcome × Bool)) :
    failedCount c stores ≤ failedCount c (stores ++ more) := by
  induction stores with
  | nil => simp [failedCount]
  | cons s rest ih =>
      obtain ⟨k, o, r⟩ := s
      simp only [List.cons_append, failedCount]
      omega

/-! ## Why: the member trace model -/

/-- A recorded store of the member as an event of `QCore.NullTriage`'s trace
model: proved exactly when the fold keeps it. -/
def asEvent (k : Kind) (o : Outcome) (r : Bool) : QCore.NullTriage.Ev :=
  .store (count .member k o r == .kept)

theorem a_whole_object_write_is_an_unproved_store (o : Outcome) (r : Bool) :
    asEvent .wholeObject o r = .store false := by
  simp [asEvent, a_whole_object_write_fails]

/-- **A whole-object write can make the member NULL**: after one, a read of
the member may see NULL, so the store check cannot keep it. -/
theorem a_whole_object_write_can_null_the_member (o : Outcome) (r : Bool) :
    ¬ QCore.NullTriage.readsSeeNonNull false (fun _ => true)
        [asEvent .wholeObject o r, .read] := by
  rw [a_whole_object_write_is_an_unproved_store]
  simp [QCore.NullTriage.readsSeeNonNull]

/-- The events of a list of recorded stores. -/
def events : List (Kind × Outcome × Bool) → List QCore.NullTriage.Ev
  | [] => []
  | (k, o, r) :: rest => asEvent k o r :: events rest

theorem kept_events_are_proved (stores : List (Kind × Outcome × Bool))
    (h : failedCount .member stores = 0) :
    QCore.NullTriage.everyStoreProved (events stores) = true := by
  induction stores with
  | nil => rfl
  | cons s rest ih =>
      obtain ⟨k, o, r⟩ := s
      simp only [failedCount] at h
      have hk : count .member k o r ≠ .failed := by
        intro hf; simp [hf] at h
      have hr : failedCount .member rest = 0 := by omega
      have hkept : count .member k o r = .kept := by
        cases hc : count .member k o r with
        | notExamined => exact absurd hc (a_member_store_is_examined k o r)
        | kept => rfl
        | failed => exact absurd hc hk
      simp [events, asEvent, hkept, QCore.NullTriage.everyStoreProved, ih hr]

/-- **Kept stores give the invariant**: when no recorded store of a declared
member fails (so no whole-object write was recorded), every read along the
trace of those stores, interleaved with reads, sees the member non-null under
the construction premise. -/
theorem kept_stores_give_the_invariant (stores : List (Kind × Outcome × Bool))
    (h : failedCount .member stores = 0) (oracle : Nat → Bool) :
    QCore.NullTriage.readsSeeNonNull false oracle (events stores) :=
  QCore.NullTriage.member_invariant_holds _ oracle (kept_events_are_proved stores h)

/-! ## Enclosing records (card NULL-MEMBER-ENCLOSING-OBJECT-WRITES) -/

/-- Direct by-value containment: `outer` is a complete record in `layout`
one of whose by-value (or array-of-value) fields has record tag `inner`. -/
def DirectField (layout : Nat → Option (List Nat)) (outer inner : Nat) : Prop :=
  ∃ fields, layout outer = some fields ∧ inner ∈ fields

/-- Reflexive-transitive by-value containment (`outer` is `inner` or holds
`inner` by value directly or transitively, including through arrays, unions
and anonymous nested records). -/
inductive Encloses (layout : Nat → Option (List Nat)) : Nat → Nat → Prop where
  | refl (t : Nat) : Encloses layout t t
  | step {a b c : Nat} : DirectField layout a b → Encloses layout b c → Encloses layout a c

theorem encloses_trans (layout : Nat → Option (List Nat)) {a b c : Nat}
    (hab : Encloses layout a b) (hbc : Encloses layout b c) :
    Encloses layout a c := by
  induction hab with
  | refl _ => exact hbc
  | step h _ ih => exact Encloses.step h (ih hbc)

/-- Bounded transitive traversal of the by-value record layout, matching the
walk's `enclosed_records` closure. -/
def enclosedTags (layout : Nat → Option (List Nat)) : Nat → Nat → List Nat
  | 0, root => [root]
  | fuel + 1, root =>
      match layout root with
      | none => [root]
      | some fields => root :: fields.flatMap (enclosedTags layout fuel)

/-- Whether any record reached from `root` within `fuel` steps has an
unreadable (absent/incomplete) layout (fail-closed). -/
def layoutUnreadable (layout : Nat → Option (List Nat)) : Nat → Nat → Bool
  | 0, root => (layout root).isNone
  | fuel + 1, root =>
      match layout root with
      | none => true
      | some fields => fields.any (layoutUnreadable layout fuel)

/-- Every tag returned by `enclosedTags` is reflexively-transitively enclosed
by `root`. -/
theorem encloses_of_mem_enclosedTags (layout : Nat → Option (List Nat))
    (fuel root target : Nat) (h : target ∈ enclosedTags layout fuel root) :
    Encloses layout root target := by
  induction fuel generalizing root with
  | zero =>
      simp [enclosedTags] at h
      subst h
      exact Encloses.refl _
  | succ fuel ih =>
      unfold enclosedTags at h
      cases hlay : layout root with
      | none =>
          rw [hlay] at h
          simp at h
          subst h
          exact Encloses.refl _
      | some fields =>
          rw [hlay] at h
          rcases List.mem_cons.mp h with rfl | hmem
          · exact Encloses.refl _
          · rcases List.mem_flatMap.mp hmem with ⟨mid, hmid, htarget⟩
            exact Encloses.step ⟨fields, hlay, hmid⟩ (ih mid htarget)

/-- Step-bounded by-value containment (`outer` reaches `inner` in `n` steps). -/
inductive EnclosesN (layout : Nat → Option (List Nat)) : Nat → Nat → Nat → Prop where
  | zero (t : Nat) : EnclosesN layout 0 t t
  | succ {n a b c : Nat} : DirectField layout a b → EnclosesN layout n b c →
      EnclosesN layout (n + 1) a c

theorem encloses_of_enclosesN (layout : Nat → Option (List Nat)) {n a b : Nat}
    (h : EnclosesN layout n a b) : Encloses layout a b := by
  induction h with
  | zero _ => exact Encloses.refl _
  | succ hd _ ih => exact Encloses.step hd ih

theorem mem_enclosedTags_of_enclosesN (layout : Nat → Option (List Nat))
    {n fuel a b : Nat} (h : EnclosesN layout n a b) (hle : n ≤ fuel) :
    b ∈ enclosedTags layout fuel a := by
  induction h generalizing fuel with
  | zero t =>
      cases fuel with
      | zero => simp [enclosedTags]
      | succ _ =>
          unfold enclosedTags
          cases layout t <;> simp
  | succ hd _ ih =>
      cases fuel with
      | zero => omega
      | succ f =>
          rcases hd with ⟨fields, hlay, hmem⟩
          unfold enclosedTags
          rw [hlay]
          apply List.mem_cons_of_mem
          exact List.mem_flatMap.mpr ⟨_, hmem, ih (by omega)⟩

/-- Fail-closed: an incomplete/unreadable record layout (`layout t = none`) is
always flagged `layoutUnreadable = true`, so it is never silently dropped as
disjoint. -/
theorem unreadable_layout_is_flagged (layout : Nat → Option (List Nat))
    (fuel t : Nat) (h : layout t = none) :
    layoutUnreadable layout fuel t = true := by
  cases fuel with
  | zero => simp [layoutUnreadable, h]
  | succ _ => simp [layoutUnreadable, h]

/-- Fail-closed propagation: if `outer` encloses an unreadable record `u`
within `fuel` steps, `layoutUnreadable layout fuel outer = true`. -/
theorem unreadable_enclosed_propagates (layout : Nat → Option (List Nat))
    {n fuel outer u : Nat} (h : EnclosesN layout n outer u) (hle : n ≤ fuel)
    (hu : layout u = none) :
    layoutUnreadable layout fuel outer = true := by
  induction h generalizing fuel with
  | zero t => exact unreadable_layout_is_flagged layout fuel t hu
  | succ hd _ ih =>
      cases fuel with
      | zero => omega
      | succ f =>
          rcases hd with ⟨fields, hlay, hmem⟩
          unfold layoutUnreadable
          rw [hlay]
          exact List.any_eq_true.mpr ⟨_, hmem, ih (by omega) hu⟩

/-- Whole-object stores attributed to `target` from a write targeting `outer`
under `layout` (one `Kind.wholeObject` store when `target` is enclosed by
`outer`). -/
def attributedStores (layout : Nat → Option (List Nat)) (fuel outer target : Nat)
    (o : Outcome) (r : Bool) : List (Kind × Outcome × Bool) :=
  if target ∈ enclosedTags layout fuel outer then [(Kind.wholeObject, o, r)] else []

/-- **A whole-object write of an enclosing record withdraws an enclosed
declared member** (rule 14t). -/
theorem enclosing_write_withdraws_member (layout : Nat → Option (List Nat))
    {n fuel outer inner : Nat} (h : EnclosesN layout n outer inner) (hle : n ≤ fuel)
    (o : Outcome) (r : Bool) (existing : List (Kind × Outcome × Bool)) (examined : Nat) :
    QCore.NullTriage.memberStanding examined
      (failedCount .member (existing ++ attributedStores layout fuel outer inner o r)) =
      "withdrawn" := by
  have hmem : inner ∈ enclosedTags layout fuel outer :=
    mem_enclosedTags_of_enclosesN layout h hle
  have hstore : (Kind.wholeObject, o, r) ∈
      existing ++ attributedStores layout fuel outer inner o r := by
    simp [attributedStores, hmem]
  exact a_whole_object_write_withdraws_a_member _ o r hstore examined

/-- **And withdraws an enclosed stable member** (rule 14x). -/
theorem enclosing_write_withdraws_stable_member (layout : Nat → Option (List Nat))
    {n fuel outer inner : Nat} (h : EnclosesN layout n outer inner) (hle : n ≤ fuel)
    (o : Outcome) (r : Bool) (existing : List (Kind × Outcome × Bool)) (examined : Nat) :
    QCore.NullMemberScope.stableStanding examined
      (failedCount .stable (existing ++ attributedStores layout fuel outer inner o r)) =
      "withdrawn" := by
  have hmem : inner ∈ enclosedTags layout fuel outer :=
    mem_enclosedTags_of_enclosesN layout h hle
  have hstore : (Kind.wholeObject, o, r) ∈
      existing ++ attributedStores layout fuel outer inner o r := by
    simp [attributedStores, hmem]
  exact a_whole_object_write_withdraws_a_stable_member _ o r hstore examined

end QCore.NullMemberWholeObject

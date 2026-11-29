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
# The forget at an `ElementsReleased` clause is monotone over the fixed point (card FORGET-PUBLISHED-STALE-MARK)

The abstract rule implemented by
`crates/qcore-c-gateway/src/legacy_forget_published.rs`, gateway rule 43 (4)
amended, with rule 84's replay cut.

Rule 43's `forget_published` withdraws, at a call applying an
`ElementsReleased` clause, every object the caller published. It read the
published set, which joins by intersection, while the marks it adds join by
union, so a larger incoming state could withdraw less. The work list seeds a
node's incoming state from its first edge alone and accumulates every output
into the successor, so when the publishing arm reached the drain first an
iterate's mark stayed after the join had dropped the publication: the
settled state read the schedule.

The model is per identity: `must` (published on every arriving path), `may`
(published on some) and `mark` (marked unresolved on some). The forget now
marks every may-published identity.

## What is proved

* **Monotone**: the new forget is monotone in its incoming state, on states
  that keep the invariant (`forget_is_monotone`); the base forget is not
  (`the_base_forget_is_not_monotone`).
* **Schedule independence**: the work list's accumulated output at the drain
  is the forget of the join, in either arrival order
  (`settle_is_the_forget_of_the_join`, `settle_is_order_independent`); the
  base read the order (`the_base_read_the_schedule`).
* **Sound and only stronger**: every may-published identity is marked
  (`every_may_published_identity_is_marked`); every base mark is kept
  (`the_base_marks_are_kept`); on a single path nothing changes
  (`a_single_path_is_unchanged`). The invariant `must → may` holds on paths and
  is kept by the join and the forget.
* **The replay cut**: rule 84's restricted replay for an identity drops every
  path that may-published it; over the paths it keeps the forget adds no mark
  (`the_cut_replay_adds_no_mark`), and the cut only removes paths
  (`the_cut_only_removes_paths`). The `JOINED` fixture's open arm is
  unmarked in the cut replay in both orders
  (`joined_open_arm_is_unmarked_in_both_orders`).
* **The table**: `vectors` is the table the Rust `VECTORS` reads
  (`vectors_hold`).

## What this is not

A proof that the Rust maintains `published_may` at every transfer that
changes `published` (trust boundary 28, pinned by
`crates/qcore-c-gateway/tests/unit/legacy_forget_published.rs` and the
fixtures in `crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_published.rs`),
nor of premise P-LERI-CALLER-PUBLISHED (the call releases only objects the
caller published), nor a claim about any upstream library.
-/

namespace QCore.ForgetPublishedJoin

/-- One identity's facts at a program point. -/
structure St where
  must : Bool
  may : Bool
  mark : Bool
deriving DecidableEq, Repr

/-- The join: `published` by intersection, `published_may` and the marks by
union. -/
def join (a b : St) : St := ⟨a.must && b.must, a.may || b.may, a.mark || b.mark⟩

/-- The join's order: fewer must-publications, more may-publications, more
marks. -/
def le (a b : St) : Bool := (!b.must || a.must) && (!a.may || b.may) && (!a.mark || b.mark)

/-- The base forget: the published set alone. -/
def forgetBase (s : St) : St := ⟨false, false, s.mark || s.must⟩

/-- The forget now (`forgettable`, then `forget` in the Rust): every
may-published identity. -/
def forget (s : St) : St := ⟨false, false, s.mark || s.may || s.must⟩

/-- One path's state: published or not, marked or not. -/
def path (published marked : Bool) : St := ⟨published, published, marked⟩

/-- The invariant: a must-published identity is may-published. -/
def inv (s : St) : Bool := !s.must || s.may

/-- The work list at the drain: the first arrival `a` alone, then the join;
both outputs accumulate into the successor. -/
def settle (f : St → St) (a b : St) : St := join (f a) (f (join a b))

theorem inv_path (p m : Bool) : inv (path p m) = true := by
  cases p <;> rfl

theorem inv_join (a b : St) (ha : inv a = true) (hb : inv b = true) :
    inv (join a b) = true := by
  revert ha hb
  rcases a with ⟨_ | _, _ | _, _ | _⟩ <;> rcases b with ⟨_ | _, _ | _, _ | _⟩ <;> decide

theorem inv_forget (s : St) : inv (forget s) = true := rfl

theorem forget_is_monotone (a b : St) (ha : inv a = true) (hb : inv b = true)
    (h : le a b = true) : le (forget a) (forget b) = true := by
  revert ha hb h
  rcases a with ⟨_ | _, _ | _, _ | _⟩ <;> rcases b with ⟨_ | _, _ | _, _ | _⟩ <;> decide

/-- The base forget withdrew less from a larger state: one more arriving
path that had not published the identity. -/
theorem the_base_forget_is_not_monotone :
    le (path true false) (join (path true false) (path false false)) = true ∧
      le (forgetBase (path true false))
        (forgetBase (join (path true false) (path false false))) = false := by
  decide

theorem settle_is_the_forget_of_the_join (a b : St) (ha : inv a = true) (hb : inv b = true) :
    settle forget a b = forget (join a b) := by
  revert ha hb
  rcases a with ⟨_ | _, _ | _, _ | _⟩ <;> rcases b with ⟨_ | _, _ | _, _ | _⟩ <;> decide

theorem settle_is_order_independent (a b : St) (ha : inv a = true) (hb : inv b = true) :
    settle forget a b = settle forget b a := by
  rw [settle_is_the_forget_of_the_join a b ha hb, settle_is_the_forget_of_the_join b a hb ha]
  rcases a with ⟨_ | _, _ | _, _ | _⟩ <;> rcases b with ⟨_ | _, _ | _, _ | _⟩ <;> rfl

/-- **The hazard, reproduced** (the `JOINED` fixture): the published arm
first leaves a stale mark, the unpublished arm first none. -/
theorem the_base_read_the_schedule :
    (settle forgetBase (path true false) (path false false)).mark = true ∧
      (settle forgetBase (path false false) (path true false)).mark = false := by
  decide

theorem every_may_published_identity_is_marked (s : St) (h : s.may = true) :
    (forget s).mark = true := by
  simp [forget, h]

theorem the_base_marks_are_kept (s : St) (h : (forgetBase s).mark = true) :
    (forget s).mark = true := by
  revert h
  rcases s with ⟨_ | _, _ | _, _ | _⟩ <;> decide

theorem a_single_path_is_unchanged (p m : Bool) : forget (path p m) = forgetBase (path p m) := by
  cases p <;> cases m <;> rfl

/-- The identity of the join (no arriving path). -/
def bottom : St := ⟨true, false, false⟩

/-- The join of a list of paths. -/
def joinAll (paths : List St) : St := paths.foldl join bottom

/-- Rule 84's replay cut (`cuts` in the Rust): the paths kept are those that
did not may-publish the identity. -/
def cut (paths : List St) : List St := paths.filter (fun p => !p.may)

theorem foldl_may_false (ps : List St) (h : ∀ p ∈ ps, p.may = false) :
    ∀ acc : St, acc.may = false → (ps.foldl join acc).may = false := by
  induction ps with
  | nil => intro acc hacc; simpa using hacc
  | cons q qs ih =>
    intro acc hacc
    exact ih (fun p hp => h p (List.mem_cons_of_mem q hp)) _
      (by simp [join, hacc, h q (List.mem_cons_self ..)])

theorem foldl_must_false (ps : List St) :
    ∀ acc : St, acc.must = false → (ps.foldl join acc).must = false := by
  induction ps with
  | nil => intro acc hacc; simpa using hacc
  | cons q qs ih =>
    intro acc hacc
    exact ih _ (by simp [join, hacc])

/-- Over the paths the cut keeps (at least one), the forget adds no mark. -/
theorem the_cut_replay_adds_no_mark (paths : List St) (hinv : ∀ p ∈ paths, inv p = true)
    (ne : cut paths ≠ []) :
    (forget (joinAll (cut paths))).mark = (joinAll (cut paths)).mark := by
  have hmay : ∀ p ∈ cut paths, p.may = false := fun p hp => by
    simpa using (List.mem_filter.mp hp).2
  match hk : cut paths, ne with
  | q :: qs, _ =>
    have hq : q.may = false := hmay q (by rw [hk]; exact List.mem_cons_self ..)
    have hqs : ∀ p ∈ qs, p.may = false := fun p hp =>
      hmay p (by rw [hk]; exact List.mem_cons_of_mem q hp)
    have hqc : q ∈ cut paths := by rw [hk]; exact List.mem_cons_self ..
    have hqinv : inv q = true := hinv q (List.mem_filter.mp hqc).1
    have hqm : q.must = false := by
      revert hqinv hq; rcases q with ⟨_ | _, _ | _, _ | _⟩ <;> decide
    have hmay' : (qs.foldl join (join bottom q)).may = false :=
      foldl_may_false qs hqs _ (by simp [join, bottom, hq])
    have hmust' : (qs.foldl join (join bottom q)).must = false :=
      foldl_must_false qs _ (by simp [join, bottom, hqm])
    simp [joinAll, List.foldl, forget, hmay', hmust']

theorem the_cut_only_removes_paths (paths : List St) : (cut paths).Sublist paths :=
  List.filter_sublist ..

/-- The `JOINED` fixture in the cut replay: the published arm is cut, the
open arm reaches the drain unmarked, in both orders. -/
theorem joined_open_arm_is_unmarked_in_both_orders :
    (forget (joinAll (cut [path true false, path false false]))).mark = false ∧
      (forget (joinAll (cut [path false false, path true false]))).mark = false := by
  decide

/-- `(first arm publishes, second arm publishes, base mark with the first
arm first, base mark with the second arm first, mark now)`; the Rust
`VECTORS` is read from this table by `tests/unit/legacy_forget_published.rs`. -/
def vectors : List (Bool × Bool × Bool × Bool × Bool) := [
  (false, false, false, false, false),
  (true, false, true, false, true),
  (false, true, false, true, true),
  (true, true, true, true, true)
]

theorem vectors_hold :
    vectors.all (fun r =>
      let a := path r.1 false
      let b := path r.2.1 false
      (settle forgetBase a b).mark == r.2.2.1 &&
        (settle forgetBase b a).mark == r.2.2.2.1 &&
        (settle forget a b).mark == r.2.2.2.2 &&
        (settle forget b a).mark == r.2.2.2.2) = true := by
  decide

end QCore.ForgetPublishedJoin

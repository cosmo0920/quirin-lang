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
# A borrowed use of an object rule 43's forget withdrew refuses (card FORGET-MARK-BORROWED-USE)

The abstract rule implemented by
`crates/qcore-c-gateway/src/legacy_forget_marked_use.rs`, gateway rule 43 (4)
amended.

At a call applying an `ElementsReleased` clause, rule 43's forget withdraws
every identity some arriving path published (`QCore.ForgetPublishedJoin`):
the call may have released it. The withdrawal marks the identity
unresolved. A `Borrowed` actual had no requirement a marked identity failed:
the borrow-liveness pass declines an identity under an unresolved effect, so
`drain(q); q_use(x);` with `x` published was `Safe`.

The model is per identity: `may` (published on some arriving path), `marked`
(some arriving path passed a clause that withdrew it; joined by union) and
`unresolved` (the unresolved mark). A use's leaf is the borrow-liveness
pass's (none for an unresolved identity) and, now, an `Unknown` refusal for a
marked identity. A function's verdict is the join of its leaves over
`Safe < Pending < Unknown < Unsafe`.

## What is proved

* **Never `Safe`**: a borrowed use of a marked identity makes the function's
  verdict non-`Safe`, whatever its other leaves
  (`a_forget_marked_use_is_never_safe`); the base accepted it
  (`the_base_accepted_the_use`).
* **Never an accusation**: the refusal is `Unknown`; it makes a function
  `Unsafe` only when another leaf already does
  (`the_refusal_never_accuses`).
* **The mark**: the forget marks every may-published identity
  (`the_forget_marks_every_may_published_identity`); the join keeps a mark
  from either side, so a loop's back edge carries it
  (`the_join_keeps_the_mark`); the refusal is monotone in the mark
  (`the_refusal_is_monotone`).
* **A fresh generation clears it**: a generation shift gives the current
  site the fresh acquisition's unmarked state and moves the mark to the
  earlier generation (`a_fresh_generation_clears_the_mark`,
  `the_shift_moves_the_mark`); an unpublished identity is never marked
  (`an_unpublished_identity_is_unmarked`).
* **The table**: `vectors` is the table the Rust reads
  (`tests/unit/legacy_forget_marked_use.rs`), one row per fixture shape
  (`vectors_hold`).

## What this is not

A proof that the Rust records the mark at every forget, moves it at every
generation shift and finds every borrowed actual (trust boundary 28, pinned
by `crates/qcore-c-gateway/tests/unit/legacy_forget_marked_use.rs` and
`crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_marked_use.rs`),
nor a claim that the clause's call released anything: the refusal states a
possible use after release, never a validated one.
-/

namespace QCore.ForgetMarkedUse

/-- The four-value verdict, ordered `Safe < Pending < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | provisionalUnsafe
deriving DecidableEq, Repr

/-- The verdict's rank in the order. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .provisionalUnsafe => 3

/-- The join of two verdicts: the higher. -/
def Verdict.join (a b : Verdict) : Verdict := if a.rank ≤ b.rank then b else a


theorem join_rank_left (a b : Verdict) : a.rank ≤ (Verdict.join a b).rank := by
  unfold Verdict.join; split <;> omega

theorem join_rank_right (a b : Verdict) : b.rank ≤ (Verdict.join a b).rank := by
  unfold Verdict.join; split <;> omega

/-- A function's verdict: the join of its leaves. -/
def fold : List Verdict → Verdict
  | [] => .safe
  | l :: ls => Verdict.join l (fold ls)

theorem fold_mem_rank (ls : List Verdict) (v : Verdict) (h : v ∈ ls) :
    v.rank ≤ (fold ls).rank := by
  induction ls with
  | nil => cases h
  | cons l ls ih =>
    rcases List.mem_cons.mp h with rfl | h
    · exact join_rank_left _ _
    · exact Nat.le_trans (ih h) (join_rank_right _ _)

/-- One identity's facts at a program point. -/
structure St where
  may : Bool
  marked : Bool
  unresolved : Bool
deriving DecidableEq, Repr

/-- The join: all three by union. -/
def join (a b : St) : St := ⟨a.may || b.may, a.marked || b.marked, a.unresolved || b.unresolved⟩

/-- A fresh acquisition: nothing published, marked or unresolved. -/
def fresh : St := ⟨false, false, false⟩

/-- A publication on this path. -/
def publish (s : St) : St := { s with may := true }

/-- The forget at a clause: every may-published identity is withdrawn,
marked unresolved and forget-marked. -/
def forget (s : St) : St := ⟨false, s.marked || s.may, s.unresolved || s.may⟩

/-- The borrow-liveness pass's leaf for a borrowed use of an escaped,
published object: it declines an unresolved identity, and an escaped one is
not `RELEASED`, so it has no leaf here. -/
def livenessLeaf (_ : St) : Option Verdict := none

/-- The refusal's leaf: `Unknown` for a marked identity. -/
def refusalLeaf (s : St) : Option Verdict := if s.marked then some .unknown else none

/-- The leaves of one borrowed use, at base and now. -/
def useLeavesBase (s : St) : List Verdict := (livenessLeaf s).toList

def useLeaves (s : St) : List Verdict := (livenessLeaf s).toList ++ (refusalLeaf s).toList

/-- **Never `Safe`**: whatever the function's other leaves. -/
theorem a_forget_marked_use_is_never_safe (s : St) (h : s.marked = true)
    (others : List Verdict) : fold (useLeaves s ++ others) ≠ .safe := by
  intro hs
  have hm : Verdict.unknown ∈ useLeaves s ++ others := by
    simp [useLeaves, refusalLeaf, livenessLeaf, h]
  have := fold_mem_rank _ _ hm
  rw [hs] at this
  simp [Verdict.rank] at this

/-- **The gap, reproduced** (`BOTH_ARMS_USE_AFTER`): published, drained,
used; the base use carried no leaf, so a function with no other leaf was
`Safe`. -/
theorem the_base_accepted_the_use :
    (forget (publish fresh)).marked = true ∧
      fold (useLeavesBase (forget (publish fresh))) = .safe := by
  decide

/-- **Never an accusation**: the refusal makes the verdict `Unsafe` only
when the other leaves already do. -/
theorem the_refusal_never_accuses (s : St) (others : List Verdict) :
    fold (useLeaves s ++ others) = .provisionalUnsafe ↔ fold others = .provisionalUnsafe := by
  unfold useLeaves livenessLeaf refusalLeaf
  cases s.marked <;> simp [fold] <;> cases fold others <;> decide

theorem the_forget_marks_every_may_published_identity (s : St) (h : s.may = true) :
    (forget s).marked = true := by
  simp [forget, h]

theorem the_join_keeps_the_mark (a b : St) (h : a.marked = true ∨ b.marked = true) :
    (join a b).marked = true := by
  rcases h with h | h <;> simp [join, h]

/-- More marks, a verdict at least as high. -/
theorem the_refusal_is_monotone (a b : St) (h : a.marked = true → b.marked = true)
    (others : List Verdict) :
    (fold (useLeaves a ++ others)).rank ≤ (fold (useLeaves b ++ others)).rank := by
  unfold useLeaves livenessLeaf refusalLeaf
  cases ha : a.marked <;> cases hb : b.marked <;> simp_all [fold] <;>
    first
    | exact Nat.le_refl _
    | exact join_rank_right _ _

/-- Two generations of one acquisition site: the current one and the
earlier ones (a summary). -/
structure Gens where
  cur : St
  prev : St
deriving DecidableEq, Repr

/-- The generation shift at a re-acquisition: the current generation's
facts (its mark included) move to the earlier ones, and the site's new
generation is the fresh acquisition. -/
def shift (g : Gens) : Gens := ⟨fresh, join g.prev g.cur⟩

theorem a_fresh_generation_clears_the_mark (g : Gens) : (shift g).cur.marked = false := rfl

theorem the_shift_moves_the_mark (g : Gens) (h : g.cur.marked = true) :
    (shift g).prev.marked = true := by
  simp [shift, join, h]

theorem an_unpublished_identity_is_unmarked : (forget fresh).marked = false := rfl

/-- One borrowed use after a drain or not: the identity is published on the
first path, on the second, drained on the first path, drained on the second,
and re-acquired after the join. -/
def atUse (pub1 pub2 drain1 drain2 reacquired : Bool) : St :=
  let arm (p d : Bool) : St :=
    let s := if p then publish fresh else fresh
    if d then forget s else s
  let joined := join (arm pub1 drain1) (arm pub2 drain2)
  if reacquired then (shift ⟨joined, fresh⟩).cur else joined

/-- `(first path publishes, second path publishes, first path drains, second
path drains, re-acquired, marked at the use, refused)`, one row per fixture
shape of `tests/cross_unit_elements_released/forget_marked_use.rs` and
`forget_published.rs`. The Rust `tests/unit/legacy_forget_marked_use.rs`
parses this table and checks it against the Rust transfer. -/
def vectors : List (Bool × Bool × Bool × Bool × Bool × Bool × Bool) := [
  -- BOTH_ARMS_USE_AFTER, STRAIGHT_USE_AFTER, ALIAS_USE, ONE_ARM_USE
  (true, true, true, true, false, true, true),
  -- ONE_ARM_DRAIN
  (true, true, false, true, false, true, true),
  -- USE_BEFORE
  (true, true, false, false, false, false, false),
  -- NEVER_PUBLISHED
  (false, false, true, true, false, false, false),
  -- REACQUIRED, LOOP_FRESH_GENERATION
  (true, true, true, true, true, false, false),
  -- USE_AFTER (forget_published.rs: published on one arm)
  (true, false, true, true, false, true, true)
]

theorem vectors_hold :
    vectors.all (fun r =>
      let s := atUse r.1 r.2.1 r.2.2.1 r.2.2.2.1 r.2.2.2.2.1
      s.marked == r.2.2.2.2.2.1 &&
        ((refusalLeaf s).isSome == r.2.2.2.2.2.2) &&
        (fold (useLeaves s) != .safe) == r.2.2.2.2.2.2) = true := by
  decide

end QCore.ForgetMarkedUse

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
# The null walk's count facts (gateway rule 105)

Card NULL-COUNT-GUARD (round 1 as OTEL-PROTO-NULL-CONDITIONAL-READING),
reworked beside rule 93 (`QCore.NullConditional`). The Rust model is
`crates/qcore-c-gateway/src/null_deref/count_guard.rs`: on a set of reaching
paths, `positive n` (`n > 0`), `zero n` (`n = 0`) and `guard n p`
(`n = 0 ∨ p ≠ NULL`), over counts (unsigned locals whose address is never
taken) and tracked pointer variables. A guard is kept by a join only when
every joined state entails it; a positive count makes a guarded pointer
non-null; a write to a variable forgets its facts.

A concrete state is a valuation of the counts (`Nat`, the unsigned values)
and of each pointer's non-null-ness. The theorems: the facts' meaning is
kept by the join (`join_sound`), the derivation is sound (`derive_sound`), a
write that forgets the variable's facts keeps the rest true
(`forget_sound`), an unsigned `e < n` gives `0 < n` (`unsigned_bound_positive`)
while a signed one and `e ≤ n` do not (`signed_bound_not_positive`,
`at_most_not_positive`). Rule 105 derives nothing for a pointer carrying a
rule 93 well-formed mark and rule 93 proves only marked values, so the two
rules never prove the same pointer (`rules_disjoint`, `rule_93_first`). The
vectors bind the fixtures of
`crates/qcore-c-gateway/tests/fluent_otel_proto_contracts.rs`
(`rule_105_*`, `rule_93_overlap`).
-/

namespace QCore.NullCountGuard

/-- The count facts of one set of reaching paths. -/
structure Counts where
  positive : List String
  zero : List String
  guards : List (String × String)

/-- A concrete state: each count's value and each pointer's non-null-ness. -/
structure Concrete where
  count : String → Nat
  nonNull : String → Bool

/-- The facts hold of a concrete state. -/
def holds (c : Counts) (s : Concrete) : Prop :=
  (∀ n, n ∈ c.positive → 0 < s.count n) ∧
  (∀ n, n ∈ c.zero → s.count n = 0) ∧
  (∀ n p, (n, p) ∈ c.guards → s.count n = 0 ∨ s.nonNull p = true)

/-- What the walk knows of pointers on a set of paths: `known p` only when
`p` is non-null on every concrete state of the set. -/
def knownSound (known : String → Bool) (s : Concrete) : Prop :=
  ∀ p, known p = true → s.nonNull p = true

/-- Whether one state's facts entail `guard n p` (`Counts::entails`). -/
def entails (c : Counts) (known : String → Bool) (n p : String) : Bool :=
  known p || c.zero.contains n || c.guards.contains (n, p)

theorem entails_sound (c : Counts) (known : String → Bool) (s : Concrete) (n p : String)
    (h : holds c s) (hk : knownSound known s) (he : entails c known n p = true) :
    s.count n = 0 ∨ s.nonNull p = true := by
  unfold entails at he
  simp only [Bool.or_eq_true, List.contains_iff_mem] at he
  rcases he with (hp | hz) | hg
  · exact Or.inr (hk p hp)
  · exact Or.inl (h.2.1 n hz)
  · exact h.2.2 n p hg

/-- The join (`Counts::join`): positive and zero facts of both sides, and a
guard from the candidates when both sides entail it. -/
def join (a : Counts) (ka : String → Bool) (b : Counts) (kb : String → Bool)
    (candidates : List (String × String)) : Counts :=
  { positive := a.positive.filter (fun n => b.positive.contains n)
    zero := a.zero.filter (fun n => b.zero.contains n)
    guards := candidates.filter (fun (n, p) => entails a ka n p && entails b kb n p) }

/-- The join's facts hold of every concrete state of the left side. -/
theorem join_sound_left (a b : Counts) (ka kb : String → Bool) (cs : List (String × String))
    (s : Concrete) (h : holds a s) (hk : knownSound ka s) :
    holds (join a ka b kb cs) s := by
  refine ⟨?_, ?_, ?_⟩
  · intro n hn
    simp only [join, List.mem_filter] at hn
    exact h.1 n hn.1
  · intro n hn
    simp only [join, List.mem_filter] at hn
    exact h.2.1 n hn.1
  · intro n p hg
    simp only [join, List.mem_filter, Bool.and_eq_true] at hg
    exact entails_sound a ka s n p h hk hg.2.1

/-- The join's facts hold of every concrete state of the right side. -/
theorem join_sound_right (a b : Counts) (ka kb : String → Bool) (cs : List (String × String))
    (s : Concrete) (h : holds b s) (hk : knownSound kb s) :
    holds (join a ka b kb cs) s := by
  refine ⟨?_, ?_, ?_⟩
  · intro n hn
    simp only [join, List.mem_filter, List.contains_iff_mem] at hn
    exact h.1 n hn.2
  · intro n hn
    simp only [join, List.mem_filter, List.contains_iff_mem] at hn
    exact h.2.1 n hn.2
  · intro n p hg
    simp only [join, List.mem_filter, Bool.and_eq_true] at hg
    exact entails_sound b kb s n p h hk hg.2.2

/-- The derivation (`Counts::state` with `Fact::Positive`): a positive count
and its guard make the pointer non-null. -/
theorem derive_sound (c : Counts) (s : Concrete) (n p : String) (h : holds c s)
    (hg : (n, p) ∈ c.guards) (hn : n ∈ c.positive) : s.nonNull p = true := by
  rcases h.2.2 n p hg with hz | hp
  · have := h.1 n hn
    omega
  · exact hp

/-- A write to `x` (`Counts::forget`): every fact naming `x` is dropped. -/
def forget (c : Counts) (x : String) : Counts :=
  { positive := c.positive.filter (· != x)
    zero := c.zero.filter (· != x)
    guards := c.guards.filter (fun (n, p) => n != x && p != x) }

/-- After a write to `x` (any new count value or pointer non-null-ness at
`x`, every other variable unchanged), the remaining facts still hold. -/
theorem forget_sound (c : Counts) (s s' : Concrete) (x : String) (h : holds c s)
    (hc : ∀ y, y ≠ x → s'.count y = s.count y)
    (hp : ∀ y, y ≠ x → s'.nonNull y = s.nonNull y) :
    holds (forget c x) s' := by
  refine ⟨?_, ?_, ?_⟩
  · intro n hn
    simp only [forget, List.mem_filter, bne_iff_ne, ne_eq] at hn
    rw [hc n hn.2]
    exact h.1 n hn.1
  · intro n hn
    simp only [forget, List.mem_filter, bne_iff_ne, ne_eq] at hn
    rw [hc n hn.2]
    exact h.2.1 n hn.1
  · intro n p hg
    simp only [forget, List.mem_filter, Bool.and_eq_true, bne_iff_ne, ne_eq] at hg
    rw [hc n hg.2.1, hp p hg.2.2]
    exact h.2.2 n p hg.1

/-- An unsigned comparison `e < n`: every unsigned `e` is at least 0. -/
theorem unsigned_bound_positive (e n : Nat) (h : e < n) : 0 < n := by
  omega

/-- A signed `e < n` does not give `0 < n`. -/
theorem signed_bound_not_positive : ∃ e n : Int, e < n ∧ ¬ 0 < n :=
  ⟨-1, 0, by decide, by decide⟩

/-- `e ≤ n` does not give `0 < n`. -/
theorem at_most_not_positive : ∃ e n : Nat, e ≤ n ∧ ¬ 0 < n :=
  ⟨0, 0, by decide, by decide⟩

/-! ## The fixtures' decision -/

/-- One fixture shape: the guard's count, the bound's count and operator,
whether the comparison is unsigned, and what intervenes between the guard
and the bound (a write to the count or the pointer, an address taken). -/
structure Shape where
  guardCount : String
  boundCount : String
  boundOp : String
  unsignedCompare : Bool
  countWritten : Bool
  pointerWritten : Bool
  addressTaken : Bool

/-- Whether the walk proves the guarded pointer: the bound states `positive`
of the guard's own count, and the guard survived to it. -/
def proves (s : Shape) : Bool :=
  s.guardCount == s.boundCount && s.boundOp == "<" && s.unsignedCompare &&
    !s.countWritten && !s.pointerWritten && !s.addressTaken

/-- The `rule_105_*` fixtures: name, shape, proved. -/
def vectors : List (String × Shape × Bool) := [
  ("guarded", ⟨"n", "n", "<", true, false, false, false⟩, true),
  ("count_written", ⟨"n", "n", "<", true, true, false, false⟩, false),
  ("pointer_written", ⟨"n", "n", "<", true, false, true, false⟩, false),
  ("signed", ⟨"n", "n", "<", false, false, false, false⟩, false),
  ("taken", ⟨"n", "n", "<", true, false, false, true⟩, false),
  ("at_most", ⟨"n", "n", "<=", true, false, false, false⟩, false),
  ("other_count", ⟨"m", "n", "<", true, false, false, false⟩, false)
]

theorem vectors_hold : vectors.all (fun (_, s, expected) => proves s == expected) = true := by
  decide

/-! ## Beside rule 93 -/

/-- Rule 105's decision on one pointer: never on a marked pointer
(`Counts::state` skips a value carrying a mark). -/
def proves105 (marked : Bool) (s : Shape) : Bool :=
  !marked && proves s

/-- Rule 93 proves a non-null only through a mark (rule 93: "an unmarked
value gains nothing"); `fact` is whatever its path facts decide. -/
def proves93 (marked fact : Bool) : Bool :=
  marked && fact

/-- No pointer is proved by both rules. -/
theorem rules_disjoint (marked fact : Bool) (s : Shape) :
    ¬ (proves105 marked s = true ∧ proves93 marked fact = true) := by
  intro ⟨h105, h93⟩
  cases marked <;> simp_all [proves105, proves93]

/-- Where rule 93 holds the fact (a marked pointer), rule 105 is silent. -/
theorem rule_93_first (fact : Bool) (s : Shape) (_held : proves93 true fact = true) :
    proves105 true s = false := by
  simp [proves105]

/-- The `rule_93_overlap` fixtures: the guarded shape with the array marked
(the caller hands an unpacked message's array) and unmarked (built). -/
def overlapVectors : List (String × Bool × Bool) := [
  ("unpacked", true, false),
  ("built", false, true)
]

theorem overlap_vectors_hold :
    overlapVectors.all (fun (_, marked, expected) =>
      proves105 marked ⟨"n", "n", "<", true, false, false, false⟩ == expected) = true := by
  decide

end QCore.NullCountGuard

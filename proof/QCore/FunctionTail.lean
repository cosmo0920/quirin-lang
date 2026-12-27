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
/-! The end of a function declaration in a `.qr` source (card
`SOURCE-WRONG-ACCEPTANCES`, row R07): what `SourceParser::function_body` in
`crates/qcore-frontend/src/frontend.rs` reads after the `->`.

The reader must find the function's one body. It used to take the last brace
group before a declaration or the end of the file, so an earlier body, and any
token between the two, was read as part of the signature and dropped.

* `reading_iff`: a tail is read, with its body at `i`, exactly when it is a result
  type, at most one `effects` and one `contract` clause in either order, and a
  block, followed by nothing or by a declaration.
* `blocks_before_the_body_are_clauses`: every block before the body belongs to a
  clause, so no block is discarded.
* `second_block_is_refused`, `stray_after_body_is_refused`,
  `stray_before_body_is_refused`: each is refused at its own index.

Premises, not proved here: the lexer, the delimiter matching (a matched brace
group is one `block`), the extent of a result type (one `type` item), and that
the Rust function computes `reading`. Shared vectors compare the two. -/
namespace QCore.FunctionTail

/-- The tail after `->`, brace groups matched. `start` is a token that begins a
declaration; `other` is any other token. -/
inductive Item where
  | type | effects | contract | block | semicolon | start | other
  deriving DecidableEq, Repr

inductive Reading where
  /-- The item at which the reader stops; the item count at the end. -/
  | refused (index : Nat)
  /-- The index of the body. -/
  | body (index : Nat)
  deriving DecidableEq, Repr

/-- What may follow a body: the end of the file or a declaration. -/
def ends : List Item → Bool
  | [] => true
  | item :: _ => item == .start

/-- `e` and `c`: whether the `effects` and `contract` clauses were read. -/
def clauses : Bool → Bool → Nat → List Item → Reading
  | e, c, i, .effects :: rest =>
    if e then .refused i
    else match rest with
      | .block :: rest => clauses true c (i + 2) rest
      | _ => .refused (i + 1)
  | e, c, i, .contract :: rest =>
    if c then .refused i
    else match rest with
      | .block :: rest => clauses e true (i + 2) rest
      | _ => .refused (i + 1)
  | _, _, i, .block :: rest => if ends rest then .body i else .refused (i + 1)
  | _, _, i, _ => .refused i

def reading : List Item → Reading
  | .type :: rest => clauses false false 1 rest
  | _ => .refused 0

/-- The clause lists that may precede a body, given what was read already. -/
inductive Clauses : Bool → Bool → List Item → Prop where
  | none {e c} : Clauses e c []
  | effects {c rest} : Clauses true c rest → Clauses false c (.effects :: .block :: rest)
  | contract {e rest} : Clauses e true rest → Clauses e false (.contract :: .block :: rest)

theorem clauses_sound {e c : Bool} {i n : Nat} {items : List Item}
    (h : clauses e c i items = .body n) :
    ∃ cl rest, Clauses e c cl ∧ items = cl ++ .block :: rest ∧ n = i + cl.length ∧
      ends rest = true := by
  fun_induction clauses e c i items <;> try contradiction
  · rename_i ih
    simp_all only [Bool.not_eq_true]
    obtain ⟨cl, rest, hc, rfl, hn, he⟩ := ih trivial
    exact ⟨_, rest, .effects hc, rfl, by simp only [List.length_cons]; omega, he⟩
  · rename_i ih
    simp_all only [Bool.not_eq_true]
    obtain ⟨cl, rest, hc, rfl, hn, he⟩ := ih trivial
    exact ⟨_, rest, .contract hc, rfl, by simp only [List.length_cons]; omega, he⟩
  · rename_i he
    cases h
    exact ⟨[], _, .none, rfl, rfl, he⟩

theorem clauses_complete {e c : Bool} {cl rest : List Item} (h : Clauses e c cl)
    (he : ends rest = true) :
    ∀ i, clauses e c i (cl ++ .block :: rest) = .body (i + cl.length) := by
  induction h with
  | none => intro i; simp [clauses, he]
  | effects _ ih =>
    intro i
    simp only [List.cons_append, clauses, Bool.false_eq_true, ite_false, ih, List.length_cons]
    congr 1; omega
  | contract _ ih =>
    intro i
    simp only [List.cons_append, clauses, Bool.false_eq_true, ite_false, ih, List.length_cons]
    congr 1; omega

/-- **The accepted tails, exactly.** -/
theorem reading_iff {items : List Item} {n : Nat} :
    reading items = .body n ↔
      ∃ cl rest, Clauses false false cl ∧ items = .type :: (cl ++ .block :: rest) ∧
        n = 1 + cl.length ∧ ends rest = true := by
  constructor
  · intro h
    unfold reading at h
    split at h
    · obtain ⟨cl, rest, hc, rfl, hn, he⟩ := clauses_sound h
      exact ⟨cl, rest, hc, rfl, hn, he⟩
    · contradiction
  · rintro ⟨cl, rest, hc, rfl, rfl, he⟩
    exact clauses_complete hc he 1

/-- The clause lists are these five. -/
theorem clauses_iff {cl : List Item} :
    Clauses false false cl ↔
      cl ∈ [[], [.effects, .block], [.contract, .block],
        [.effects, .block, .contract, .block], [.contract, .block, .effects, .block]] := by
  constructor
  · intro h
    cases h with
    | none => simp
    | effects h => cases h with
      | none => simp
      | contract h => cases h; simp
    | contract h => cases h with
      | none => simp
      | effects h => cases h; simp
  · intro h
    simp only [List.mem_cons, List.not_mem_nil, or_false] at h
    rcases h with rfl | rfl | rfl | rfl | rfl
    · exact .none
    · exact .effects .none
    · exact .contract .none
    · exact .effects (.contract .none)
    · exact .contract (.effects .none)

/-- **No block is discarded.** Every item before the body is the type or belongs
to a clause: there are as many blocks as clause words, and no other token. -/
theorem blocks_before_the_body_are_clauses {items : List Item} {n : Nat}
    (h : reading items = .body n) :
    (items.take n).count .block =
        (items.take n).count .effects + (items.take n).count .contract ∧
      Item.other ∉ items.take n ∧ Item.semicolon ∉ items.take n ∧
      Item.start ∉ items.take n ∧ items[n]? = some .block := by
  obtain ⟨cl, rest, hc, rfl, rfl, _⟩ := reading_iff.mp h
  have ht : (Item.type :: (cl ++ .block :: rest)).take (1 + cl.length) = .type :: cl := by
    rw [Nat.add_comm, List.take_succ_cons, List.take_left]
  have hg : (Item.type :: (cl ++ .block :: rest))[1 + cl.length]? = some .block := by
    rw [Nat.add_comm]; simp
  rw [ht, hg]
  have := clauses_iff.mp hc
  simp only [List.mem_cons, List.not_mem_nil, or_false] at this
  rcases this with rfl | rfl | rfl | rfl | rfl <;> decide

/-- What follows a body and begins no declaration is refused at its own index. -/
theorem stray_after_body_is_refused {cl rest : List Item} {item : Item}
    (h : Clauses false false cl) (stray : item ≠ .start) :
    reading (.type :: (cl ++ .block :: item :: rest)) = .refused (2 + cl.length) := by
  have := clauses_iff.mp h
  simp only [List.mem_cons, List.not_mem_nil, or_false] at this
  rcases this with rfl | rfl | rfl | rfl | rfl <;> simp [reading, clauses, ends, stray]

/-- A second body is such an item. -/
theorem second_block_is_refused {cl rest : List Item} (h : Clauses false false cl) :
    reading (.type :: (cl ++ .block :: .block :: rest)) = .refused (2 + cl.length) :=
  stray_after_body_is_refused h (by decide)

/-- Before the body, an item that is neither a clause nor a block is refused at
its own index. -/
theorem stray_before_body_is_refused {cl rest : List Item} {item : Item}
    (h : Clauses false false cl) (stray : item ∉ [Item.effects, .contract, .block]) :
    reading (.type :: (cl ++ item :: rest)) = .refused (1 + cl.length) := by
  have := clauses_iff.mp h
  simp only [List.mem_cons, List.not_mem_nil, or_false, not_or] at this stray
  obtain ⟨h1, h2, h3⟩ := stray
  rcases this with rfl | rfl | rfl | rfl | rfl <;>
    cases item <;> first | contradiction | rfl

end QCore.FunctionTail

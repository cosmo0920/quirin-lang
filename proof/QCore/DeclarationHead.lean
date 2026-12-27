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
/-! The head of a declaration in a `.qr` source or a contract (card
`MUTEX-FACT-USE-AFTER-OPEN-WRITE`, part `FUNCTION-NAME-TAIL-IS-DISCARDED`, row
R07): what `SourceParser::declaration_head` in
`crates/qcore-frontend/src/frontend.rs` reads after the declaration's words.
`QCore.FunctionTail` models what follows a function's `->`.

The reader used to look for the first `(` (or `{`) anywhere after the name, so
every token between the two was dropped.

* `reading_iff`: a head is read exactly when it is a name and then, directly, a
  token that opens this kind of declaration.
* `stray_after_name_is_refused`: anything else after the name is refused at its
  own index, whatever follows it.

Premises, not proved here: the lexer, the delimiter matching (a group is the one
item of its opening token), and that the Rust function computes `reading`. Shared
vectors compare the two. -/
namespace QCore.DeclarationHead

inductive Kind where
  /-- `fn`, `extern fn`, `unsafe extern fn`. -/
  | function
  /-- `type`: an alias or a record. -/
  | type
  | constant | error | resource | scope
  deriving DecidableEq, Repr

/-- The items after the declaration's words. `other` is any token that is no
name and opens no declaration. -/
inductive Item where
  | name | paren | brace | equals | colon | other
  deriving DecidableEq, Repr

inductive Reading where
  /-- The item at which the reader stops; the item count at the end. -/
  | refused (index : Nat)
  /-- The index of the opening token. -/
  | opened (index : Nat)
  deriving DecidableEq, Repr

/-- What directly follows the name. -/
def opens : Kind → Item → Bool
  | .function, .paren => true
  | .type, .equals | .type, .brace => true
  | .constant, .colon => true
  | .error, .brace | .resource, .brace | .scope, .brace => true
  | _, _ => false

def reading (kind : Kind) : List Item → Reading
  | .name :: item :: _ => if opens kind item then .opened 1 else .refused 1
  | [.name] => .refused 1
  | _ => .refused 0

/-- **The accepted heads, exactly.** -/
theorem reading_iff {kind : Kind} {items : List Item} {n : Nat} :
    reading kind items = .opened n ↔
      ∃ item rest, items = .name :: item :: rest ∧ opens kind item = true ∧ n = 1 := by
  constructor
  · intro h
    unfold reading at h
    split at h
    · rename_i item rest
      split at h
      · rename_i ok
        cases h
        exact ⟨item, rest, rfl, ok, rfl⟩
      · cases h
    · cases h
    · cases h
  · rintro ⟨item, rest, rfl, ok, rfl⟩
    simp [reading, ok]

/-- **No token between a name and its opening token is dropped**: it is refused
where it stands, also when the opening token comes later. -/
theorem stray_after_name_is_refused {kind : Kind} {item : Item} {rest : List Item}
    (stray : opens kind item = false) : reading kind (.name :: item :: rest) = .refused 1 := by
  simp [reading, stray]

/-- A function's name is followed by its parameter list and nothing else. -/
theorem function_head_iff {items : List Item} {n : Nat} :
    reading .function items = .opened n ↔ ∃ rest, items = .name :: .paren :: rest ∧ n = 1 := by
  rw [reading_iff]
  constructor
  · rintro ⟨item, rest, rfl, ok, rfl⟩
    cases item <;> first | exact ⟨rest, rfl, rfl⟩ | cases ok
  · rintro ⟨rest, rfl, rfl⟩
    exact ⟨.paren, rest, rfl, rfl, rfl⟩

/-- A declaration without a name is refused at once. -/
theorem no_name_is_refused {kind : Kind} {item : Item} {rest : List Item}
    (unnamed : item ≠ .name) : reading kind (item :: rest) = .refused 0 := by
  cases item <;> first | contradiction | rfl

end QCore.DeclarationHead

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
/-! The declaration parts that no execution route reads (follow-up
`SOURCE-DECLARATION-BODY-TOKENS-UNREAD`, row R07): what
`crates/qcore-frontend/src/declaration_body.rs` reads of a constant, a type
alias, the bodies of an error type and a resource type, an extern function's
clauses, a parameter list's separators, and between `if` and its condition.
`QCore.DeclarationHead` models what stands before them.

The parser used to look for a symbol or word it needed and to skip the rest.
`step` says what each item does to the innermost thing wanted; `Derives` is the
grammar those steps define.

* `reading_derives`: the items of a form that is read are derived from the form,
  one step each, so none is skipped.
* `other_is_never_read`: a token with no part in these forms is in no form read.
* `refusal_ignores_what_follows`: a refusal points at an item that no later
  text can repair.
* `constant_shape`, `alias_shape`, `condition_shape`: the exact parts of the
  three forms that are no list.
* `repeated_member_is_refused`, `incomplete_resource_is_refused`,
  `repeated_clause_is_refused`: what a list remembers.

Premises, not proved here: the lexer, the delimiter matching, the readers of a
`quant` type and of a contract block (one `quant`, one `block` item) and of one
parameter (one `word`), and that the Rust function computes `reading`. Shared
vectors compare the two. -/
namespace QCore.DeclarationBody

inductive Member where
  | repr | state | footprint | destructor | copy | move
  deriving DecidableEq, Repr

/-- `word` is a word with no part of its own; `operator` a binary operator that
is no other item; `other` any token with no part in these forms. -/
inductive Item where
  | word | repr | state | footprint | destructor | copy | move
  | noexcept | use | effects | contract | fn
  | integer | literal | quant | block
  | colon | equals | semicolon | comma | less | greater
  | leftParen | rightParen | leftBrace | rightBrace | leftBracket | rightBracket
  | ampersand | star | minus | bang | arrow | apostrophe | operator | other
  deriving DecidableEq, Repr

def Item.member : Item → Option Member
  | .repr => some .repr
  | .state => some .state
  | .footprint => some .footprint
  | .destructor => some .destructor
  | .copy => some .copy
  | .move => some .move
  | _ => none

/-- Every word but `fn` may be a name. -/
def Item.isName : Item → Bool
  | .word | .noexcept | .use | .effects | .contract => true
  | item => item.member.isSome

/-- What the reader asks for next. A name ending in `End` is what may follow an
element of a list. -/
inductive Want where
  | one (item : Item)
  | name | type | arguments | argument | argumentsEnd | namesEnd | types | typesEnd
  | value | valueEnd
  | variants | variantEnd | payload | payloadTypes | payloadTypesEnd | usage | grade
  | fields | fieldsEnd
  | members (seen : List Member) | memberEnd (seen : List Member)
  | separator | footprint | axes | axesEnd | amount | noexcept
  /-- Whether an `effects` and a `contract` clause may still follow. -/
  | clauses (effects contract : Bool)
  | effects | effectsEnd
  | parameters | parametersEnd
  deriving DecidableEq, Repr

inductive Step where
  /-- The item is read, and these are wanted next. -/
  | take (next : List Want)
  /-- The optional part is not written; the item goes to the next want. -/
  | skip
  | refuse
  deriving DecidableEq, Repr

/-- The items that may begin a type; `rest` is wanted after it. -/
def typeStep (item : Item) (rest : List Want) : Step :=
  match item with
  | .ampersand | .star => .take (.type :: rest)
  | .bang | .quant => .take rest
  | .fn => .take (.one .leftParen :: .types :: .one .arrow :: .type :: rest)
  | .leftParen => .take (.types :: rest)
  | .leftBracket => .take (.type :: .one .rightBracket :: rest)
  | item => if item.isName then .take (.arguments :: rest) else .refuse

def nameStep (item : Item) (next : List Want) : Step :=
  if item.isName then .take next else .refuse

/-- What a member's value is made of. -/
def memberValue : Member → List Want
  | .repr => [.type]
  | .footprint => [.footprint]
  | .destructor => [.name, .noexcept]
  | .state | .copy | .move => [.name]

/-- The members a resource type must have. -/
def complete (seen : List Member) : Bool :=
  seen.contains .repr && seen.contains .footprint && seen.contains .destructor

def step : Want → Item → Step
  | .one expected, item => if item = expected then .take [] else .refuse
  | .name, item => nameStep item []
  | .type, item => typeStep item []
  | .arguments, .less => .take [.argument, .argumentsEnd]
  | .arguments, _ => .skip
  | .argument, .integer => .take []
  | .argument, .apostrophe => .take [.name]
  | .argument, .leftBrace => .take [.name, .namesEnd]
  | .argument, item => typeStep item []
  | .argumentsEnd, .comma => .take [.argument, .argumentsEnd]
  | .argumentsEnd, .greater => .take []
  | .namesEnd, .comma => .take [.name, .namesEnd]
  | .namesEnd, .rightBrace => .take []
  | .types, .rightParen => .take []
  | .types, item => typeStep item [.typesEnd]
  | .typesEnd, .comma => .take [.type, .typesEnd]
  | .typesEnd, .rightParen => .take []
  | .value, .minus | .value, .bang => .take [.value]
  | .value, .integer | .value, .literal => .take [.valueEnd]
  | .value, .leftParen => .take [.value, .one .rightParen, .valueEnd]
  | .value, item => nameStep item [.valueEnd]
  | .valueEnd, .operator | .valueEnd, .minus | .valueEnd, .star | .valueEnd, .ampersand
  | .valueEnd, .less | .valueEnd, .greater => .take [.value]
  | .valueEnd, _ => .skip
  | .variants, .rightBrace => .take []
  | .variants, item => nameStep item [.payload, .variantEnd]
  | .variantEnd, .semicolon => .take [.variants]
  | .variantEnd, .rightBrace => .take []
  | .payload, .leftParen => .take [.payloadTypes]
  | .payload, .leftBrace => .take [.fields]
  | .payload, _ => .skip
  | .payloadTypes, .rightParen => .take []
  | .payloadTypes, item => typeStep item [.usage, .payloadTypesEnd]
  | .payloadTypesEnd, .comma => .take [.type, .usage, .payloadTypesEnd]
  | .payloadTypesEnd, .rightParen => .take []
  | .usage, .use => .take [.grade]
  | .usage, _ => .skip
  | .grade, .integer | .amount, .integer => .take []
  | .grade, item | .amount, item => nameStep item []
  | .fields, .rightBrace => .take []
  | .fields, item => nameStep item [.one .colon, .type, .fieldsEnd]
  | .fieldsEnd, .comma => .take [.fields]
  | .fieldsEnd, .rightBrace => .take []
  | .members seen, .rightBrace | .memberEnd seen, .rightBrace =>
    if complete seen then .take [] else .refuse
  | .members seen, item =>
    match item.member with
    | none => .refuse
    | some member =>
      if member ∈ seen then .refuse
      else .take (.separator :: memberValue member ++ [.memberEnd (member :: seen)])
  | .memberEnd seen, .semicolon => .take [.members seen]
  | .separator, .colon | .separator, .equals => .take []
  | .footprint, .leftBrace => .take [.axes]
  | .footprint, item => nameStep item []
  | .axes, item => nameStep item [.one .equals, .amount, .axesEnd]
  | .axesEnd, .comma => .take [.axes]
  | .axesEnd, .rightBrace => .take []
  | .noexcept, .noexcept => .take []
  | .noexcept, _ => .skip
  | .clauses _ _, .semicolon => .take []
  | .clauses true contract, .effects =>
    .take [.one .leftBrace, .effects, .clauses false contract]
  | .clauses effects true, .contract => .take [.one .block, .clauses effects false]
  | .effects, .rightBrace => .take []
  | .effects, item => nameStep item [.arguments, .effectsEnd]
  | .effectsEnd, .comma => .take [.effects]
  | .effectsEnd, .rightBrace => .take []
  | .parameters, .rightParen => .take []
  | .parameters, .word => .take [.parametersEnd]
  | .parametersEnd, .comma => .take [.parameters]
  | .parametersEnd, .rightParen => .take []
  | _, _ => .refuse

/-- The parts that may be absent. -/
def Want.optional : Want → Bool
  | .arguments | .valueEnd | .payload | .usage | .noexcept => true
  | _ => false

inductive Kind where
  | constant | alias | error | resource
  /-- After the result type of an `extern fn`. -/
  | externTail
  | parameters
  /-- After the word `if`. -/
  | condition
  deriving DecidableEq, Repr

def form : Kind → List Want
  | .constant => [.one .colon, .type, .one .equals, .value, .one .semicolon]
  | .alias => [.one .equals, .type, .one .semicolon]
  | .error => [.one .leftBrace, .variants]
  | .resource => [.one .leftBrace, .members []]
  | .externTail => [.clauses true true]
  | .parameters => [.one .leftParen, .parameters]
  | .condition => [.one .leftParen]

inductive Reading where
  /-- The item at which the reader stops; the item count at the end. -/
  | refused (index : Nat)
  /-- The number of items read. -/
  | read (count : Nat)
  deriving DecidableEq, Repr

inductive Settled where
  /-- An item is read, and these are wanted after it. -/
  | wants (wanted : List Want)
  /-- Nothing was wanted any more. -/
  | finished
  | refuse
  deriving DecidableEq, Repr

/-- What one item does to all that is wanted: optional parts that it does not
begin are left out. -/
def settle : List Want → Item → Settled
  | [], _ => .finished
  | want :: wanted, item =>
    match step want item with
    | .take next => .wants (next ++ wanted)
    | .skip => settle wanted item
    | .refuse => .refuse

def run (n : Nat) (wanted : List Want) : List Item → Reading
  | [] => if wanted = [] then .read n else .refused n
  | item :: items =>
    match settle wanted item with
    | .wants next => run (n + 1) next items
    | .finished => .read n
    | .refuse => .refused n

def reading (kind : Kind) (items : List Item) : Reading := run 0 (form kind) items

/-- The item lists a list of wants stands for: each item is taken by a step, and
only an optional part may be left out. -/
inductive Derives : List Want → List Item → Prop where
  | done : Derives [] []
  | take {want wanted next item items} : step want item = .take next →
      Derives (next ++ wanted) items → Derives (want :: wanted) (item :: items)
  | skip {want wanted items} : want.optional = true →
      Derives wanted items → Derives (want :: wanted) items

theorem skip_is_optional {want : Want} {item : Item} (h : step want item = .skip) :
    want.optional = true := by
  cases want <;> first
    | rfl
    | (rename_i first second; cases first <;> cases second <;> cases item <;> cases h)
    | (exfalso; cases item <;>
        simp only [step, nameStep, typeStep, Item.isName, Item.member] at h <;>
        (repeat' split at h) <;> cases h)

theorem settle_derives {wanted next : List Want} {item : Item} {items : List Item}
    (h : settle wanted item = .wants next) (rest : Derives next items) :
    Derives wanted (item :: items) := by
  fun_induction settle wanted item with
  | case1 => cases h
  | case2 _ _ _ _ hs => cases h; exact .take hs rest
  | case3 _ _ _ hs ih => exact .skip (skip_is_optional hs) (ih h)
  | case4 => cases h

theorem settle_finished {wanted : List Want} {item : Item}
    (h : settle wanted item = .finished) : Derives wanted [] := by
  fun_induction settle wanted item with
  | case1 => exact .done
  | case2 => cases h
  | case3 _ _ _ hs ih => exact .skip (skip_is_optional hs) (ih h)
  | case4 => cases h

theorem run_derives (items : List Item) : ∀ (n : Nat) (wanted : List Want) (m : Nat),
    run n wanted items = .read m →
      ∃ used rest, items = used ++ rest ∧ m = n + used.length ∧ Derives wanted used := by
  induction items with
  | nil =>
    intro n wanted m h
    unfold run at h
    split at h
    · rename_i hw; cases h; subst hw; exact ⟨[], [], rfl, rfl, .done⟩
    · cases h
  | cons item items ih =>
    intro n wanted m h
    unfold run at h
    split at h
    · rename_i next hs
      obtain ⟨used, rest, rfl, rfl, hd⟩ := ih _ _ _ h
      exact ⟨item :: used, rest, rfl, by simp only [List.length_cons]; omega,
        settle_derives hs hd⟩
    · rename_i hs; cases h; exact ⟨[], item :: items, rfl, rfl, settle_finished hs⟩
    · cases h

/-- **Nothing read is dropped**: the items of a form that is read are exactly
those its grammar derives. -/
theorem reading_derives {kind : Kind} {items : List Item} {m : Nat}
    (h : reading kind items = .read m) :
    m ≤ items.length ∧ Derives (form kind) (items.take m) := by
  obtain ⟨used, rest, rfl, rfl, hd⟩ := run_derives _ _ _ _ h
  simp only [Nat.zero_add, List.length_append, List.take_left]
  exact ⟨Nat.le_add_right _ _, hd⟩

/-- No step asks for a token that has no part in these forms. -/
theorem step_never_wants_other {want : Want} {item : Item} {next : List Want}
    (h : step want item = .take next) : Want.one .other ∉ next := by
  cases want <;> cases item <;>
    simp only [step, nameStep, typeStep, Item.isName, Item.member] at h <;>
    (repeat' split at h) <;> cases h <;>
    first
    | decide
    | (rename_i member _ _; cases member <;> simp [memberValue])
    | simp [memberValue]

theorem step_refuses_other {want : Want} (h : want ≠ .one .other) (next : List Want) :
    step want .other ≠ .take next := by
  cases want <;> simp_all [step, nameStep, typeStep, Item.isName, Item.member, eq_comm]

theorem derives_no_other {wanted : List Want} {items : List Item} (h : Derives wanted items)
    (sane : Want.one .other ∉ wanted) : Item.other ∉ items := by
  induction h with
  | done => simp
  | take hs _ ih =>
    rename_i want wanted next item items _
    simp only [List.mem_cons, not_or] at sane
    have hi : item ≠ .other := by
      rintro rfl
      exact step_refuses_other (Ne.symm sane.1) next hs
    have hn : Want.one .other ∉ next ++ wanted := by
      simp only [List.mem_append, not_or]
      exact ⟨step_never_wants_other hs, sane.2⟩
    simp only [List.mem_cons, not_or]
    exact ⟨Ne.symm hi, ih hn⟩
  | skip _ _ ih =>
    simp only [List.mem_cons, not_or] at sane
    exact ih sane.2

/-- A token with no part in these forms is in no form that is read. -/
theorem other_is_never_read {kind : Kind} {items : List Item} {m : Nat}
    (h : reading kind items = .read m) : Item.other ∉ items.take m :=
  derives_no_other (reading_derives h).2 (by cases kind <;> decide)

theorem run_refused_le (items : List Item) : ∀ (n : Nat) (wanted : List Want) (m : Nat),
    run n wanted items = .refused m → n ≤ m := by
  induction items with
  | nil =>
    intro n wanted m h
    unfold run at h
    split at h <;> cases h
    exact Nat.le_refl _
  | cons item items ih =>
    intro n wanted m h
    unfold run at h
    split at h
    · have := ih _ _ _ h; omega
    · cases h
    · cases h; exact Nat.le_refl _

theorem run_refusal_stands (items : List Item) : ∀ (n : Nat) (wanted : List Want) (k : Nat),
    run n wanted items = .refused (n + k) → k < items.length → ∀ later : List Item,
      run n wanted (items.take (k + 1) ++ later) = .refused (n + k) := by
  induction items with
  | nil => intro n wanted k _ inside; cases inside
  | cons item items ih =>
    intro n wanted k h inside later
    unfold run at h
    rw [List.take_succ_cons, List.cons_append]
    unfold run
    split at h
    · rename_i next hs
      cases k with
      | zero =>
        have := run_refused_le items _ _ _ h
        omega
      | succ k =>
        have e : n + (k + 1) = n + 1 + k := by omega
        rw [e] at h ⊢
        simpa only [hs] using ih _ _ _ h (by simpa using inside) later
    · cases h
    · exact h

/-- **A stray item is refused where it stands**: no text after it changes the
answer or the index. -/
theorem refusal_ignores_what_follows {kind : Kind} {items : List Item} {m : Nat}
    (h : reading kind items = .refused m) (inside : m < items.length) (later : List Item) :
    reading kind (items.take (m + 1) ++ later) = .refused m := by
  have := run_refusal_stands items 0 (form kind) m (by rw [Nat.zero_add]; exact h) inside later
  rwa [Nat.zero_add] at this

theorem derives_split {first second : List Want} {items : List Item}
    (h : Derives (first ++ second) items) :
    ∃ xs ys, items = xs ++ ys ∧ Derives first xs ∧ Derives second ys := by
  generalize hw : first ++ second = wanted at h
  induction h generalizing first with
  | done =>
    obtain ⟨rfl, rfl⟩ := List.append_eq_nil_iff.mp hw
    exact ⟨[], [], rfl, .done, .done⟩
  | take hs hd ih =>
    cases first with
    | nil => simp only [List.nil_append] at hw; subst hw; exact ⟨[], _, rfl, .done, .take hs hd⟩
    | cons w first =>
      simp only [List.cons_append, List.cons.injEq] at hw
      obtain ⟨rfl, rfl⟩ := hw
      obtain ⟨xs, ys, rfl, hx, hy⟩ := ih (List.append_assoc _ _ _)
      exact ⟨_ :: xs, ys, rfl, .take hs hx, hy⟩
  | skip ho hd ih =>
    cases first with
    | nil => simp only [List.nil_append] at hw; subst hw; exact ⟨[], _, rfl, .done, .skip ho hd⟩
    | cons w first =>
      simp only [List.cons_append, List.cons.injEq] at hw
      obtain ⟨rfl, rfl⟩ := hw
      obtain ⟨xs, ys, rfl, hx, hy⟩ := ih rfl
      exact ⟨xs, ys, rfl, .skip ho hx, hy⟩

theorem derives_one {item : Item} {wanted : List Want} {items : List Item}
    (h : Derives (.one item :: wanted) items) : ∃ rest, items = item :: rest ∧
      Derives wanted rest := by
  cases h with
  | take hs hd =>
    simp only [step] at hs
    split at hs
    · rename_i he; cases hs; exact ⟨_, by rw [he], hd⟩
    · cases hs
  | skip ho _ => cases ho

/-- **A constant is `:`, one type, `=`, one value and `;`**, and nothing else. -/
theorem constant_shape {items : List Item} {m : Nat}
    (h : reading .constant items = .read m) :
    ∃ type value, items.take m = .colon :: type ++ .equals :: value ++ [.semicolon] ∧
      Derives [.type] type ∧ Derives [.value] value := by
  obtain ⟨r1, h1, d1⟩ := derives_one (reading_derives h).2
  obtain ⟨type, r2, rfl, ht, d2⟩ := derives_split (first := [.type]) d1
  obtain ⟨r3, rfl, d3⟩ := derives_one d2
  obtain ⟨value, r4, rfl, hv, d4⟩ := derives_split (first := [.value]) d3
  obtain ⟨r5, rfl, d5⟩ := derives_one d4
  cases d5
  exact ⟨type, value, by simp [h1], ht, hv⟩

/-- **A type alias is `=`, one type and `;`.** -/
theorem alias_shape {items : List Item} {m : Nat} (h : reading .alias items = .read m) :
    ∃ type, items.take m = .equals :: type ++ [.semicolon] ∧ Derives [.type] type := by
  obtain ⟨r1, h1, d1⟩ := derives_one (reading_derives h).2
  obtain ⟨type, r2, rfl, ht, d2⟩ := derives_split (first := [.type]) d1
  obtain ⟨r3, rfl, d3⟩ := derives_one d2
  cases d3
  exact ⟨type, by simp [h1], ht⟩

/-- **The condition of an `if` opens directly after the word.** -/
theorem condition_shape {items : List Item} {m : Nat} :
    reading .condition items = .read m ↔ ∃ rest, items = .leftParen :: rest ∧ m = 1 := by
  cases items with
  | nil => simp [reading, form, run]
  | cons item rest =>
    unfold reading form run
    by_cases h : item = .leftParen
    · subst h
      cases rest <;> simp [settle, step, run, eq_comm]
    · simp [settle, step, h]

/-- A member is written once. -/
theorem repeated_member_is_refused {seen : List Member} {item : Item} {member : Member}
    (h : item.member = some member) (again : member ∈ seen) :
    step (.members seen) item = .refuse := by
  cases item <;> simp_all [step, Item.member]

/-- A resource type that ends has its representation, footprint and destructor. -/
theorem incomplete_resource_is_refused {seen : List Member} (h : complete seen = false) :
    step (.members seen) .rightBrace = .refuse ∧ step (.memberEnd seen) .rightBrace = .refuse := by
  simp [step, h]

/-- An extern function has one `effects` and one `contract` clause at most. -/
theorem repeated_clause_is_refused (other : Bool) :
    step (.clauses false other) .effects = .refuse ∧
      step (.clauses other false) .contract = .refuse := by
  cases other <;> exact ⟨rfl, rfl⟩

end QCore.DeclarationBody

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

import QCore.SourceValidation

namespace QCore.AxisDeclarationGrammar

open QCore.SourceValidation

/-! Card `AXIS-DECLARATION-GRAMMAR` (row R05): the token grammar of the
`dimension` and `quant axis` declarations, as `crates/qcore-frontend/src/parser.rs`
reads it, and the slice buffer `frontend.rs` rebuilds before it calls that parser.

* `parse_iff_print`: a token list parses to `ps` exactly when it is the printed
  form of `ps`. So `parse` inverts `print`, and it accepts nothing else.
* `accepted_iff`: a token list is accepted exactly when it is the printed form of
  declarations whose `collectErrors` is empty.
* `error_index_is_its_slice`: when the buffer is rebuilt from cut slices, an error
  at index `i` is an error of the declaration that slice `i` alone parses to.
* `rebuild_slice`, `locate_slice`: the recorded offsets cut slice `i`'s own text
  out of the buffer, and an offset inside slice `i` is looked up in slice `i`.

Premises, not proved here: the lexer (that the tokens of the buffer are the
tokens of its slices in order), the source parser's cut (`Cut` below), and that
the Rust functions compute these definitions. Shared vectors compare the parser. -/

/-- The tokens the grammar names; `other` is any other token, brackets included.
End of input is the end of the list. -/
inductive Token where
  | word (text : String)
  | colon | semicolon | plus | less | greater | dot | other
  deriving DecidableEq, Repr

inductive Mode where
  | credit | live | costTotal | costPeak
  deriving DecidableEq, Repr

/-- A parsed declaration. `SourceValidation.Decl` has no mode. -/
inductive Parsed where
  | dimension (name : String)
  | axis (name : String) (mode : Mode) (dimension : Dimension)
  deriving DecidableEq, Repr

def toDecl : Parsed → Decl
  | .dimension name => Decl.dimension name
  | .axis name _ dimension => Decl.axis ⟨name, dimension⟩

/-- A reader's result: the value and the tokens left, or the tokens at which it
stopped. Rust reports the first of those tokens. -/
inductive Result (α : Type) where
  | ok (value : α) (rest : List Token)
  | fail (rest : List Token)
  deriving DecidableEq, Repr

def Result.andThen {α β : Type} (result : Result α) (next : α → List Token → Result β) :
    Result β :=
  match result with
  | .ok value rest => next value rest
  | .fail rest => .fail rest

/-! ### The parser, function by function -/

def expect (expected : Token) : List Token → Result Unit
  | [] => .fail []
  | token :: rest => if token = expected then .ok () rest else .fail (token :: rest)

/-- Any word is an identifier, the grammar's own words included. -/
def identifier : List Token → Result String
  | .word text :: rest => .ok text rest
  | tokens => .fail tokens

def atWord (text : String) (tokens : List Token) : Bool :=
  tokens.head? == some (.word text)

def axisMode (tokens : List Token) : Result Mode :=
  if atWord "credit" tokens then .ok .credit tokens.tail
  else if atWord "live" tokens then .ok .live tokens.tail
  else if atWord "cost" tokens then
    (expect .dot tokens.tail).andThen fun _ tokens =>
      if atWord "total" tokens then .ok .costTotal tokens.tail
      else if atWord "peak" tokens then .ok .costPeak tokens.tail
      else .fail tokens
  else .fail tokens

def dimensionRef (tokens : List Token) : Result Dimension :=
  if atWord "Count" tokens then
    (expect .less tokens.tail).andThen fun _ tokens =>
      (identifier tokens).andThen fun nominal tokens =>
        (expect .greater tokens).andThen fun _ tokens => .ok (.count nominal) tokens
  else (identifier tokens).andThen fun name tokens => .ok (.named name) tokens

def dimensionTail (tokens : List Token) : Result Parsed :=
  (identifier tokens).andThen fun name tokens =>
    (expect .colon tokens).andThen fun _ tokens =>
      (expect (.word "Idx") tokens).andThen fun _ tokens =>
        (expect .plus tokens).andThen fun _ tokens =>
          (expect (.word "Ordered") tokens).andThen fun _ tokens =>
            (expect .semicolon tokens).andThen fun _ tokens => .ok (.dimension name) tokens

def axisTail (tokens : List Token) : Result Parsed :=
  (identifier tokens).andThen fun name tokens =>
    (expect .colon tokens).andThen fun _ tokens =>
      (axisMode tokens).andThen fun mode tokens =>
        (expect .less tokens).andThen fun _ tokens =>
          (dimensionRef tokens).andThen fun dimension tokens =>
            (expect .greater tokens).andThen fun _ tokens =>
              (expect .semicolon tokens).andThen fun _ tokens =>
                .ok (.axis name mode dimension) tokens

def declaration (tokens : List Token) : Result Parsed :=
  if atWord "dimension" tokens then dimensionTail tokens.tail
  else if atWord "quant" tokens then
    (expect (.word "axis") tokens.tail).andThen fun _ tokens => axisTail tokens
  else .fail tokens

/-- Rust loops until the end of input. Each declaration takes at least one token,
so as many steps as there are tokens are enough (`parse_iff_print`). -/
def program : Nat → List Token → Result (List Parsed)
  | _, [] => .ok [] []
  | 0, tokens => .fail tokens
  | steps + 1, tokens =>
      (declaration tokens).andThen fun first tokens =>
        (program steps tokens).andThen fun others tokens => .ok (first :: others) tokens

def parse (tokens : List Token) : Result (List Parsed) := program tokens.length tokens

/-! ### The printer -/

def printMode : Mode → List Token
  | .credit => [.word "credit"]
  | .live => [.word "live"]
  | .costTotal => [.word "cost", .dot, .word "total"]
  | .costPeak => [.word "cost", .dot, .word "peak"]

def printRef : Dimension → List Token
  | .named name => [.word name]
  | .count nominal => [.word "Count", .less, .word nominal, .greater]

/-- A printed declaration without its semicolon. -/
def printBody : Parsed → List Token
  | .dimension name =>
      [.word "dimension", .word name, .colon, .word "Idx", .plus, .word "Ordered"]
  | .axis name mode dimension =>
      [.word "quant", .word "axis", .word name, .colon] ++ printMode mode ++
        [.less] ++ printRef dimension ++ [.greater]

def print (parsed : Parsed) : List Token := printBody parsed ++ [.semicolon]

def printAll (parsed : List Parsed) : List Token := parsed.flatMap print

/-- The one declaration the grammar cannot spell: an axis over a dimension
*named* `Count`, because `Count` always starts `Count<…>` there. -/
def Printable : Parsed → Prop
  | .axis _ _ (.named name) => name ≠ "Count"
  | _ => True

/-! ### Reading is printing backwards -/

theorem andThen_ok {α β : Type} {result : Result α} {next : α → List Token → Result β}
    {value : β} {rest : List Token} :
    result.andThen next = .ok value rest ↔
      ∃ a mid, result = .ok a mid ∧ next a mid = .ok value rest := by
  cases result with
  | ok a mid =>
      constructor
      · exact fun h => ⟨a, mid, rfl, h⟩
      · rintro ⟨_, _, h, h'⟩; cases h; exact h'
  | fail _ => simp [Result.andThen]

theorem expect_ok {expected : Token} {tokens rest : List Token} {u : Unit} :
    expect expected tokens = .ok u rest ↔ tokens = expected :: rest := by
  cases tokens with
  | nil => simp [expect]
  | cons token tail => by_cases h : token = expected <;> simp [expect, h]

theorem identifier_ok {tokens rest : List Token} {name : String} :
    identifier tokens = .ok name rest ↔ tokens = .word name :: rest := by
  cases tokens with
  | nil => simp [identifier]
  | cons token tail => cases token <;> simp [identifier]

theorem atWord_iff {text : String} {tokens : List Token} :
    atWord text tokens = true ↔ tokens = .word text :: tokens.tail := by
  cases tokens <;> simp [atWord]

theorem axisMode_ok {tokens rest : List Token} {mode : Mode} :
    axisMode tokens = .ok mode rest ↔ tokens = printMode mode ++ rest := by
  constructor
  · intro h
    unfold axisMode at h
    split at h
    next at_credit =>
      cases h; exact atWord_iff.mp at_credit
    split at h
    next at_live =>
      cases h; exact atWord_iff.mp at_live
    split at h
    next at_cost =>
      obtain ⟨_, mid, hdot, h⟩ := andThen_ok.mp h
      rw [atWord_iff.mp at_cost, expect_ok.mp hdot]
      split at h
      next at_total =>
        cases h; rw [atWord_iff.mp at_total]; rfl
      split at h
      next at_peak =>
        cases h; rw [atWord_iff.mp at_peak]; rfl
      cases h
    cases h
  · rintro rfl
    cases mode <;> simp [axisMode, printMode, atWord, expect, Result.andThen]

theorem dimensionRef_ok {tokens rest : List Token} {dimension : Dimension} :
    dimensionRef tokens = .ok dimension rest ↔
      tokens = printRef dimension ++ rest ∧ dimension ≠ .named "Count" := by
  constructor
  · intro h
    unfold dimensionRef at h
    split at h
    next at_count =>
      simp only [andThen_ok, expect_ok, identifier_ok] at h
      obtain ⟨_, _, hless, _, _, hname, _, _, hgreater, h⟩ := h
      cases h
      rw [atWord_iff.mp at_count, hless, hname, hgreater]
      exact ⟨rfl, by simp⟩
    next not_count =>
      simp only [andThen_ok, identifier_ok] at h
      obtain ⟨name, _, hname, h⟩ := h
      cases h
      refine ⟨hname, fun h => not_count ?_⟩
      cases h
      rw [hname]; rfl
  · rintro ⟨rfl, named⟩
    cases dimension with
    | named name =>
        have : name ≠ "Count" := fun h => named (h ▸ rfl)
        simp [dimensionRef, printRef, atWord, identifier, Result.andThen, this]
    | count nominal =>
        simp [dimensionRef, printRef, atWord, identifier, expect, Result.andThen]

theorem printable_axis {name : String} {mode : Mode} {dimension : Dimension} :
    Printable (.axis name mode dimension) ↔ dimension ≠ .named "Count" := by
  cases dimension <;> simp [Printable]

/-- One declaration is read exactly when its printed form is next. -/
theorem declaration_ok {tokens rest : List Token} {parsed : Parsed} :
    declaration tokens = .ok parsed rest ↔
      tokens = print parsed ++ rest ∧ Printable parsed := by
  constructor
  · intro h
    unfold declaration at h
    split at h
    next at_dimension =>
      simp only [dimensionTail, andThen_ok, expect_ok, identifier_ok] at h
      obtain ⟨_, _, h1, _, _, h2, _, _, h3, _, _, h4, _, _, h5, _, _, h6, h⟩ := h
      cases h
      rw [atWord_iff.mp at_dimension, h1, h2, h3, h4, h5, h6]
      exact ⟨rfl, trivial⟩
    split at h
    next at_quant =>
      simp only [axisTail, andThen_ok, expect_ok, identifier_ok, axisMode_ok,
        dimensionRef_ok] at h
      obtain ⟨_, _, h1, _, _, h2, _, _, h3, _, _, h4, _, _, h5, _, _, ⟨h6, named⟩, _, _, h7,
        _, _, h8, h⟩ := h
      cases h
      rw [atWord_iff.mp at_quant, h1, h2, h3, h4, h5, h6, h7, h8]
      exact ⟨by simp [print, printBody], printable_axis.mpr named⟩
    cases h
  · rintro ⟨rfl, printable⟩
    cases parsed with
    | dimension name =>
        simp [declaration, dimensionTail, print, printBody, atWord, identifier, expect,
          Result.andThen]
    | axis name mode dimension =>
        have not_dimension : atWord "dimension"
            (print (.axis name mode dimension) ++ rest) = false := by
          simp [print, printBody, atWord]
        have at_quant : atWord "quant" (print (.axis name mode dimension) ++ rest) = true := by
          simp [print, printBody, atWord]
        simp only [declaration, not_dimension, at_quant, ite_true, axisTail, andThen_ok,
          expect_ok, identifier_ok, axisMode_ok, dimensionRef_ok, Bool.false_eq_true, ite_false]
        exact ⟨(), _, rfl, name, _, rfl, (), _, rfl, mode, _, by simp, (), _,
          rfl, dimension, _, ⟨rfl, printable_axis.mp printable⟩, (), _, rfl, (), _, rfl, rfl⟩

theorem print_length (parsed : Parsed) : 1 ≤ (print parsed).length := by
  simp [print]

theorem program_ok {steps : Nat} {tokens rest : List Token} {parsed : List Parsed}
    (enough : tokens.length ≤ steps) :
    program steps tokens = .ok parsed rest ↔
      rest = [] ∧ tokens = printAll parsed ∧ ∀ p ∈ parsed, Printable p := by
  induction steps generalizing tokens parsed rest with
  | zero =>
      have : tokens = [] := List.eq_nil_of_length_eq_zero (Nat.le_zero.mp enough)
      subst this
      cases parsed with
      | nil => simp [program, printAll, eq_comm]
      | cons first others =>
          have := print_length first
          simp [program, printAll, print]
  | succ steps ih =>
      cases tokens with
      | nil =>
          cases parsed with
          | nil => simp [program, printAll, eq_comm]
          | cons first others => simp [program, printAll, print]
      | cons token tail =>
          rw [program]
          simp only [andThen_ok, declaration_ok]
          constructor
          · rintro ⟨first, mid, ⟨split, printable⟩, others, last, h, done⟩
            cases done
            have shorter : mid.length ≤ steps := by
              have := print_length first
              have lengths := congrArg List.length split
              rw [List.length_append] at lengths
              omega
            obtain ⟨hrest, hmid, all⟩ := (ih shorter).mp h
            exact ⟨hrest, by rw [split, hmid]; rfl, List.forall_mem_cons.mpr ⟨printable, all⟩⟩
          · rintro ⟨hrest, htokens, all⟩
            cases parsed with
            | nil => cases htokens
            | cons first others =>
                have split : token :: tail = print first ++ printAll others := htokens
                have shorter : (printAll others).length ≤ steps := by
                  have := print_length first
                  have lengths := congrArg List.length split
                  rw [List.length_append] at lengths
                  omega
                obtain ⟨printable, others_printable⟩ := List.forall_mem_cons.mp all
                exact ⟨first, _, ⟨split, printable⟩, others, rest,
                  (ih shorter).mpr ⟨hrest, rfl, others_printable⟩, rfl⟩
          · exact fun h => nomatch h

/-- The parser accepts the printed token lists and no others, and it returns
what was printed. -/
theorem parse_iff_print {tokens : List Token} {parsed : List Parsed} {rest : List Token} :
    parse tokens = .ok parsed rest ↔
      rest = [] ∧ tokens = printAll parsed ∧ ∀ p ∈ parsed, Printable p :=
  program_ok (Nat.le_refl _)

/-- The parser inverts the printer. -/
theorem parse_print {parsed : List Parsed} (printable : ∀ p ∈ parsed, Printable p) :
    parse (printAll parsed) = .ok parsed [] :=
  parse_iff_print.mpr ⟨rfl, rfl, printable⟩

/-- Two declaration lists with one spelling are one list. -/
theorem printAll_injective {first second : List Parsed} (hf : ∀ p ∈ first, Printable p)
    (hs : ∀ p ∈ second, Printable p) (same : printAll first = printAll second) :
    first = second := by
  have h := parse_print hf
  rw [same, parse_print hs] at h
  cases h; rfl

/-- `Count` cannot be excluded from `Printable`: the parser refuses the spelling. -/
theorem named_count_is_not_read (name : String) (mode : Mode) :
    ∀ parsed rest, parse (printAll [.axis name mode (.named "Count")]) ≠ .ok parsed rest := by
  intro parsed rest h
  obtain ⟨_, same, all⟩ := parse_iff_print.mp h
  cases parsed with
  | nil => simp [printAll, print] at same
  | cons first others =>
      have read : declaration (printAll [.axis name mode (.named "Count")]) =
          .ok first (printAll others) :=
        declaration_ok.mpr ⟨same, all first List.mem_cons_self⟩
      have refused : ∀ p r, declaration (printAll [.axis name mode (.named "Count")]) ≠
          .ok p r := by
        intro p r
        cases mode <;>
          simp [printAll, print, printBody, printMode, printRef, declaration, axisTail, atWord,
            axisMode, dimensionRef, identifier, expect, Result.andThen]
      exact refused _ _ read

/-! ### Acceptance of a declaration text -/

inductive Outcome where
  /-- The parser stopped before this token index. -/
  | refused (position : Nat)
  | invalid (errors : List DeclError)
  | accepted
  deriving DecidableEq, Repr

def check (tokens : List Token) : Outcome :=
  match parse tokens with
  | .fail rest => .refused (tokens.length - rest.length)
  | .ok parsed _ =>
      match collectErrors (parsed.map toDecl) with
      | [] => .accepted
      | errors => .invalid errors

/-- A declaration text is accepted exactly when it parses and `collectErrors`
is empty on its parse. -/
theorem accepted_iff_parses_without_errors (tokens : List Token) :
    check tokens = .accepted ↔
      ∃ parsed, parse tokens = .ok parsed [] ∧ collectErrors (parsed.map toDecl) = [] := by
  unfold check
  constructor
  · intro h
    split at h
    · cases h
    next parsed rest read =>
      obtain ⟨rfl, _, _⟩ := parse_iff_print.mp read
      split at h
      next none => exact ⟨parsed, read, none⟩
      · cases h
  · rintro ⟨parsed, read, none⟩
    simp only [read, none]

/-- The same without the parser: the accepted token lists are the spellings of
the valid declaration lists. -/
theorem accepted_iff (tokens : List Token) :
    check tokens = .accepted ↔
      ∃ parsed, tokens = printAll parsed ∧ (∀ p ∈ parsed, Printable p) ∧
        declarationsValid (dimensionNames (parsed.map toDecl))
          (axisList (parsed.map toDecl)) := by
  simp only [accepted_iff_parses_without_errors, parse_iff_print, collected_empty_iff_valid,
    true_and, and_assoc]

/-! ### The slices of the rebuilt buffer -/

/-- What the source parser cuts for a declaration: it ends at the first
semicolon outside brackets, so an earlier semicolon stands beside a bracket,
which is an `other` token here. -/
def Cut (slice : List Token) : Prop :=
  ∃ body, slice = body ++ [.semicolon] ∧ (.semicolon ∈ body → .other ∈ body)

theorem printBody_tokens (parsed : Parsed) :
    .semicolon ∉ printBody parsed ∧ .other ∉ printBody parsed := by
  cases parsed with
  | dimension name => simp [printBody]
  | axis name mode dimension =>
      cases mode <;> cases dimension <;> simp [printBody, printMode, printRef]

theorem other_not_printed (parsed : List Parsed) : .other ∉ printAll parsed := by
  intro h
  obtain ⟨p, _, h⟩ := List.mem_flatMap.mp h
  rcases List.mem_append.mp h with h | h
  · exact (printBody_tokens p).2 h
  · simp at h

theorem split_at_first {t : Token} {a b c d : List Token} (ha : t ∉ a) (hb : t ∉ b)
    (h : a ++ t :: c = b ++ t :: d) : a = b ∧ c = d := by
  induction a generalizing b with
  | nil =>
      cases b with
      | nil => exact ⟨rfl, (List.cons.inj h).2⟩
      | cons u b => exact absurd ((List.cons.inj h).1 ▸ List.mem_cons_self) hb
  | cons u a ih =>
      cases b with
      | nil => exact absurd ((List.cons.inj h).1 ▸ List.mem_cons_self) ha
      | cons v b =>
          obtain ⟨same, tails⟩ := List.cons.inj h
          subst same
          obtain ⟨rfl, rfl⟩ := ih (fun m => ha (List.mem_cons_of_mem _ m))
            (fun m => hb (List.mem_cons_of_mem _ m)) tails
          exact ⟨rfl, rfl⟩

/-- If the buffer parses, it parses slice by slice. -/
theorem slices_are_declarations {slices : List (List Token)} (cut : ∀ s ∈ slices, Cut s)
    {parsed : List Parsed} (spelled : slices.flatten = printAll parsed) :
    slices = parsed.map print := by
  induction slices generalizing parsed with
  | nil =>
      cases parsed with
      | nil => rfl
      | cons first others => simp [printAll, print] at spelled
  | cons slice rest ih =>
      obtain ⟨body, rfl, bracket⟩ := cut slice List.mem_cons_self
      cases parsed with
      | nil => simp [printAll] at spelled
      | cons first others =>
          have no_other := other_not_printed (first :: others)
          have no_semicolon : .semicolon ∉ body := by
            intro h
            apply no_other
            rw [← spelled]
            simp [bracket h]
          have joined : body ++ .semicolon :: rest.flatten =
              printBody first ++ .semicolon :: printAll others := by
            simpa [printAll, print] using spelled
          obtain ⟨rfl, tail⟩ := split_at_first no_semicolon (printBody_tokens first).1 joined
          rw [ih (fun s h => cut s (List.mem_cons_of_mem _ h)) tail]
          rfl

/-- Error index to declaration: when the tokens of the rebuilt buffer are those
of its cut slices and the buffer parses, there is one slice per parsed
declaration, slice `i` alone parses to declaration `i`, and every collected
error at index `i` is an error of that declaration: it names a dimension that
slice declares, a dimension that slice refers to, or the axis it declares. -/
theorem error_index_is_its_slice {slices : List (List Token)} (cut : ∀ s ∈ slices, Cut s)
    {parsed : List Parsed} {rest : List Token} (read : parse slices.flatten = .ok parsed rest) :
    slices.length = parsed.length ∧
      ∀ error ∈ collectErrors (parsed.map toDecl), ∃ index slice own,
        slices[index]? = some slice ∧ parse slice = .ok [own] [] ∧
          ((∃ name, error = .duplicateDimension name index ∧ own = .dimension name) ∨
            (∃ axis mode name, error = .unknownDimension name index ∧
              own = .axis axis mode (.named name)) ∨
            (∃ name mode dimension, error = .duplicateAxis name index ∧
              own = .axis name mode dimension)) := by
  obtain ⟨_, spelled, printable⟩ := parse_iff_print.mp read
  have eq := slices_are_declarations cut spelled
  refine ⟨by rw [eq, List.length_map], fun error member => ?_⟩
  have own_slice : ∀ (index : Nat) (own : Parsed), parsed[index]? = some own →
      slices[index]? = some (print own) ∧ parse (print own) = .ok [own] [] := by
    intro index own h
    refine ⟨by rw [eq, List.getElem?_map, h]; rfl, ?_⟩
    have one : printAll [own] = print own := by simp [printAll]
    rw [← one]
    exact parse_print (fun p hp =>
      List.mem_singleton.mp hp ▸ printable own (List.mem_of_getElem? h))
  have at_index : ∀ (index : Nat) (decl : Decl), (parsed.map toDecl)[index]? = some decl →
      ∃ own, parsed[index]? = some own ∧ toDecl own = decl := by
    intro index decl h
    rw [List.getElem?_map] at h
    exact Option.map_eq_some_iff.mp h
  rcases collected_errors_are_invalid_declarations _ error member with
    ⟨index, name, rfl, h, _⟩ | ⟨index, axis, h, ⟨name, rfl, named, _⟩ | ⟨rfl, _⟩⟩
  · obtain ⟨own, hown, hdecl⟩ := at_index _ _ h
    refine ⟨index, _, own, (own_slice _ _ hown).1, (own_slice _ _ hown).2, .inl ⟨name, rfl, ?_⟩⟩
    cases own with
    | dimension _ => cases hdecl; rfl
    | axis _ _ _ => cases hdecl
  · obtain ⟨own, hown, hdecl⟩ := at_index _ _ h
    refine ⟨index, _, own, (own_slice _ _ hown).1, (own_slice _ _ hown).2, .inr (.inl ?_)⟩
    cases own with
    | dimension _ => cases hdecl
    | axis axis mode dimension =>
        cases hdecl
        simp only at named
        exact ⟨axis, mode, name, rfl, by rw [named]⟩
  · obtain ⟨own, hown, hdecl⟩ := at_index _ _ h
    refine ⟨index, _, own, (own_slice _ _ hown).1, (own_slice _ _ hown).2, .inr (.inr ?_)⟩
    cases own with
    | dimension _ => cases hdecl
    | axis axis mode dimension => cases hdecl; exact ⟨axis, mode, dimension, rfl, rfl⟩

/-! ### The offsets recorded for the slices

`frontend.rs` appends each declaration's own bytes to one buffer, with a newline
before every slice but the first, and records where each slice starts and ends. -/

section Buffer

variable {Byte : Type}

/-- One turn of the Rust loop over the buffer and the recorded slices. -/
def push (newline : Byte) (state : List Byte × List (Nat × Nat)) (text : List Byte) :
    List Byte × List (Nat × Nat) :=
  let buffer := if state.1.isEmpty then state.1 else state.1 ++ [newline]
  (buffer ++ text, state.2 ++ [(buffer.length, (buffer ++ text).length)])

def rebuild (newline : Byte) (texts : List (List Byte)) : List Byte × List (Nat × Nat) :=
  texts.foldl (push newline) ([], [])

theorem push_grows (newline : Byte) (state : List Byte × List (Nat × Nat)) (text : List Byte) :
    state.1 <+: (push newline state text).1 := by
  unfold push
  by_cases h : state.1.isEmpty
  · simp [h]
  · simp only [h, Bool.false_eq_true, ite_false, List.append_assoc]
    exact List.prefix_append _ _

theorem pushes_grow (newline : Byte) (texts : List (List Byte))
    (state : List Byte × List (Nat × Nat)) :
    state.1 <+: (texts.foldl (push newline) state).1 ∧
      state.2 <+: (texts.foldl (push newline) state).2 := by
  induction texts generalizing state with
  | nil => exact ⟨List.prefix_rfl, List.prefix_rfl⟩
  | cons text rest ih =>
      have := ih (push newline state text)
      exact ⟨(push_grows newline state text).trans this.1,
        (List.prefix_append _ _).trans this.2⟩

theorem getElem?_of_prefix {α : Type} {first last : List α} (h : first <+: last) {index : Nat}
    {value : α} (at_index : first[index]? = some value) : last[index]? = some value := by
  obtain ⟨tail, rfl⟩ := h
  rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp at_index).1, at_index]

theorem pushes_slice (newline : Byte) (texts : List (List Byte))
    (state : List Byte × List (Nat × Nat)) (index : Nat) (text : List Byte)
    (at_index : texts[index]? = some text) :
    ∃ before after, (texts.foldl (push newline) state).1 = before ++ text ++ after ∧
      state.1.length ≤ before.length ∧
      (texts.foldl (push newline) state).2[state.2.length + index]? =
        some (before.length, before.length + text.length) := by
  induction texts generalizing state index with
  | nil => simp at at_index
  | cons first rest ih =>
      cases index with
      | zero =>
          simp only [List.getElem?_cons_zero, Option.some.injEq] at at_index
          subst at_index
          obtain ⟨⟨after, grown⟩, slices⟩ := pushes_grow newline rest (push newline state first)
          refine ⟨if state.1.isEmpty then state.1 else state.1 ++ [newline], after, ?_, ?_, ?_⟩
          · rw [List.foldl_cons, ← grown]; rfl
          · split <;> simp
          · rw [List.foldl_cons]
            refine getElem?_of_prefix slices ?_
            simp [push]
      | succ index =>
          obtain ⟨before, after, buffer, later, slice⟩ :=
            ih (push newline state first) index (by simpa using at_index)
          refine ⟨before, after, buffer,
            Nat.le_trans (push_grows newline state first).length_le later, ?_⟩
          rw [List.foldl_cons, ← slice]
          congr 1
          simp [push]; omega

theorem pushes_length (newline : Byte) (texts : List (List Byte))
    (state : List Byte × List (Nat × Nat)) :
    (texts.foldl (push newline) state).2.length = state.2.length + texts.length := by
  induction texts generalizing state with
  | nil => rfl
  | cons first rest ih => rw [List.foldl_cons, ih]; simp [push]; omega

/-- One slice is recorded per declaration, and the offsets of slice `index` cut
that declaration's own text out of the buffer. -/
theorem rebuild_slice (newline : Byte) (texts : List (List Byte)) :
    (rebuild newline texts).2.length = texts.length ∧
      ∀ (index : Nat) (text : List Byte), texts[index]? = some text → ∃ start stop,
        (rebuild newline texts).2[index]? = some (start, stop) ∧
          stop = start + text.length ∧
          ((rebuild newline texts).1.drop start).take (stop - start) = text := by
  refine ⟨by rw [rebuild, pushes_length]; simp, fun index text h => ?_⟩
  obtain ⟨before, after, buffer, _, slice⟩ := pushes_slice newline texts ([], []) index text h
  refine ⟨before.length, before.length + text.length, ?_, rfl, ?_⟩
  · simpa [rebuild] using slice
  · rw [rebuild, buffer]; simp

/-- `map_index_span`'s search: the first slice that contains the offset. -/
def locate (slices : List (Nat × Nat)) (offset : Nat) : Option Nat :=
  slices.findIdx? (fun slice => slice.1 ≤ offset && offset < slice.2)

/-- Recorded slices are in order and end inside the buffer. -/
def Ordered (state : List Byte × List (Nat × Nat)) : Prop :=
  state.2.Pairwise (fun first second => first.2 ≤ second.1) ∧
    ∀ slice ∈ state.2, slice.2 ≤ state.1.length

theorem pushes_ordered (newline : Byte) (texts : List (List Byte))
    (state : List Byte × List (Nat × Nat)) (ordered : Ordered state) :
    Ordered (texts.foldl (push newline) state) := by
  induction texts generalizing state with
  | nil => exact ordered
  | cons text rest ih =>
      refine ih _ ⟨?_, ?_⟩
      · refine List.pairwise_append.mpr ⟨ordered.1, by simp, fun slice h last hl => ?_⟩
        rw [List.mem_singleton] at hl
        subst hl
        refine Nat.le_trans (ordered.2 slice h) ?_
        simp only
        split <;> simp
      · intro slice h
        rcases List.mem_append.mp h with h | h
        · exact Nat.le_trans (ordered.2 slice h) (push_grows newline state text).length_le
        · rw [List.mem_singleton] at h
          subst h
          exact Nat.le_refl _

/-- An offset inside slice `index` is looked up in slice `index`, and the byte
there is the declaration's own byte. So a parse error inside a slice is reported
at the same byte of the same declaration. -/
theorem locate_slice (newline : Byte) (texts : List (List Byte)) (index : Nat)
    (text : List Byte) (at_index : texts[index]? = some text) (offset : Nat)
    (inside : offset < text.length) :
    ∃ start, (rebuild newline texts).2[index]? = some (start, start + text.length) ∧
      locate (rebuild newline texts).2 (start + offset) = some index ∧
      (rebuild newline texts).1[start + offset]? = text[offset]? := by
  obtain ⟨before, after, buffer, _, slice⟩ := pushes_slice newline texts ([], []) index text at_index
  have slice : (rebuild newline texts).2[index]? =
      some (before.length, before.length + text.length) := by simpa [rebuild] using slice
  have ordered : Ordered (rebuild newline texts) :=
    pushes_ordered newline texts ([], []) ⟨List.Pairwise.nil, by simp⟩
  refine ⟨before.length, slice, ?_, ?_⟩
  · obtain ⟨hlt, hget⟩ := List.getElem?_eq_some_iff.mp slice
    refine List.findIdx?_eq_some_iff_getElem.mpr ⟨hlt, by simp [hget, inside], ?_⟩
    intro j hj
    have := List.pairwise_iff_getElem.mp ordered.1 j index (Nat.lt_trans hj hlt) hlt hj
    rw [hget] at this
    simp only at this
    simp only [Bool.and_eq_true, decide_eq_true_eq, not_and, Nat.not_lt]
    omega
  · rw [rebuild, buffer, List.append_assoc, List.getElem?_append_right (Nat.le_add_right _ _),
      Nat.add_sub_cancel_left, List.getElem?_append_left inside]

end Buffer

/-! ### The shared vectors

A row is a list of `Lexeme`s: the grammar's words, three names and the symbols.
`reading` runs `parse` and `collectErrors` on their tokens and reads the names
back, so a row compares what was parsed, modes included, and not only whether. -/

inductive Lexeme where
  | dimension | quant | axis | Idx | Ordered | credit | live | cost | total | peak | Count
  | x | y | z
  | colon | semicolon | plus | less | greater | dot | other
  deriving DecidableEq, Repr

def token : Lexeme → Token
  | .dimension => .word "dimension" | .quant => .word "quant" | .axis => .word "axis"
  | .Idx => .word "Idx" | .Ordered => .word "Ordered" | .credit => .word "credit"
  | .live => .word "live" | .cost => .word "cost" | .total => .word "total"
  | .peak => .word "peak" | .Count => .word "Count"
  | .x => .word "x" | .y => .word "y" | .z => .word "z"
  | .colon => .colon | .semicolon => .semicolon | .plus => .plus | .less => .less
  | .greater => .greater | .dot => .dot | .other => .other

def words : List Lexeme :=
  [.dimension, .quant, .axis, .Idx, .Ordered, .credit, .live, .cost, .total, .peak, .Count,
    .x, .y, .z]

/-- The word spelled `text`; `other` for a text no lexeme has. -/
def lexeme (text : String) : Lexeme :=
  (words.find? (fun word => token word == .word text)).getD .other

theorem lexeme_token : ∀ word ∈ words, ∀ text, token word = .word text → lexeme text = word := by
  intro word member text spelled
  simp only [words, List.mem_cons, List.not_mem_nil, or_false] at member
  rcases member with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
    rfl <;> (cases spelled; decide)

inductive ReadDecl where
  | dimension (name : Lexeme)
  | named (name : Lexeme) (mode : Mode) (reference : Lexeme)
  | count (name : Lexeme) (mode : Mode) (nominal : Lexeme)
  deriving DecidableEq, Repr

inductive ReadError where
  | duplicateDimension (name : Lexeme) (index : Nat)
  | unknownDimension (name : Lexeme) (index : Nat)
  | duplicateAxis (name : Lexeme) (index : Nat)
  deriving DecidableEq, Repr

inductive Reading where
  /-- The parser stopped at this token; the number of tokens means at the end. -/
  | refused (position : Nat)
  | read (decls : List ReadDecl) (errors : List ReadError)
  deriving DecidableEq, Repr

def readDecl : Parsed → ReadDecl
  | .dimension name => .dimension (lexeme name)
  | .axis name mode (.named reference) => .named (lexeme name) mode (lexeme reference)
  | .axis name mode (.count nominal) => .count (lexeme name) mode (lexeme nominal)

def readError : DeclError → ReadError
  | .duplicateDimension name index => .duplicateDimension (lexeme name) index
  | .unknownDimension name index => .unknownDimension (lexeme name) index
  | .duplicateAxis name index => .duplicateAxis (lexeme name) index

/-- The function the shared vectors evaluate. -/
def reading (lexemes : List Lexeme) : Reading :=
  match parse (lexemes.map token) with
  | .fail rest => .refused (lexemes.length - rest.length)
  | .ok parsed _ => .read (parsed.map readDecl) ((collectErrors (parsed.map toDecl)).map readError)

/-- A row reads as a declaration list without errors exactly when `check`
accepts its tokens. -/
theorem reading_accepted_iff (lexemes : List Lexeme) :
    (∃ decls, reading lexemes = .read decls []) ↔ check (lexemes.map token) = .accepted := by
  rw [accepted_iff_parses_without_errors, reading]
  constructor
  · rintro ⟨decls, h⟩
    split at h
    · cases h
    next parsed rest read =>
      obtain ⟨rfl, _, _⟩ := parse_iff_print.mp read
      simp only [Reading.read.injEq, List.map_eq_nil_iff] at h
      exact ⟨parsed, read, h.2⟩
  · rintro ⟨parsed, read, none⟩
    exact ⟨parsed.map readDecl, by simp only [read, none, List.map_nil]⟩

/-- A row is refused at a position exactly when `check` refuses its tokens there. -/
theorem reading_refused_iff (lexemes : List Lexeme) (position : Nat) :
    reading lexemes = .refused position ↔
      check (lexemes.map token) = .refused position := by
  unfold reading check
  split
  · simp
  · split <;> simp

end QCore.AxisDeclarationGrammar

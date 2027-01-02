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

import QCore.ScalarRouteExitEdge

namespace QCore.ScalarRouteZeroSpellings

/-! Card `SCALAR-ROUTE-ZERO-SPELLINGS`: canonical C11 integer and character
literal zero spellings on the scalar value route, distinct from
`CONSTANT-DO-WHILE-ZERO-SPELLINGS`.

This module models the scalar value route's zero-spelling predicate
(`is_c11_integer_zero`, `is_c11_null_char_literal`, `is_c11_zero_literal`,
and `is_null_constant` in `crates/qcore-c-gateway/src/legacy_token_shapes.rs`)
and proves:

1. **Soundness**: every token admitted by `isC11ZeroLiteral` parses as a pure
   C11 §6.4.4.1 integer constant or §6.4.4.4 character constant whose exact
   integer value is `0`.
2. **Monotonicity over the legacy predicate**: every token list admitted by
   the pre-card `legacyIsNullConstant` (`NULL`, `nullptr`, `0`, `(void *)0`)
   is still admitted by `isNullConstant`.
3. **Canonical completeness**: all canonical C11 zero spellings (`0`, `0u`,
   `0U`, `0l`, `0L`, `0ul`, `0UL`, `0ll`, `0LL`, `0ull`, `0ULL`, `0x0`, `0X0`,
   `00`, `'\0'`, `'\00'`, `'\000'`, `'\x0'`, `'\x00'`, and `(void *)` casts of
   them) are admitted.
4. **Fail-closed rejection**: non-zero integer literals, floating-point
   literals, non-zero character literals (`'0'`, `'a'`, `'\1'`, `'\0000'`),
   string literals (`"\0"`, `"__qcore_literal__"`), malformed integer tokens
   (`0x`, `0lL`, `0uu`, `0lll`, `0b0`), identifiers, arithmetic expressions
   (`1 - 1`, `0 + 0`, `-0`), and call expressions are all rejected.
5. **Decoupling from `CONSTANT-DO-WHILE-ZERO-SPELLINGS`**: `conditionIsLiteralZero`
   (single token `"0"`) is a distinct predicate that does not move when
   `isNullConstant` is widened.
6. **Safety under `ScalarRouteExitEdge`**: even when a newly admitted zero
   spelling binds `knownNull` at a loop header, `ScalarRouteExitEdge.propagates`
   still retains the loop exit edge, so widening zero spellings cannot create
   a false `Safe` via exit-edge deletion.
-/

/-! ### C11 §6.4.4.1 integer suffixes and integer constant zero -/

/-- Exact 23-element table of C11 §6.4.4.1 `integer-suffix` spellings
(empty suffix included; mixed-case `lL` / `Ll` excluded). -/
def c11IntegerSuffixes : List String :=
  [ "", "u", "U", "l", "L", "ll", "LL",
    "ul", "uL", "Ul", "UL", "lu", "lU", "Lu", "LU",
    "ull", "uLL", "Ull", "ULL", "llu", "llU", "LLu", "LLU" ]

def isC11IntegerSuffix (s : String) : Bool :=
  c11IntegerSuffixes.contains s

/-- Split a character list into leading `'0'`s and the remaining characters. -/
def splitLeadingZeros : List Char → Nat × List Char
  | '0' :: rest =>
      let (n, tail) := splitLeadingZeros rest
      (n + 1, tail)
  | cs => (0, cs)

/-- Card `SCALAR-ROUTE-ZERO-SPELLINGS`: whether `token` is a canonical
C11 §6.4.4.1 integer constant whose value is `0`. -/
def isC11IntegerZero (token : String) : Bool :=
  match token.toList with
  | '0' :: 'x' :: rest | '0' :: 'X' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      zeros > 0 && isC11IntegerSuffix (String.ofList tail)
  | cs =>
      let (zeros, tail) := splitLeadingZeros cs
      zeros > 0 && isC11IntegerSuffix (String.ofList tail)

/-! ### C11 §6.4.4.4 character constant zero -/

/-- Card `SCALAR-ROUTE-ZERO-SPELLINGS`: whether `token` is a canonical
C11 §6.4.4.4 zero character constant (`'\0'`, `'\00'`, `'\000'`, `'\x0'`,
`'\x00'`, …). -/
def isC11NullCharLiteral (token : String) : Bool :=
  match token.toList with
  | '\'' :: '\\' :: 'x' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      zeros ≥ 1 && tail == ['\'']
  | '\'' :: '\\' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      (1 ≤ zeros && zeros ≤ 3) && tail == ['\'']
  | _ => false

/-- Combined single-token C11 zero literal recognizer. -/
def isC11ZeroLiteral (token : String) : Bool :=
  isC11IntegerZero token || isC11NullCharLiteral token

/-! ### Semantic value model and soundness -/

/-- Pure C11 literal classification for the scalar value route. -/
inductive C11ZeroKind where
  | octalOrDecimalZero (digits : Nat) (suffix : String)
  | hexZero (digits : Nat) (suffix : String)
  | octalCharZero (digits : Nat)
  | hexCharZero (digits : Nat)
  deriving DecidableEq, Repr

/-- Every classified C11 zero literal has exact integer value `0`. -/
def C11ZeroKind.value : C11ZeroKind → Nat
  | .octalOrDecimalZero _ _ => 0
  | .hexZero _ _ => 0
  | .octalCharZero _ => 0
  | .hexCharZero _ => 0

/-- Parse a token into its C11 zero-literal witness, if valid. -/
def parseC11Zero (token : String) : Option C11ZeroKind :=
  match token.toList with
  | '0' :: 'x' :: rest | '0' :: 'X' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      let sfx := String.ofList tail
      if zeros > 0 && isC11IntegerSuffix sfx then
        some (.hexZero zeros sfx)
      else
        none
  | '\'' :: '\\' :: 'x' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      if zeros ≥ 1 && tail == ['\''] then
        some (.hexCharZero zeros)
      else
        none
  | '\'' :: '\\' :: rest =>
      let (zeros, tail) := splitLeadingZeros rest
      if (1 ≤ zeros && zeros ≤ 3) && tail == ['\''] then
        some (.octalCharZero zeros)
      else
        none
  | cs =>
      let (zeros, tail) := splitLeadingZeros cs
      let sfx := String.ofList tail
      if zeros > 0 && isC11IntegerSuffix sfx then
        some (.octalOrDecimalZero zeros sfx)
      else
        none

/-- Soundness: every token accepted by `isC11ZeroLiteral` parses to a C11
zero-literal witness whose exact integer value is `0`. -/
theorem isC11ZeroLiteral_sound (token : String)
    (h : isC11ZeroLiteral token = true) :
    ∃ k : C11ZeroKind, parseC11Zero token = some k ∧ k.value = 0 := by
  unfold isC11ZeroLiteral isC11IntegerZero isC11NullCharLiteral at h
  unfold parseC11Zero
  cases hcs : token.toList with
  | nil =>
      simp [hcs, splitLeadingZeros] at h
  | cons c1 r1 =>
      by_cases h0 : c1 = '0'
      · subst h0
        cases r1 with
        | nil =>
            simp [splitLeadingZeros, isC11IntegerSuffix, c11IntegerSuffixes, C11ZeroKind.value]
        | cons c2 r2 =>
            by_cases hx : c2 = 'x'
            · subst hx
              simp [hcs] at h ⊢
              exact ⟨.hexZero (splitLeadingZeros r2).1 (String.ofList (splitLeadingZeros r2).2),
                by simp [h], rfl⟩
            · by_cases hX : c2 = 'X'
              · subst hX
                simp [hcs] at h ⊢
                exact ⟨.hexZero (splitLeadingZeros r2).1 (String.ofList (splitLeadingZeros r2).2),
                  by simp [h], rfl⟩
              · simp [hcs, hx, hX, splitLeadingZeros] at h ⊢
                exact ⟨.octalOrDecimalZero ((splitLeadingZeros (c2 :: r2)).1 + 1)
                  (String.ofList (splitLeadingZeros (c2 :: r2)).2), by simp [h], rfl⟩
      · by_cases hq : c1 = '\''
        · subst hq
          cases r1 with
          | nil => simp [hcs, splitLeadingZeros] at h
          | cons c2 r2 =>
              by_cases hbs : c2 = '\\'
              · subst hbs
                cases r2 with
                | nil => simp [hcs, splitLeadingZeros] at h
                | cons c3 r3 =>
                    by_cases hx : c3 = 'x'
                    · subst hx
                      simp [hcs, splitLeadingZeros] at h ⊢
                      exact ⟨.hexCharZero (splitLeadingZeros r3).1, by simp [h], rfl⟩
                    · simp [hcs, splitLeadingZeros, hx] at h ⊢
                      exact ⟨.octalCharZero (splitLeadingZeros (c3 :: r3)).1,
                        by simp [h], rfl⟩
              · simp [hcs, splitLeadingZeros, hbs] at h
        · simp [hcs, splitLeadingZeros, h0, hq] at h

/-! ### Token-list null constant predicate and monotonicity -/

/-- Whether a token list is wrapped in a single balanced outer `(` … `)` pair
whose opening `(` matches the final `)` (matching `strip_outer_parens_in`). -/
def isEnclosedByParensAux (depth : Nat) : List String → Bool
  | [] => false
  | [")"] => depth == 1
  | "(" :: rest => isEnclosedByParensAux (depth + 1) rest
  | ")" :: rest =>
      if depth ≤ 1 then false else isEnclosedByParensAux (depth - 1) rest
  | _ :: rest => isEnclosedByParensAux depth rest

def isEnclosedByParens : List String → Bool
  | "(" :: rest => isEnclosedByParensAux 1 rest
  | _ => false

/-- Strip balanced enclosing outer parentheses, bounded by fuel. -/
def stripOuterParens : Nat → List String → List String
  | 0, toks => toks
  | n + 1, toks =>
      if isEnclosedByParens toks then
        match toks with
        | "(" :: rest =>
            match rest.reverse with
            | ")" :: innerRev => stripOuterParens n innerRev.reverse
            | _ => toks
        | _ => toks
      else
        toks

/-- Pre-card `is_null_constant`: `NULL`, `nullptr`, `0`, or `(void *)0`. -/
def legacyIsNullConstant (tokens : List String) : Bool :=
  let toks := stripOuterParens tokens.length tokens
  match toks with
  | ["NULL"] | ["nullptr"] | ["0"] => true
  | "(" :: "void" :: "*" :: ")" :: rest =>
      stripOuterParens rest.length rest == ["0"]
  | _ => false

/-- Card `SCALAR-ROUTE-ZERO-SPELLINGS` `is_null_constant`: `NULL`, `nullptr`,
any canonical C11 zero literal, or `(void *)` cast of one. -/
def isNullConstant (tokens : List String) : Bool :=
  let toks := stripOuterParens tokens.length tokens
  match toks with
  | [t] => t == "NULL" || t == "nullptr" || isC11ZeroLiteral t
  | "(" :: "void" :: "*" :: ")" :: rest =>
      match stripOuterParens rest.length rest with
      | [t] => isC11ZeroLiteral t
      | _ => false
  | _ => false

/-- Helper: `"0"` is a C11 zero literal. -/
theorem zero_is_c11_zero_literal : isC11ZeroLiteral "0" = true := by decide

/-- Monotonicity: every token list admitted by the legacy predicate is still
admitted by the extended predicate. -/
theorem legacy_implies_extended (tokens : List String)
    (h : legacyIsNullConstant tokens = true) :
    isNullConstant tokens = true := by
  unfold legacyIsNullConstant at h
  unfold isNullConstant
  generalize stripOuterParens tokens.length tokens = toks at h ⊢
  dsimp only at h ⊢
  split at h
  · decide
  · decide
  · decide
  · rename_i rest
    have hEq : stripOuterParens rest.length rest = ["0"] := eq_of_beq h
    simp [hEq, zero_is_c11_zero_literal]
  · simp at h

/-! ### Canonical completeness -/

theorem canonical_integer_zeros_admitted :
    ["0", "0u", "0U", "0l", "0L", "0ul", "0UL", "0uL", "0Ul",
     "0lu", "0LU", "0lU", "0Lu", "0ll", "0LL", "0ull", "0ULL",
     "0uLL", "0Ull", "0llu", "0LLU", "0llU", "0LLu",
     "00", "000", "00u", "00L", "00ULL",
     "0x0", "0X0", "0x00", "0X0000",
     "0x0u", "0x0U", "0x0l", "0x0L", "0x0ul", "0x0UL",
     "0x0ll", "0x0LL", "0x0ull", "0x0ULL"].all isC11ZeroLiteral = true := by
  decide

theorem canonical_char_zeros_admitted :
    ["'\\0'", "'\\00'", "'\\000'", "'\\x0'", "'\\x00'"].all isC11ZeroLiteral = true := by
  decide

theorem void_ptr_cast_zeros_admitted :
    ([["(", "void", "*", ")", "0L"],
      ["(", "void", "*", ")", "0x0"],
      ["(", "void", "*", ")", "0ULL"],
      ["(", "void", "*", ")", "'\\0'"],
      ["(", "(", "void", "*", ")", "(", "0u", ")", ")"]].all isNullConstant) = true := by
  decide

/-! ### Fail-closed negative controls -/

theorem non_zero_integers_rejected :
    ["1", "1u", "01", "01L", "0x1", "0X10", "0x0a", "0x0f", "42"].all
      (fun t => !isC11ZeroLiteral t) = true := by
  decide

theorem floats_rejected :
    ["0.0", "0.0f", "0.0L", "0e0", "0E0", "0x0p0", "0f"].all
      (fun t => !isC11ZeroLiteral t) = true := by
  decide

theorem non_zero_chars_and_strings_rejected :
    ["'0'", "'a'", "'\\1'", "'\\x01'", "'\\0000'", "'\\0a'", "'\\X0'",
     "'\\x'", "''", "\"\\0\"", "\"\"", "__qcore_literal__"].all
      (fun t => !isC11ZeroLiteral t) = true := by
  decide

theorem malformed_and_non_c11_tokens_rejected :
    ["", "0x", "0X", "0xu", "0lL", "0Ll", "0ulL", "0uu", "0lll",
     "0b0", "0B0", "zero", "flag", "NULL"].all
      (fun t => !isC11ZeroLiteral t) = true := by
  decide

theorem compound_and_side_effecting_expressions_rejected :
    ([["1", "-", "1"],
      ["0", "+", "0"],
      ["-", "0"],
      ["+", "0"],
      ["0", ".", "0"],
      ["f", "(", ")"],
      ["flag", "+", "+"],
      ["zero"]].all (fun ts => !isNullConstant ts)) = true := by
  decide

/-! ### Decoupling from `CONSTANT-DO-WHILE-ZERO-SPELLINGS` -/

/-- `condition_is_literal_zero` (`CONSTANT-DO-WHILE-ZERO-SPELLINGS`): matches
only the single literal token `"0"`. -/
def conditionIsLiteralZero (tokens : List String) : Bool :=
  tokens == ["0"]

/-- The two predicates are strictly distinct: `isNullConstant` admits `"0u"`,
`"0x0"`, `"'\\0'"`, `"NULL"`, etc., while `conditionIsLiteralZero` rejects all
of them. -/
theorem decoupled_from_constant_do_while :
    isNullConstant ["0u"] = true ∧ conditionIsLiteralZero ["0u"] = false ∧
    isNullConstant ["0x0"] = true ∧ conditionIsLiteralZero ["0x0"] = false ∧
    isNullConstant ["'\\0'"] = true ∧ conditionIsLiteralZero ["'\\0'"] = false := by
  decide

/-! ### Safety interaction with `ScalarRouteExitEdge` -/

/-- Even when a newly admitted C11 zero spelling (`0x0`, `0u`, `0L`, `00`,
`'\0'`) binds `knownNull` at an inverted loop header and causes the value route
to classify the exit edge as `infeasible`, `ScalarRouteExitEdge.propagates`
still retains the exit edge. Widening zero spellings on the scalar value route
therefore cannot introduce a false `Safe` via exit-edge deletion. -/
theorem widened_zero_spelling_never_removes_loop_exit_edge
    (token : String) (_hzero : isC11ZeroLiteral token = true)
    (h : QCore.ScalarRouteExitEdge.Header) (e : Nat)
    (hx : h.loopExitEdge = some e) (hlt : e < h.edgeCount) :
    QCore.ScalarRouteExitEdge.propagates h e :=
  QCore.ScalarRouteExitEdge.the_exit_edge_is_never_removed h e hx hlt

end QCore.ScalarRouteZeroSpellings

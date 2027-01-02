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

import QCore.ConstantDoWhile

namespace QCore.ConstantDoWhileZeroSpellings

/-! Card `CONSTANT-DO-WHILE-ZERO-SPELLINGS`: canonical C11 integer and character
literal zero spellings (and balanced parenthesized forms) for the constant
`do … while (<zero>)` rule.

Mirrors `is_c11_integer_suffix`, `is_literal_zero_spelling`, and
`condition_is_literal_zero` in `crates/qcore-c-gateway/src/legacy_token_shapes.rs`,
and composes with `QCore.ConstantDoWhile`.

What is proved:
1. **Soundness (`conditionIsLiteralZero_sound`)**: every token stream admitted by
   `conditionIsLiteralZero` belongs to the inductive grammar `DenotesC11LiteralZero`
   of canonical C11 integer/character literal zero expressions (optionally wrapped
   in balanced outer parentheses), which evaluate to `0` by C11 §6.4.4.1 / §6.4.4.4
   and therefore execute the `do`-`while` body exactly once (C11 §6.8.5.2).
2. **CFG conservativity & exit preservation**: for every token stream `ts`,
   `classifyCondition ts` admits a subset of `BackEdgeAdmits` and never removes
   the loop's exit edge (`continuation`).
3. **Fail-closed refusal**: empty streams, unbalanced parentheses, multi-token
   expressions (including `(0) + (0)`, `1 - 1`, `0.0`, `-0`, calls), non-zero
   integer/character literals (`1`, `01`, `0x1`, `'a'`, `'0'`, `'\1'`), floats
   (`0e0`, `0x0p0`), identifiers (`x`, `ZERO`), digitless hex prefixes (`0x`, `0X`),
   and invalid suffixes (`0lL`, `0uu`, `0f`) are all strictly refused.
4. **Concrete positive witnesses**: every canonical zero spelling named by the
   card is proved admitted.
-/

/-- Canonical C11 §6.4.4.1 integer suffixes (all 23 legal forms; mixed-case
`lL`/`Ll` is invalid in C11 and refused). -/
def isC11IntSuffix (s : String) : Bool :=
  match s with
  | "" | "u" | "U" | "l" | "L" | "ll" | "LL"
  | "ul" | "uL" | "Ul" | "UL" | "lu" | "lU" | "Lu" | "LU"
  | "ull" | "uLL" | "Ull" | "ULL" | "llu" | "llU" | "LLu" | "LLU" => true
  | _ => false

/-- Hexadecimal integer zero spelling: `0x` or `0X`, one or more `'0'` digits,
and a valid C11 integer suffix. -/
def isHexZeroChars : List Char → Bool
  | '0' :: 'x' :: rest | '0' :: 'X' :: rest =>
    let zeros := rest.takeWhile (· == '0')
    let suffix := rest.dropWhile (· == '0')
    decide (zeros.length ≥ 1) && isC11IntSuffix (String.ofList suffix)
  | _ => false

/-- Decimal or octal integer zero spelling: one or more `'0'` digits and a
valid C11 integer suffix. -/
def isDecOctZeroChars : List Char → Bool
  | '0' :: rest =>
    let suffix := rest.dropWhile (· == '0')
    isC11IntSuffix (String.ofList suffix)
  | _ => false

/-- Canonical NUL character literal `'\0'`. -/
def isCharZeroSpelling (s : String) : Bool :=
  s == "'\\0'"

/-- Single-token canonical C11 literal zero classifier, mirroring
`is_literal_zero_spelling` in `legacy_token_shapes.rs`. -/
def isLiteralZeroSpelling (s : String) : Bool :=
  isCharZeroSpelling s || isHexZeroChars s.toList || isDecOctZeroChars s.toList

/-- Balance check for the interior of an outer `(` … `)` pair: ensures no `)`
closes the outer `(` early and every inner `(` is closed. -/
def balancedInner (depth : Nat) : List String → Bool
  | [] => depth == 0
  | "(" :: xs => balancedInner (depth + 1) xs
  | ")" :: xs =>
    match depth with
    | 0 => false
    | d + 1 => balancedInner d xs
  | _ :: xs => balancedInner depth xs

/-- Strip one layer of balanced outer parentheses when `tokens` is wrapped in a
single matching outer `(` … `)` pair. -/
def stripOneParenLayer (tokens : List String) : Option (List String) :=
  match tokens with
  | "(" :: rest =>
    match rest.reverse with
    | ")" :: innerRev =>
      let inner := innerRev.reverse
      if balancedInner 0 inner then some inner else none
    | _ => none
  | _ => none

theorem stripOneParenLayer_spec {tokens inner : List String}
    (h : stripOneParenLayer tokens = some inner) :
    tokens = "(" :: inner ++ [")"] := by
  unfold stripOneParenLayer at h
  cases tokens with
  | nil => simp at h
  | cons head rest =>
    by_cases hHead : head = "("
    · subst hHead
      simp only at h
      cases hRev : rest.reverse with
      | nil => simp [hRev] at h
      | cons last innerRev =>
        by_cases hLast : last = ")"
        · subst hLast
          simp only [hRev] at h
          by_cases hBal : balancedInner 0 innerRev.reverse = true
          · simp only [hBal, ↓reduceIte, Option.some.injEq] at h
            subst h
            have hRest : rest = innerRev.reverse ++ [")"] := by
              have hRev2 := congrArg List.reverse hRev
              simpa using hRev2
            rw [hRest]
            rfl
          · simp [hBal] at h
        · simp [hRev, hLast] at h
    · simp [hHead] at h

/-- Structurally recursive outer-parenthesis stripper, mirroring
`Token::strip_parentheses`. -/
def stripOuterParensAux : Nat → List String → List String
  | 0, tokens => tokens
  | fuel + 1, tokens =>
    match stripOneParenLayer tokens with
    | some inner => stripOuterParensAux fuel inner
    | none => tokens

/-- Strip arbitrarily nested balanced outer parentheses. -/
def stripOuterParens (tokens : List String) : List String :=
  stripOuterParensAux tokens.length tokens

/-- Controlling-expression classifier mirroring `condition_is_literal_zero` in
`crates/qcore-c-gateway/src/legacy_token_shapes.rs`. -/
def conditionIsLiteralZero (tokens : List String) : Bool :=
  match stripOuterParens tokens with
  | [tok] => isLiteralZeroSpelling tok
  | _ => false

/-- Bridge to `QCore.ConstantDoWhile.Condition`. -/
def classifyCondition (tokens : List String) : ConstantDoWhile.Condition :=
  if conditionIsLiteralZero tokens then .literalZero else .other

/-! ### Semantic grammar of canonical C11 literal zero expressions -/

/-- Inductive specification of canonical C11 literal zero controlling
expressions (C11 §6.4.4.1 integer constants of value 0, C11 §6.4.4.4 NUL
character constant `'\0'`, and balanced parenthesization per C11 §6.5.1). -/
inductive DenotesC11LiteralZero : List String → Prop where
  | charNul : DenotesC11LiteralZero ["'\\0'"]
  | decOctZero (n : Nat) (hn : n ≥ 1) (suf : String) (hs : isC11IntSuffix suf = true) :
      DenotesC11LiteralZero [String.ofList (List.replicate n '0' ++ suf.toList)]
  | hexZero (x : Char) (hx : x = 'x' ∨ x = 'X') (n : Nat) (hn : n ≥ 1)
      (suf : String) (hs : isC11IntSuffix suf = true) :
      DenotesC11LiteralZero [String.ofList ('0' :: x :: (List.replicate n '0' ++ suf.toList))]
  | parens {ts : List String} :
      DenotesC11LiteralZero ts → DenotesC11LiteralZero ("(" :: ts ++ [")"])

/-! ### Soundness proofs -/

private theorem takeWhile_eq_zero_replicate (cs : List Char) :
    cs.takeWhile (· == '0') = List.replicate (cs.takeWhile (· == '0')).length '0' := by
  induction cs with
  | nil => rfl
  | cons c rest ih =>
    by_cases hc : (c == '0') = true
    · have hceq : c = '0' := by simpa using hc
      subst hceq
      simp [List.takeWhile, List.replicate_succ]
      exact ih
    · simp [List.takeWhile, hc]

private theorem takeWhile_append_dropWhile (p : Char → Bool) (cs : List Char) :
    cs.takeWhile p ++ cs.dropWhile p = cs := by
  induction cs with
  | nil => rfl
  | cons c rest ih =>
    cases h : p c
    · simp [List.takeWhile, List.dropWhile, h]
    · simp [List.takeWhile, List.dropWhile, h, ih]

private theorem isHexZeroChars_sound {s : String} (h : isHexZeroChars s.toList = true) :
    DenotesC11LiteralZero [s] := by
  have hsEq : s = String.ofList s.toList := by simp
  cases hlist : s.toList with
  | nil => simp [isHexZeroChars, hlist] at h
  | cons c0 r0 =>
    cases r0 with
    | nil => simp [isHexZeroChars, hlist] at h
    | cons c1 rest =>
      by_cases hc0 : c0 = '0'
      · subst hc0
        by_cases hc1x : c1 = 'x'
        · subst hc1x
          rw [hlist] at h
          simp only [isHexZeroChars, Bool.and_eq_true, decide_eq_true_eq] at h
          obtain ⟨hlen, hsuf⟩ := h
          have hrep := takeWhile_eq_zero_replicate rest
          have hsplit := takeWhile_append_dropWhile (· == '0') rest
          have hrest :
              rest =
                List.replicate (rest.takeWhile (· == '0')).length '0' ++
                  (String.ofList (rest.dropWhile (· == '0'))).toList := by
            simp only [String.toList_ofList]
            rw [← hrep]
            exact hsplit.symm
          rw [hsEq, hlist, hrest]
          exact DenotesC11LiteralZero.hexZero 'x' (Or.inl rfl)
            (rest.takeWhile (· == '0')).length hlen
            (String.ofList (rest.dropWhile (· == '0'))) hsuf
        · by_cases hc1X : c1 = 'X'
          · subst hc1X
            rw [hlist] at h
            simp only [isHexZeroChars, Bool.and_eq_true, decide_eq_true_eq] at h
            obtain ⟨hlen, hsuf⟩ := h
            have hrep := takeWhile_eq_zero_replicate rest
            have hsplit := takeWhile_append_dropWhile (· == '0') rest
            have hrest :
                rest =
                  List.replicate (rest.takeWhile (· == '0')).length '0' ++
                    (String.ofList (rest.dropWhile (· == '0'))).toList := by
              simp only [String.toList_ofList]
              rw [← hrep]
              exact hsplit.symm
            rw [hsEq, hlist, hrest]
            exact DenotesC11LiteralZero.hexZero 'X' (Or.inr rfl)
              (rest.takeWhile (· == '0')).length hlen
              (String.ofList (rest.dropWhile (· == '0'))) hsuf
          · rw [hlist] at h
            simp [isHexZeroChars, hc1x, hc1X] at h
      · rw [hlist] at h
        simp [isHexZeroChars, hc0] at h

private theorem isDecOctZeroChars_sound {s : String} (h : isDecOctZeroChars s.toList = true) :
    DenotesC11LiteralZero [s] := by
  have hsEq : s = String.ofList s.toList := by simp
  cases hlist : s.toList with
  | nil => simp [isDecOctZeroChars, hlist] at h
  | cons c0 rest =>
    by_cases hc0 : c0 = '0'
    · subst hc0
      rw [hlist] at h
      simp only [isDecOctZeroChars] at h
      have hrep := takeWhile_eq_zero_replicate rest
      have hsplit := takeWhile_append_dropWhile (· == '0') rest
      have hrest :
          '0' :: rest =
            List.replicate ((rest.takeWhile (· == '0')).length + 1) '0' ++
              (String.ofList (rest.dropWhile (· == '0'))).toList := by
        rw [List.replicate_succ]
        simp only [List.cons_append, List.cons.injEq, true_and, String.toList_ofList]
        rw [← hrep]
        exact hsplit.symm
      rw [hsEq, hlist, hrest]
      exact DenotesC11LiteralZero.decOctZero
        ((rest.takeWhile (· == '0')).length + 1) (by omega)
        (String.ofList (rest.dropWhile (· == '0'))) h
    · rw [hlist] at h
      simp [isDecOctZeroChars, hc0] at h

/-- Soundness of the single-token literal zero classifier. -/
theorem isLiteralZeroSpelling_sound {s : String} (h : isLiteralZeroSpelling s = true) :
    DenotesC11LiteralZero [s] := by
  unfold isLiteralZeroSpelling at h
  simp only [Bool.or_eq_true] at h
  rcases h with (hChar | hHex) | hDec
  · unfold isCharZeroSpelling at hChar
    have hEq : s = "'\\0'" := by simpa using hChar
    rw [hEq]
    exact DenotesC11LiteralZero.charNul
  · exact isHexZeroChars_sound hHex
  · exact isDecOctZeroChars_sound hDec

/-- Parenthesis stripping preserves `DenotesC11LiteralZero` backwards. -/
theorem denotes_of_stripOuterParensAux :
    ∀ (fuel : Nat) (tokens : List String),
      DenotesC11LiteralZero (stripOuterParensAux fuel tokens) →
      DenotesC11LiteralZero tokens
  | 0, _, h => h
  | fuel + 1, tokens, h => by
    unfold stripOuterParensAux at h
    cases hStrip : stripOneParenLayer tokens with
    | none =>
      rw [hStrip] at h
      exact h
    | some inner =>
      rw [hStrip] at h
      have hInner := denotes_of_stripOuterParensAux fuel inner h
      rw [stripOneParenLayer_spec hStrip]
      exact DenotesC11LiteralZero.parens hInner

/-- Main soundness theorem: every token stream admitted by
`conditionIsLiteralZero` is a canonical C11 literal zero expression. -/
theorem conditionIsLiteralZero_sound {tokens : List String}
    (h : conditionIsLiteralZero tokens = true) :
    DenotesC11LiteralZero tokens := by
  unfold conditionIsLiteralZero at h
  cases hStrip : stripOuterParens tokens with
  | nil => simp [hStrip] at h
  | cons tok rest =>
    cases rest with
    | nil =>
      rw [hStrip] at h
      have hInner : DenotesC11LiteralZero [tok] := isLiteralZeroSpelling_sound h
      rw [← hStrip] at hInner
      exact denotes_of_stripOuterParensAux tokens.length tokens hInner
    | cons _ _ => simp [hStrip] at h

/-! ### Composition with `QCore.ConstantDoWhile` -/

/-- Any admitted literal zero condition executes the `do`-`while` body exactly
once (`do S while (<zero>) ≡ S`). -/
theorem admitted_condition_is_single_iteration
    {tokens : List String} (h : conditionIsLiteralZero tokens = true)
    (body t : ConstantDoWhile.Trace) :
    ConstantDoWhile.Admits (classifyCondition tokens) body t ↔ t = body := by
  simp [classifyCondition, h, ConstantDoWhile.Admits]

/-- Conservativity (invariant 1): for **every** controlling token stream, the
widened classifier admits a subset of the back-edge model's paths. -/
theorem conservativity_widened
    (tokens : List String) (body t : ConstantDoWhile.Trace)
    (h : ConstantDoWhile.Admits (classifyCondition tokens) body t) :
    ConstantDoWhile.BackEdgeAdmits body t :=
  ConstantDoWhile.removing_the_back_edge_only_removes_paths
    (classifyCondition tokens) body t h

/-- The exit edge (`continuation`) is never removed for any token stream. -/
theorem exit_edge_never_removed_widened
    (tokens : List String) (bodyEntry continuation : Nat) :
    continuation ∈
      ConstantDoWhile.headerSuccessors (classifyCondition tokens) bodyEntry continuation :=
  ConstantDoWhile.the_exit_edge_is_never_removed
    (classifyCondition tokens) bodyEntry continuation

/-- Every refused condition keeps the exact back-edge CFG unchanged. -/
theorem refused_condition_keeps_back_edge
    {tokens : List String} (h : conditionIsLiteralZero tokens = false)
    (bodyEntry continuation : Nat) :
    ConstantDoWhile.headerSuccessors (classifyCondition tokens) bodyEntry continuation =
      [bodyEntry, continuation] := by
  simp [classifyCondition, h, ConstantDoWhile.headerSuccessors]

/-- Backward compatibility: the original single-token `0` remains admitted. -/
theorem monotonic_over_original_zero {tokens : List String} (h : tokens = ["0"]) :
    conditionIsLiteralZero tokens = true := by
  subst h
  decide

/-! ### Fail-closed refusal theorems -/

theorem refuses_empty : conditionIsLiteralZero [] = false := by decide

theorem refuses_non_singleton_after_strip {tokens : List String}
    (h : (stripOuterParens tokens).length ≠ 1) :
    conditionIsLiteralZero tokens = false := by
  unfold conditionIsLiteralZero
  cases hStrip : stripOuterParens tokens with
  | nil => rfl
  | cons a rest =>
    cases rest with
    | nil =>
      rw [hStrip] at h
      exact absurd rfl h
    | cons b tail => rfl

/-- Fail-closed refusal of non-zero integer literals. -/
theorem refuses_nonzero_int_literals :
    conditionIsLiteralZero ["1"] = false ∧
    conditionIsLiteralZero ["01"] = false ∧
    conditionIsLiteralZero ["0x1"] = false ∧
    conditionIsLiteralZero ["0X1"] = false ∧
    conditionIsLiteralZero ["0x01"] = false ∧
    conditionIsLiteralZero ["0x0a"] = false ∧
    conditionIsLiteralZero ["1u"] = false ∧
    conditionIsLiteralZero ["1UL"] = false := by decide

/-- Fail-closed refusal of non-zero character literals and string literals. -/
theorem refuses_nonzero_char_and_string_literals :
    conditionIsLiteralZero ["'a'"] = false ∧
    conditionIsLiteralZero ["'0'"] = false ∧
    conditionIsLiteralZero ["'\\1'"] = false ∧
    conditionIsLiteralZero ["'\\01'"] = false ∧
    conditionIsLiteralZero ["\"0\""] = false ∧
    conditionIsLiteralZero ["\"\\0\""] = false := by decide

/-- Fail-closed refusal of floating-point literals (including `0.0`). -/
theorem refuses_float_literals :
    conditionIsLiteralZero ["0", ".", "0"] = false ∧
    conditionIsLiteralZero ["(", "0", ".", "0", ")"] = false ∧
    conditionIsLiteralZero ["0e0"] = false ∧
    conditionIsLiteralZero ["0x0p0"] = false ∧
    conditionIsLiteralZero ["0", ".", "0f"] = false := by decide

/-- Fail-closed refusal of identifiers, calls, and multi-token expressions. -/
theorem refuses_identifiers_calls_and_expressions :
    conditionIsLiteralZero ["x"] = false ∧
    conditionIsLiteralZero ["ZERO"] = false ∧
    conditionIsLiteralZero ["z_unknown", "(", "0", ")"] = false ∧
    conditionIsLiteralZero ["1", "-", "1"] = false ∧
    conditionIsLiteralZero ["0", "==", "0"] = false ∧
    conditionIsLiteralZero ["0", "&&", "0"] = false ∧
    conditionIsLiteralZero ["(", "0", ")", "+", "(", "0", ")"] = false ∧
    conditionIsLiteralZero ["-", "0"] = false ∧
    conditionIsLiteralZero ["+", "0"] = false ∧
    conditionIsLiteralZero ["(", "-", "0", ")"] = false ∧
    conditionIsLiteralZero ["(", "int", ")", "0"] = false := by decide

/-- Fail-closed refusal of invalid C11 integer suffixes, digitless hex
prefixes, and unbalanced parentheses. -/
theorem refuses_invalid_suffixes_and_malformed_tokens :
    conditionIsLiteralZero ["0x"] = false ∧
    conditionIsLiteralZero ["0X"] = false ∧
    conditionIsLiteralZero ["0xu"] = false ∧
    conditionIsLiteralZero ["0lL"] = false ∧
    conditionIsLiteralZero ["0Ll"] = false ∧
    conditionIsLiteralZero ["0uu"] = false ∧
    conditionIsLiteralZero ["0f"] = false ∧
    conditionIsLiteralZero ["(", "0"] = false ∧
    conditionIsLiteralZero ["0", ")"] = false ∧
    conditionIsLiteralZero ["(", ")"] = false := by decide

/-! ### Concrete positive witnesses -/

/-- All canonical decimal/octal/hex/character zero spellings named by card
`CONSTANT-DO-WHILE-ZERO-SPELLINGS` are admitted. -/
theorem admits_all_canonical_zero_spellings :
    conditionIsLiteralZero ["0"] = true ∧
    conditionIsLiteralZero ["0u"] = true ∧
    conditionIsLiteralZero ["0U"] = true ∧
    conditionIsLiteralZero ["0l"] = true ∧
    conditionIsLiteralZero ["0L"] = true ∧
    conditionIsLiteralZero ["0ul"] = true ∧
    conditionIsLiteralZero ["0UL"] = true ∧
    conditionIsLiteralZero ["0lu"] = true ∧
    conditionIsLiteralZero ["0LU"] = true ∧
    conditionIsLiteralZero ["0ll"] = true ∧
    conditionIsLiteralZero ["0LL"] = true ∧
    conditionIsLiteralZero ["0ull"] = true ∧
    conditionIsLiteralZero ["0ULL"] = true ∧
    conditionIsLiteralZero ["0llu"] = true ∧
    conditionIsLiteralZero ["0LLU"] = true ∧
    conditionIsLiteralZero ["0x0"] = true ∧
    conditionIsLiteralZero ["0X0"] = true ∧
    conditionIsLiteralZero ["00"] = true ∧
    conditionIsLiteralZero ["000"] = true ∧
    conditionIsLiteralZero ["0x0u"] = true ∧
    conditionIsLiteralZero ["0x0UL"] = true ∧
    conditionIsLiteralZero ["'\\0'"] = true := by decide

/-- Balanced parenthesized forms of canonical literal zero spellings are admitted. -/
theorem admits_parenthesized_zero_spellings :
    conditionIsLiteralZero ["(", "0", ")"] = true ∧
    conditionIsLiteralZero ["(", "0U", ")"] = true ∧
    conditionIsLiteralZero ["(", "(", "0", ")", ")"] = true ∧
    conditionIsLiteralZero ["(", "(", "0x0UL", ")", ")"] = true ∧
    conditionIsLiteralZero ["(", "'\\0'", ")"] = true := by decide

end QCore.ConstantDoWhileZeroSpellings

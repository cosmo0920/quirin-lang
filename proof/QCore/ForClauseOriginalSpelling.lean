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
# Original-spelling classification of `for` header init and increment clauses (card W45-FOR-CLAUSE-ORIGINAL-SPELLING)

Before this card, `split_for_clauses` consumed `(`, `)`, `[`, and `]` while
tracking delimiter depth, so the `init` and `increment` clauses of a `for`
header reached `classify_simple` stripped into flat identifier lists (e.g.
`q_free(p)` became `q_free p` and fell through to `NoOp`). Card
`W45-PARENTHESISED-CALLEE` (rule 3) patched the fail-open by refusing every
clause whose stripped spelling was not faithful to its original, leaving valid
contracted calls and non-trivial parenthesised clauses refused instead of
classified.

Card **W45-FOR-CLAUSE-ORIGINAL-SPELLING** keeps `(`, `)`, `[`, and `]` intact
in `split_for_clauses` for all three clauses (`init`, `condition`, `increment`),
retires rule 3, and classifies `init` and `increment` directly from their
original token spelling through the ordinary statement classifier.

This model proves:

* **Exact clause preservation** (`splitOriginal_preserves_balanced_header`):
  splitting a header `init ; cond ; inc` of balanced, semicolon-free clauses
  returns `(init, cond, inc)` verbatim with all grouping tokens intact.
* **Fail-closed on unbalanced headers** (`splitOriginal_rejects_unclosed_paren`,
  `splitOriginal_rejects_unmatched_rparen`): unbalanced delimiters return `none`.
* **Non-vacuity of the old fail-open** (`stripped_degrades_call_to_noop`):
  stripping grouping tokens turned `q_free(p)` into `q_free p`, which degraded
  to `noOp`.
* **Calls in `for` clauses never degrade to `noOp`** (`original_call_never_noop`,
  `contracted_call_modeled`, `uncontracted_call_refused`): under the original
  spelling, a contracted call classifies as `modeledCall` and an uncontracted
  call classifies as `refusedUncontracted`.
* **Subscripts never degrade to `noOp`** (`subscript_clause_never_noop`).
* **Parenthesised forms classify accurately** (`tailq_foreach_safe_admitted`,
  `parenthesised_step_admitted`).
* **Decision vectors** (`decision_vectors_hold`).
-/

namespace QCore.ForClauseOriginalSpelling

/-- Minimal token vocabulary for `for`-header clause splitting and
classification. -/
inductive Tok where
  | ident (name : String)
  | lparen
  | rparen
  | lbrack
  | rbrack
  | semi
  | eq
  | plusPlus
  | arrow
  | other
  deriving DecidableEq, Repr

/-- Result of classifying a single `for`-header `init` or `increment` clause. -/
inductive ClauseOutcome where
  | modeledCall (callee : String)
  | admittedAssign (lhs rhs : String)
  | admittedStep (var : String)
  | noOp
  | refusedUncontracted (callee : String)
  | refusedAccess
  | refusedOther
  deriving DecidableEq, Repr

/-- Helper for `splitOriginal`: walks `tokens` tracking parenthesis and bracket
depths while preserving every non-separator token in the current clause. -/
def splitOriginalAux
    (tokens : List Tok)
    (parenDepth bracketDepth : Nat)
    (current : List Tok)
    (acc : List (List Tok)) : Option (List (List Tok)) :=
  match tokens with
  | [] =>
    if parenDepth == 0 && bracketDepth == 0 then
      some (acc ++ [current.reverse])
    else
      none
  | .lparen :: rest =>
    splitOriginalAux rest (parenDepth + 1) bracketDepth (.lparen :: current) acc
  | .rparen :: rest =>
    match parenDepth with
    | 0 => none
    | d + 1 => splitOriginalAux rest d bracketDepth (.rparen :: current) acc
  | .lbrack :: rest =>
    splitOriginalAux rest parenDepth (bracketDepth + 1) (.lbrack :: current) acc
  | .rbrack :: rest =>
    match bracketDepth with
    | 0 => none
    | d + 1 => splitOriginalAux rest parenDepth d (.rbrack :: current) acc
  | .semi :: rest =>
    if parenDepth == 0 && bracketDepth == 0 then
      splitOriginalAux rest 0 0 [] (acc ++ [current.reverse])
    else
      splitOriginalAux rest parenDepth bracketDepth (.semi :: current) acc
  | t :: rest =>
    splitOriginalAux rest parenDepth bracketDepth (t :: current) acc

/-- Original-spelling `split_for_clauses`: splits into `(init, cond, inc)` with
every `(`, `)`, `[`, `]` preserved, returning `none` on wrong arity or
unbalanced delimiters. -/
def splitOriginal (tokens : List Tok) : Option (List Tok × List Tok × List Tok) :=
  match splitOriginalAux tokens 0 0 [] [] with
  | some [c0, c1, c2] => some (c0, c1, c2)
  | _ => none

/-- Legacy stripped `split_for_clauses`: drops `(`, `)`, `[`, `]` while tracking
depth. Kept solely to prove non-vacuity of the old fail-open. -/
def splitStrippedAux
    (tokens : List Tok)
    (parenDepth bracketDepth : Nat)
    (current : List Tok)
    (acc : List (List Tok)) : Option (List (List Tok)) :=
  match tokens with
  | [] => some (acc ++ [current.reverse])
  | .lparen :: rest =>
    splitStrippedAux rest (parenDepth + 1) bracketDepth current acc
  | .rparen :: rest =>
    match parenDepth with
    | 0 => none
    | d + 1 => splitStrippedAux rest d bracketDepth current acc
  | .lbrack :: rest =>
    splitStrippedAux rest parenDepth (bracketDepth + 1) current acc
  | .rbrack :: rest =>
    match bracketDepth with
    | 0 => none
    | d + 1 => splitStrippedAux rest parenDepth d current acc
  | .semi :: rest =>
    if parenDepth == 0 && bracketDepth == 0 then
      splitStrippedAux rest 0 0 [] (acc ++ [current.reverse])
    else
      splitStrippedAux rest parenDepth bracketDepth (.semi :: current) acc
  | t :: rest =>
    splitStrippedAux rest parenDepth bracketDepth (t :: current) acc

def splitStripped (tokens : List Tok) : Option (List Tok × List Tok × List Tok) :=
  match splitStrippedAux tokens 0 0 [] [] with
  | some [c0, c1, c2] => some (c0, c1, c2)
  | _ => none

/-- First `ident f` immediately followed by `(` in a token stream (`find_call`). -/
def findCall : List Tok → Option String
  | .ident f :: .lparen :: _ => some f
  | _ :: rest => findCall rest
  | [] => none

/-- Whether a token stream contains an indirect/subscript access token
(`[`, `]`, or `->`). -/
def hasAccessToken (ts : List Tok) : Bool :=
  ts.any (fun t => t == .lbrack || t == .rbrack || t == .arrow)

/-- Strip one layer of outer balanced parentheses around a single identifier
(`canonical_place` / `Token::strip_parentheses` on a single name). -/
def unwrapSingleIdent : List Tok → Option String
  | [.ident x] => some x
  | [.lparen, .ident x, .rparen] => some x
  | _ => none

/-- Abstract statement classifier on a clause token stream, parameterized by
the predicate `contracted` identifying functions with an admitted contract. -/
def classifyClause (contracted : String → Bool) (ts : List Tok) : ClauseOutcome :=
  if hasAccessToken ts then
    .refusedAccess
  else
    match findCall ts with
    | some f =>
      if contracted f then .modeledCall f else .refusedUncontracted f
    | none =>
      match ts with
      | [.ident lhs, .eq, .ident rhs] => .admittedAssign lhs rhs
      | [.lparen, .ident lhs, .rparen, .eq, .lparen, .ident rhs, .rparen] =>
        .admittedAssign lhs rhs
      | [.lparen, .ident lhs, .rparen, .eq, .ident rhs] => .admittedAssign lhs rhs
      | [.ident lhs, .eq, .lparen, .ident rhs, .rparen] => .admittedAssign lhs rhs
      | [.ident x, .plusPlus]
      | [.plusPlus, .ident x]
      | [.lparen, .ident x, .rparen, .plusPlus]
      | [.plusPlus, .lparen, .ident x, .rparen]
      | [.lparen, .ident x, .plusPlus, .rparen]
      | [.lparen, .plusPlus, .ident x, .rparen] => .admittedStep x
      | _ =>
        if ts.any (fun t => t == .lparen || t == .rparen || t == .eq || t == .plusPlus) then
          .refusedOther
        else
          .noOp

/-- A clause token stream is well-nested and contains no top-level semicolon
when walking from depth `(0, 0)` stays non-negative, returns to `(0, 0)`, and
never encounters `.semi` at depth `(0, 0)`. -/
def clauseWalks (ts : List Tok) (p b : Nat) : Bool :=
  match ts with
  | [] => p == 0 && b == 0
  | .lparen :: rest => clauseWalks rest (p + 1) b
  | .rparen :: rest =>
    match p with
    | 0 => false
    | d + 1 => clauseWalks rest d b
  | .lbrack :: rest => clauseWalks rest p (b + 1)
  | .rbrack :: rest =>
    match b with
    | 0 => false
    | d + 1 => clauseWalks rest p d
  | .semi :: rest =>
    if p == 0 && b == 0 then false else clauseWalks rest p b
  | _ :: rest => clauseWalks rest p b

private theorem splitOriginalAux_append_clause
    (ts suffix : List Tok) (p b : Nat) (cur : List Tok) (acc : List (List Tok))
    (h : clauseWalks ts p b = true) :
    splitOriginalAux (ts ++ suffix) p b cur acc =
      splitOriginalAux suffix 0 0 (ts.reverse ++ cur) acc := by
  induction ts generalizing p b cur with
  | nil =>
    simp only [clauseWalks, Bool.and_eq_true, beq_iff_eq] at h
    rcases h with ⟨hp, hb⟩
    subst hp; subst hb
    rfl
  | cons t rest ih =>
    cases t with
    | lparen =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih (p + 1) b (.lparen :: cur) h
    | rparen =>
      cases p with
      | zero => simp [clauseWalks] at h
      | succ d =>
        simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
        exact ih d b (.rparen :: cur) h
    | lbrack =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p (b + 1) (.lbrack :: cur) h
    | rbrack =>
      cases b with
      | zero => simp [clauseWalks] at h
      | succ d =>
        simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
        exact ih p d (.rbrack :: cur) h
    | semi =>
      by_cases hzero : (p == 0 && b == 0) = true
      · simp [clauseWalks, hzero] at h
      · have hzero' : (p == 0 && b == 0) = false := by
          cases hzb : (p == 0 && b == 0) <;> simp_all
        simp only [List.cons_append, splitOriginalAux, hzero', Bool.false_eq_true, ↓reduceIte,
          List.reverse_cons, List.append_assoc]
        simp only [clauseWalks, hzero', Bool.false_eq_true, ↓reduceIte] at h
        exact ih p b (.semi :: cur) h
    | ident name =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p b (.ident name :: cur) h
    | eq =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p b (.eq :: cur) h
    | plusPlus =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p b (.plusPlus :: cur) h
    | arrow =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p b (.arrow :: cur) h
    | other =>
      simp only [List.cons_append, splitOriginalAux, List.reverse_cons, List.append_assoc]
      exact ih p b (.other :: cur) h

/-- **Exact clause preservation.** Splitting a header `init ; cond ; inc` whose
three clauses are balanced and free of top-level semicolons returns
`(init, cond, inc)` with every grouping token intact. -/
theorem splitOriginal_preserves_balanced_header
    (init cond inc : List Tok)
    (hInit : clauseWalks init 0 0 = true)
    (hCond : clauseWalks cond 0 0 = true)
    (hInc : clauseWalks inc 0 0 = true) :
    splitOriginal (init ++ [.semi] ++ cond ++ [.semi] ++ inc) = some (init, cond, inc) := by
  unfold splitOriginal
  have hAssoc :
      init ++ [.semi] ++ cond ++ [.semi] ++ inc =
        init ++ (Tok.semi :: (cond ++ (Tok.semi :: (inc ++ [])))) := by
    simp [List.append_assoc]
  rw [hAssoc]
  rw [splitOriginalAux_append_clause init (Tok.semi :: (cond ++ (Tok.semi :: (inc ++ [])))) 0 0 [] [] hInit]
  simp only [List.append_nil, splitOriginalAux, beq_self_eq_true, Bool.and_self, ↓reduceIte,
    List.reverse_reverse, List.nil_append]
  rw [splitOriginalAux_append_clause cond (Tok.semi :: inc) 0 0 [] [init] hCond]
  simp only [List.append_nil, splitOriginalAux, beq_self_eq_true, Bool.and_self, ↓reduceIte,
    List.reverse_reverse, List.cons_append, List.nil_append]
  rw [← List.append_nil inc, splitOriginalAux_append_clause inc [] 0 0 [] [init, cond] hInc]
  simp [splitOriginalAux]

/-- **Fail-closed on unclosed delimiter.** An unclosed `(` in a `for` header
returns `none`. -/
theorem splitOriginal_rejects_unclosed_paren :
    splitOriginal [.ident "q_free", .lparen, .ident "p", .semi, .ident "c", .semi, .ident "i", .plusPlus] = none := by
  decide

/-- **Fail-closed on unmatched `)`.** An extra `)` returns `none`. -/
theorem splitOriginal_rejects_unmatched_rparen :
    splitOriginal [.ident "p", .rparen, .semi, .ident "c", .semi, .ident "i", .plusPlus] = none := by
  decide

/-- **Non-vacuity of the old fail-open.** Under the legacy stripped splitter,
`for (q_free(p); c; )` stripped `q_free(p)` to `q_free p`, which degraded to
`noOp` even when `q_free` was contracted. -/
theorem stripped_degrades_call_to_noop (contracted : String → Bool) :
    ∃ init cond inc,
      splitStripped [.ident "q_free", .lparen, .ident "p", .rparen, .semi, .ident "c", .semi] =
        some (init, cond, inc) ∧
      classifyClause contracted init = .noOp := by
  refine ⟨[.ident "q_free", .ident "p"], [.ident "c"], [], by decide, ?_⟩
  rfl

/-- **Original spelling never degrades a call to `noOp`.** A direct call
`f(args)` in a `for` clause (without access tokens) classifies as
`modeledCall f` when contracted and `refusedUncontracted f` when uncontracted,
and never as `noOp`. -/
theorem original_call_never_noop
    (contracted : String → Bool) (f : String) (args : List Tok) :
    classifyClause contracted (.ident f :: .lparen :: args) ≠ .noOp := by
  unfold classifyClause
  by_cases hAcc : hasAccessToken (.ident f :: .lparen :: args) = true
  · simp [hAcc]
  · have hAcc' : hasAccessToken (.ident f :: .lparen :: args) = false := by
      cases hb : hasAccessToken (.ident f :: .lparen :: args) <;> simp_all
    simp only [hAcc', Bool.false_eq_true, ↓reduceIte, findCall]
    by_cases hC : contracted f = true
    · simp [hC]
    · simp [hC]

/-- **Contracted calls in `for` clauses are modeled.** -/
theorem contracted_call_modeled
    (contracted : String → Bool) (f : String) (args : List Tok)
    (hNoAcc : hasAccessToken args = false)
    (hContract : contracted f = true) :
    classifyClause contracted (.ident f :: .lparen :: args) = .modeledCall f := by
  have hAcc : hasAccessToken (.ident f :: .lparen :: args) = false := by
    unfold hasAccessToken at hNoAcc ⊢
    simp [List.any_cons, hNoAcc]
  simp [classifyClause, hAcc, findCall, hContract]

/-- **Uncontracted calls in `for` clauses stay fail-closed.** -/
theorem uncontracted_call_refused
    (contracted : String → Bool) (f : String) (args : List Tok)
    (hNoAcc : hasAccessToken args = false)
    (hUncontracted : contracted f = false) :
    classifyClause contracted (.ident f :: .lparen :: args) = .refusedUncontracted f := by
  have hAcc : hasAccessToken (.ident f :: .lparen :: args) = false := by
    unfold hasAccessToken at hNoAcc ⊢
    simp [List.any_cons, hNoAcc]
  simp [classifyClause, hAcc, findCall, hUncontracted]

/-- **Subscripted clauses never degrade to `noOp`.** Any clause carrying `[`
or `]` is refused as an access rather than lowered to `noOp`. -/
theorem subscript_clause_never_noop
    (contracted : String → Bool) (pre suf : List Tok) :
    classifyClause contracted (pre ++ .lbrack :: suf) ≠ .noOp := by
  have hAcc : hasAccessToken (pre ++ .lbrack :: suf) = true := by
    simp [hasAccessToken, List.any_append]
  simp [classifyClause, hAcc]

/-- **`TAILQ_FOREACH_SAFE`'s `(elm) = (tmpelm)` increment classifies accurately.** -/
theorem tailq_foreach_safe_admitted (contracted : String → Bool) :
    classifyClause contracted [.lparen, .ident "elm", .rparen, .eq, .lparen, .ident "tmpelm", .rparen] =
      .admittedAssign "elm" "tmpelm" := by
  rfl

/-- **Parenthesised increment `(i)++` classifies accurately.** -/
theorem parenthesised_step_admitted (contracted : String → Bool) :
    classifyClause contracted [.lparen, .ident "i", .rparen, .plusPlus] = .admittedStep "i" := by
  rfl

/-- Concrete decision vectors checked against the model. -/
def sampleContracted : String → Bool
  | "q_free" => true
  | "q_alloc" => true
  | _ => false

def decisionVectors : List (List Tok × ClauseOutcome) :=
  [ ([.ident "q_free", .lparen, .ident "p", .rparen], .modeledCall "q_free"),
    ([.ident "unmodeled", .lparen, .ident "x", .rparen], .refusedUncontracted "unmodeled"),
    ([.lparen, .ident "elm", .rparen, .eq, .lparen, .ident "tmpelm", .rparen],
      .admittedAssign "elm" "tmpelm"),
    ([.lparen, .ident "i", .rparen, .plusPlus], .admittedStep "i"),
    ([.ident "a", .lbrack, .ident "i", .rbrack, .eq, .other], .refusedAccess),
    ([.lparen, .ident "e", .rparen, .eq, .lparen, .lparen, .ident "e", .rparen, .arrow, .ident "next", .rparen],
      .refusedAccess) ]

theorem decision_vectors_hold :
    decisionVectors.all (fun (ts, expected) => classifyClause sampleContracted ts == expected) = true := by
  decide

end QCore.ForClauseOriginalSpelling

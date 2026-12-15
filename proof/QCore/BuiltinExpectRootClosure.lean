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

import QCore.TypedRootDeclarations
import QCore.BuiltinExpectCondition

/-! # The `__builtin_expect` wrapper in rule 5b's custody closures (card FQ-24)

Follow-up K5-BUILTIN-EXPECT-ROOT-CLOSURE. Rule 5b's return premise asks that
a root be never bound by the custody closures and named by neither
`may_bind`. The closures (the lexical closure, the lexical `may_bind` and
rule 10l's AST closure, `QCore.TypedRootDeclarations`) read every call as a
callee that may take custody of its actuals, `__builtin_expect` included, so
a formal read inside `likely(…)` failed the premise. The builtin is no
callee: its value is its first actual and it evaluates nothing beyond its two
actuals (`QCore.BuiltinExpectCondition`), and a literal hint evaluates
nothing. The amended reading (`builtin_expect_root.rs`, hooked into
`typed_field_access::bound_names`, `borrowed_actual::seed_call_arguments` and
`typed_root_declarations::Walk::call`) reads `__builtin_expect(E, K)` with a
literal `K` as `E`, and keeps the call reading for every other hint.

This module states both readings over expressions with the binding events of
`QCore.TypedRootDeclarations` and proves:

* **the reading is the operand** (`a_literal_wrapper_reads_as_its_operand`):
  with a literal hint the wrapper's events and `may_bind` names are its
  operand's, so the closure binds exactly what it binds for the bare `(E)`;
* **C agrees** (`a_literal_wrapper_evaluates_as_its_operand`): a wrapper with
  an event-free hint evaluates exactly as its operand, events and value;
* **the change only drops the wrapper's own bindings**
  (`the_reading_binds_within_the_call_reading`,
  `the_reading_may_bind_within_the_call_reading`): every event and `may_bind`
  name of the amended reading is one of the call reading's, so a name the
  amended closure binds the old one bound too, and an event inside `E` (a call,
  a write, an address, an assignment) still binds what it bound;
* **fail-closed**: a hint that is not a literal keeps the call reading
  (`a_non_literal_hint_keeps_the_call_reading`), and so binds every root of
  the operand (`a_non_literal_hint_binds_the_operand_roots`); an uncontracted
  call inside the operand still binds its roots
  (`a_call_inside_the_operand_still_binds`);
* **the hint classes** the Rust admits are exactly the literals
  (`admitted_nodes_are_literals`, `admitted_tokens_are_literals`), bound to
  `builtin_expect_root` by the single-source decision vectors
  `crates/qcore-c-gateway/tests/vectors/builtin_expect_root.vectors.json`
  (`QCore.Vectors.BuiltinExpectRootClosureVectors`);
* **non-vacuity** on `rd_kafka_timers_next`'s shape
  (`the_timers_next_root_is_served`, `the_call_reading_named_the_root`).

The C reader, the token and AST extraction, and the Rust-to-Lean
correspondence remain review premises (standing constraint 28).
-/

namespace QCore.BuiltinExpectRootClosure

open QCore.TypedRootDeclarations

/-- An expression as the closures see it. Names are numbered. -/
inductive Expr where
  /-- A read of a name as a place root (`p`, `p.f`). -/
  | root (n : Nat)
  /-- A name read as the base of an `->` read (its value is read). -/
  | arrowBase (n : Nat)
  /-- An integer literal: no event. -/
  | lit
  /-- A binary operator or connective. -/
  | binop (a b : Expr)
  /-- `n = v`, with `v` opaque when it holds a call, an address, a statement
  expression or an undeclared name (the closure's own test). -/
  | assign (n : Nat) (isOpaque : Bool) (v : Expr)
  /-- A call of an uncontracted callee with one actual. -/
  | call (a : Expr)
  /-- `__builtin_expect(e, hint)`. -/
  | expect (e hint : Expr)
  deriving DecidableEq, Repr

/-- Every name an expression mentions. -/
def names : Expr → List Nat
  | .root n => [n]
  | .arrowBase n => [n]
  | .lit => []
  | .binop a b => names a ++ names b
  | .assign n _ v => n :: names v
  | .call a => names a
  | .expect e h => names e ++ names h

/-- The roots of an actual: every name but an `->` base. -/
def roots : Expr → List Nat
  | .root n => [n]
  | .arrowBase _ => []
  | .lit => []
  | .binop a b => roots a ++ roots b
  | .assign n _ v => n :: roots v
  | .call a => roots a
  | .expect e h => roots e ++ roots h

/-- Whether a hint is one the reading admits: a literal. -/
def literal : Expr → Bool
  | .lit => true
  | _ => false

/-- The binding events of an expression. `amended` reads a literal-hint
wrapper as its operand; otherwise it is an uncontracted call of both actuals. -/
def events (amended : Bool) : Expr → List BindingEvent
  | .root _ => []
  | .arrowBase _ => []
  | .lit => []
  | .binop a b => events amended a ++ events amended b
  | .assign n o v => .assign n o (names v) :: events amended v
  | .call a => .custodyActual (roots a) :: events amended a
  | .expect e h =>
      if amended && literal h then events amended e
      else .custodyActual (roots e ++ roots h) :: (events amended e ++ events amended h)

/-- The names `may_bind` reports: every name written, and every name named in
a call's actuals. -/
def mayBind (amended : Bool) : Expr → List Nat
  | .root _ => []
  | .arrowBase _ => []
  | .lit => []
  | .binop a b => mayBind amended a ++ mayBind amended b
  | .assign n _ v => n :: mayBind amended v
  | .call a => names a ++ mayBind amended a
  | .expect e h =>
      if amended && literal h then mayBind amended e
      else (names e ++ names h) ++ (mayBind amended e ++ mayBind amended h)

/-! ## The reading is the operand -/

/-- **The reading is the operand.** With a literal hint the amended reading of
the wrapper has its operand's events and `may_bind` names. -/
theorem a_literal_wrapper_reads_as_its_operand (e : Expr) :
    events true (.expect e .lit) = events true e ∧
      mayBind true (.expect e .lit) = mayBind true e := by
  simp [events, mayBind, literal]

/-- **C agrees.** A wrapper whose hint has no evaluation event performs its
operand's events and has its operand's value, in either argument order
(`QCore.BuiltinExpectCondition.evalW`). -/
theorem a_literal_wrapper_evaluates_as_its_operand {α : Type} (v : Nat → Bool) (hintFirst : Bool)
    (e : BuiltinExpectCondition.Wrapped α) :
    BuiltinExpectCondition.evalW v hintFirst (.expect e []) =
      BuiltinExpectCondition.evalW v hintFirst e := by
  cases hintFirst <;> simp [BuiltinExpectCondition.evalW]

/-! ## The change only drops the wrapper's own bindings -/

theorem events_within (x : Expr) : ∀ ev ∈ events true x, ev ∈ events false x := by
  induction x with
  | root n => simp [events]
  | arrowBase n => simp [events]
  | lit => simp [events]
  | binop a b iha ihb =>
      intro ev h
      simp only [events, List.mem_append] at h ⊢
      rcases h with h | h
      · exact Or.inl (iha ev h)
      · exact Or.inr (ihb ev h)
  | assign n o v ih =>
      intro ev h
      simp only [events, List.mem_cons] at h ⊢
      rcases h with h | h
      · exact Or.inl h
      · exact Or.inr (ih ev h)
  | call a ih =>
      intro ev h
      simp only [events, List.mem_cons] at h ⊢
      rcases h with h | h
      · exact Or.inl h
      · exact Or.inr (ih ev h)
  | expect e hint ihe ihh =>
      intro ev h
      simp only [events, Bool.true_and, Bool.false_and, Bool.false_eq_true, ite_false,
        List.mem_cons, List.mem_append] at h ⊢
      split at h
      · exact Or.inr (Or.inl (ihe ev h))
      · simp only [List.mem_cons, List.mem_append] at h
        rcases h with h | h | h
        · exact Or.inl h
        · exact Or.inr (Or.inl (ihe ev h))
        · exact Or.inr (Or.inr (ihh ev h))

theorem mayBind_within (x : Expr) : ∀ n ∈ mayBind true x, n ∈ mayBind false x := by
  induction x with
  | root n => simp [mayBind]
  | arrowBase n => simp [mayBind]
  | lit => simp [mayBind]
  | binop a b iha ihb =>
      intro n h
      simp only [mayBind, List.mem_append] at h ⊢
      rcases h with h | h
      · exact Or.inl (iha n h)
      · exact Or.inr (ihb n h)
  | assign m o v ih =>
      intro n h
      simp only [mayBind, List.mem_cons] at h ⊢
      rcases h with h | h
      · exact Or.inl h
      · exact Or.inr (ih n h)
  | call a ih =>
      intro n h
      simp only [mayBind, List.mem_append] at h ⊢
      rcases h with h | h
      · exact Or.inl h
      · exact Or.inr (ih n h)
  | expect e hint ihe ihh =>
      intro n h
      simp only [mayBind, Bool.true_and, Bool.false_and, Bool.false_eq_true, ite_false,
        List.mem_append] at h ⊢
      split at h
      · exact Or.inr (Or.inl (ihe n h))
      · simp only [List.mem_append] at h
        rcases h with (h | h) | h | h
        · exact Or.inl (Or.inl h)
        · exact Or.inl (Or.inr h)
        · exact Or.inr (Or.inl (ihe n h))
        · exact Or.inr (Or.inr (ihh n h))

/-- `Bound` is monotone in the body's events. -/
theorem bound_mono {b b' : List BindingEvent} (hsub : ∀ ev ∈ b, ev ∈ b') {n : Nat}
    (h : Bound b n) : Bound b' n := by
  induction h with
  | seed he hn => exact .seed (hsub _ he) hn
  | opaqueAssign he => exact .opaqueAssign (hsub _ he)
  | copied he hm _ ih => exact .copied (hsub _ he) hm ih

/-- **Within the call reading.** A name the amended closure binds over a body
of expressions, the call reading bound too: the amendment only drops the
wrapper's own custody actual. -/
theorem the_reading_binds_within_the_call_reading (body : List Expr) (n : Nat)
    (h : Bound (body.flatMap (events true)) n) : Bound (body.flatMap (events false)) n := by
  refine bound_mono ?_ h
  intro ev hev
  simp only [List.mem_flatMap] at hev ⊢
  obtain ⟨x, hx, hev⟩ := hev
  exact ⟨x, hx, events_within x ev hev⟩

theorem the_reading_may_bind_within_the_call_reading (body : List Expr) (n : Nat)
    (h : n ∈ body.flatMap (mayBind true)) : n ∈ body.flatMap (mayBind false) := by
  simp only [List.mem_flatMap] at h ⊢
  obtain ⟨x, hx, hn⟩ := h
  exact ⟨x, hx, mayBind_within x n hn⟩

/-! ## Fail-closed -/

/-- A hint that is not a literal keeps the call reading of the wrapper. -/
theorem a_non_literal_hint_keeps_the_call_reading (e h : Expr) (hh : literal h = false) :
    events true (.expect e h) =
        .custodyActual (roots e ++ roots h) :: (events true e ++ events true h) ∧
      mayBind true (.expect e h) = (names e ++ names h) ++ (mayBind true e ++ mayBind true h) := by
  simp [events, mayBind, hh]

/-- ... so every root of its operand is bound. -/
theorem a_non_literal_hint_binds_the_operand_roots (e h : Expr) (hh : literal h = false)
    (n : Nat) (hn : n ∈ roots e) : Bound (events true (.expect e h)) n := by
  refine .seed (e := .custodyActual (roots e ++ roots h)) ?_ ?_
  · simp [events, hh]
  · simp [seeds, hn]

/-- An uncontracted call inside a literal-hint wrapper still binds its roots:
the wrapper reads as its operand, not as nothing. -/
theorem a_call_inside_the_operand_still_binds (a : Expr) (n : Nat) (hn : n ∈ roots a) :
    Bound (events true (.expect (.call a) .lit)) n := by
  refine .seed (e := .custodyActual (roots a)) ?_ ?_
  · simp [events, literal]
  · simp [seeds, hn]

/-- An opaque assignment inside a literal-hint wrapper still binds its
destination. -/
theorem an_assignment_inside_the_operand_still_binds (n : Nat) (v : Expr) :
    Bound (events true (.expect (.assign n true v) .lit)) n :=
  .opaqueAssign (names := names v) (by simp [events, literal])

/-! ## The hint classes the Rust admits -/

/-- The AST's hint kinds, as `builtin_expect_root::literal_hint_node` sees them
through parentheses and implicit casts. -/
inductive HintNode where
  | integerLiteral
  | name
  | call
  | explicitCast
  deriving DecidableEq, Repr

def nodeAdmitted : HintNode → Bool
  | .integerLiteral => true
  | _ => false

/-- The evaluation events a hint kind may have: none for an integer literal
(C11 6.4.4.1), possibly some for anything else. -/
def nodeMayHaveEvents : HintNode → Bool
  | .integerLiteral => false
  | _ => true

theorem admitted_nodes_are_literals (k : HintNode) (h : nodeAdmitted k = true) :
    nodeMayHaveEvents k = false := by
  cases k <;> simp_all [nodeAdmitted, nodeMayHaveEvents]

/-- The admission vector in constructor order. -/
def nodeVectors : List Bool := [true, false, false, false]

theorem nodeVectors_match :
    [HintNode.integerLiteral, .name, .call, .explicitCast].map nodeAdmitted = nodeVectors := by
  decide

/-- The token readers' hint classes: rule 5h's `HintSpelling`. -/
abbrev TokenHint := BuiltinExpectCondition.HintSpelling

/-- The token readers admit exactly rule 5h's spellings. -/
def tokenAdmitted (s : TokenHint) : Bool := BuiltinExpectCondition.admitted s

theorem admitted_tokens_are_literals (s : TokenHint) (h : tokenAdmitted s = true) :
    BuiltinExpectCondition.mayHaveEvents s = false :=
  BuiltinExpectCondition.admitted_spellings_are_literals s h

/-- The token spellings reuse rule 5h's classification. -/
theorem the_token_spellings_are_rule_5h :
    [BuiltinExpectCondition.HintSpelling.digits, .suffixedOrPrefixed, .name, .effectful,
        .other].map BuiltinExpectCondition.admitted = BuiltinExpectCondition.vectors :=
  BuiltinExpectCondition.vectors_match

/-! ## Non-vacuity: `rd_kafka_timers_next` -/

/-- `__builtin_expect(((rtmr = (&rkts->rkts_timers)->tqh_first) != NULL), 1)`
with `rkts` name 0 and `rtmr` name 1; the assigned value holds an address, so
it is opaque. -/
def timersNext : Expr :=
  .expect (.binop (.assign 1 true (.arrowBase 0)) .lit) .lit

/-- Under the amended reading `rkts` is named by no `may_bind` and bound by no
event, while `rtmr` stays bound by its opaque assignment. -/
theorem the_timers_next_root_is_served :
    0 ∉ mayBind true timersNext ∧ ¬ Bound (events true timersNext) 0 ∧
      Bound (events true timersNext) 1 := by
  refine ⟨by decide, ?_, .opaqueAssign (names := [0]) (by decide)⟩
  exact an_unlisted_name_is_never_bound (s := [1]) (by decide) (by decide) (by decide)

/-- The call reading named `rkts` in `may_bind`, which failed rule 5b's
return premise. -/
theorem the_call_reading_named_the_root : 0 ∈ mayBind false timersNext := by decide

end QCore.BuiltinExpectRootClosure

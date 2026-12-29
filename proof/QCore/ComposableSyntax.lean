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
# Composable Recursive C Syntax Checker (`QCore.ComposableSyntax`)

Formal parity model for `qcore_c_gateway::composable_syntax`:
- Four-value verdict lattice (`safe < pending < unknown < unsafe`, §L21.2)
- Fail-closed combinators (`composeAll`, `guarded`, `depthBounded`)
- Single-identifier parenthesised group disambiguation (`classifySingleParenGroup`:
  a non-type identifier `(p)` followed by `+` is a value group, never a cast)
- Bounded recursive C call-graph evaluation (`evalCycleEdge`: contracted
  recursion discharges inductively; uncontracted recursion and exhausted depth
  budgets fail closed to `unknown`).
-/

namespace QCore.ComposableSyntax

/-- Four-value verdict lattice (§L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .«unsafe» => 3

/-- Fail-closed lattice join (`safe < pending < unknown < unsafe`). -/
def Verdict.join (a b : Verdict) : Verdict :=
  if b.rank > a.rank then b else a

theorem join_comm (a b : Verdict) : a.join b = b.join a := by
  cases a <;> cases b <;> rfl

theorem join_assoc (a b c : Verdict) : (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem join_idem (a : Verdict) : a.join a = a := by
  cases a <;> rfl

theorem join_safe_left (a : Verdict) : Verdict.safe.join a = a := by
  cases a <;> rfl

theorem join_unsafe_absorbing (a : Verdict) : Verdict.«unsafe».join a = .«unsafe» := by
  cases a <;> rfl

theorem join_unknown_never_safe (a : Verdict) : Verdict.unknown.join a ≠ .safe := by
  cases a <;> decide

/-- Parallel composition of a list of checker verdicts (`AllOf`). -/
def composeAll (vs : List Verdict) : Verdict :=
  vs.foldl Verdict.join .safe

theorem composeAll_nil : composeAll [] = .safe := rfl

theorem join_safe_right (a : Verdict) : a.join Verdict.safe = a := by
  cases a <;> rfl

theorem foldl_join_shift (acc : Verdict) (vs : List Verdict) :
    List.foldl Verdict.join acc vs = acc.join (List.foldl Verdict.join Verdict.safe vs) := by
  induction vs generalizing acc with
  | nil => simp [join_safe_right]
  | cons w ws ih =>
    simp only [List.foldl, join_safe_left]
    rw [ih (acc.join w), ih w, join_assoc]

theorem composeAll_cons (v : Verdict) (vs : List Verdict) :
    composeAll (v :: vs) = v.join (composeAll vs) := by
  unfold composeAll
  simp only [List.foldl, join_safe_left]
  exact foldl_join_shift v vs

theorem composeAll_unknown_never_safe (vs : List Verdict) (h : Verdict.unknown ∈ vs) :
    composeAll vs ≠ .safe := by
  induction vs with
  | nil => cases h
  | cons w ws ih =>
    rw [composeAll_cons]
    cases h with
    | head => exact join_unknown_never_safe (composeAll ws)
    | tail _ hmem =>
      have hws := ih hmem
      cases hw : w <;> cases hacc : composeAll ws <;> simp_all [Verdict.join, Verdict.rank]

theorem composeAll_unsafe_propagates (vs : List Verdict) (h : Verdict.«unsafe» ∈ vs) :
    composeAll vs = .«unsafe» := by
  induction vs with
  | nil => cases h
  | cons w ws ih =>
    rw [composeAll_cons]
    cases h with
    | head => exact join_unsafe_absorbing (composeAll ws)
    | tail _ hmem =>
      rw [ih hmem]
      cases w <;> rfl

/-- Guarded combinator (`Guarded`). -/
inductive GuardOutcome where
  | holds
  | doesNotHold
  | undecided
  deriving DecidableEq, Repr

def guarded (g : GuardOutcome) (inner : Verdict) : Verdict :=
  match g with
  | .holds => inner
  | .doesNotHold => .safe
  | .undecided => .unknown

theorem guarded_undecided_never_safe (inner : Verdict) :
    guarded .undecided inner ≠ .safe := by
  simp [guarded]

/-- Depth-bounded recursion guard (`SyntaxBudget::descend`). -/
def depthBounded (maxDepth depth : Nat) (inner : Verdict) : Verdict :=
  if depth < maxDepth then inner else .unknown

theorem depth_exceeded_never_safe (maxDepth depth : Nat) (inner : Verdict)
    (h : ¬ depth < maxDepth) :
    depthBounded maxDepth depth inner = .unknown := by
  simp [depthBounded, h]

/-- Single-identifier parenthesised group classification (`classify_paren_group`). -/
inductive ParenGroupKind where
  | castType
  | valueGroup
  deriving DecidableEq, Repr

def classifySingleParenGroup (isTypeName followedByOperandStart : Bool) : ParenGroupKind :=
  if isTypeName && followedByOperandStart then .castType else .valueGroup

theorem non_type_single_paren_is_always_value_group (followed : Bool) :
    classifySingleParenGroup false followed = .valueGroup := by
  cases followed <;> rfl

/-- Bounded recursive C call-graph back-edge decision (`FixpointCallGraph`). -/
def evalCycleEdge (hasVerifiedContract : Bool) : Verdict :=
  if hasVerifiedContract then .safe else .unknown

theorem uncontracted_cycle_never_safe : evalCycleEdge false ≠ .safe := by
  decide

theorem contracted_cycle_preserves_local_unsafe (localV : Verdict) (h : localV = .«unsafe») :
    localV.join (evalCycleEdge true) = .«unsafe» := by
  subst h; rfl

/-- Delimiter & nesting-depth pre-check (`check_balanced_delimiters_in`). -/
inductive DelimiterOutcome where
  | balanced
  | unbalanced
  | depthExceeded
  deriving DecidableEq, Repr

def checkDelimiters : DelimiterOutcome → Verdict
  | .balanced => .safe
  | .unbalanced => .unknown
  | .depthExceeded => .unknown

theorem unbalanced_delimiters_never_safe : checkDelimiters .unbalanced ≠ .safe := by
  decide

theorem depth_exceeded_delimiters_never_safe : checkDelimiters .depthExceeded ≠ .safe := by
  decide

theorem pipeline_preserves_delimiter_refusal (d : DelimiterOutcome) (rest : List Verdict)
    (h : d ≠ .balanced) :
    composeAll (checkDelimiters d :: rest) ≠ .safe := by
  rw [composeAll_cons]
  cases d with
  | balanced => exact absurd rfl h
  | unbalanced => exact join_unknown_never_safe (composeAll rest)
  | depthExceeded => exact join_unknown_never_safe (composeAll rest)

end QCore.ComposableSyntax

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
# Condition and `for`-init assignments in the must-initialize walk (`UNINIT-ARG-CONDITION-ASSIGNMENT`)

Models `collect_expr_must_assigned`, `discharge_expr_must_assigned`, the
`Some("&&") if truth` arm of `on_edge`, and the `ForStmt` exit join in
`crates/qcore-c-gateway/src/index_extent/source_observations.rs`.

## Summary of proved properties

1. **Concrete short-circuiting C expression semantics (`Eval`)** and monotonicity
   (`eval_monotone`): once an automatic local variable is initialized, evaluating
   further expressions never uninitializes it.
2. **Unconditional expression assignments (`mustAssigned_sound`)**: every
   variable reported by `mustAssigned e` (mirroring `collect_expr_must_assigned`)
   is guaranteed initialized whenever `e` evaluates to completion, while
   short-circuited right-hand sides (`&&`, `||`), conditional arms (`?:`), and
   unevaluated operands (`sizeof`) are skipped fail-closed.
3. **True-edge `&&` assignment discharge (`onEdgeAssigned_sound`,
   `afterEdge_sound`)**: on the `true` edge of `l && r` (and recursively under
   `!` negation and nested `&&`), every variable unconditionally assigned in `r`
   is guaranteed initialized.
4. **Strict fail-closed refusal on short-circuit false edges and `||` RHS**:
   - `if_false_edge_does_not_leak_and_rhs`
   - `if_post_join_does_not_leak_and_rhs`
   - `or_true_edge_fail_closed`
   - `or_false_edge_fail_closed`
   - `negated_inner_and_fail_closed`
   - `sizeof_assign_fail_closed`
   - `ternary_branch_fail_closed`
5. **Loop init and first-condition persistence (`for_init_persists_after_zero_trips`,
   `for_unconditional_cond_persists_after_zero_trips`)** and zero-trip
   fail-closed controls (`while_and_rhs_not_after_loop`,
   `for_and_rhs_not_after_loop`, `for_body_only_not_after_loop`).
-/

namespace QCore.UninitConditionAssignment

/-- Abstract initialization state: `s v = true` means local variable `v` is
definitely initialized (`v ∉ state.missing` in `source_observations.rs`). -/
abbrev InitState := Nat → Bool

/-- Empty initialization state (all locals uninitialized). -/
def emptyState : InitState := fun _ => false

/-- Recording a plain assignment to `v` (`state.missing.remove(v)`). -/
def writeVar (s : InitState) (v : Nat) : InitState :=
  fun y => (y == v) || s y

/-- Must-initialization join across control-flow edges (intersection of
definitely-initialized sets, dual to `State::join`'s union of `missing`). -/
def joinState (a b : InitState) : InitState :=
  fun y => a y && b y

/-- Subset / soundness relation: every variable the abstract state claims
initialized is initialized in the concrete state. -/
def Sound (abs conc : InitState) : Prop :=
  ∀ y, abs y = true → conc y = true

/-- C condition / initializer expression AST modeled for must-initialization. -/
inductive Expr where
  /-- Pure expression with no writes (literal, variable read, call without out-param). -/
  | pure
  /-- Plain assignment `v = rhs`. -/
  | assign (v : Nat) (rhs : Expr)
  /-- Non-short-circuiting binary operator (`>=`, `!=`, `,`, `+`, etc.). -/
  | seqBin (l r : Expr)
  /-- Logical AND `l && r` (short-circuits when `l` is false). -/
  | land (l r : Expr)
  /-- Logical OR `l || r` (short-circuits when `l` is true). -/
  | lor (l r : Expr)
  /-- Logical negation `!e`. -/
  | not (e : Expr)
  /-- Conditional operator `c ? t : f`. -/
  | cond (c t f : Expr)
  /-- Unevaluated operand (`sizeof(e)`, `_Alignof(e)`, or opaque AST node). -/
  | uneval (e : Expr)
  deriving DecidableEq, Repr

/-- Big-step concrete evaluation of `Expr` respecting C11 short-circuiting.
`Eval e s b s'` holds when evaluating `e` from concrete state `s` can produce
truth value `b` and concrete post-state `s'`. -/
inductive Eval : Expr → InitState → Bool → InitState → Prop where
  | pure (s : InitState) (b : Bool) :
      Eval .pure s b s
  | assign (v : Nat) (rhs : Expr) (s s' : InitState) (b : Bool) :
      Eval rhs s b s' →
      Eval (.assign v rhs) s b (writeVar s' v)
  | seqBin (l r : Expr) (s s1 s2 : InitState) (b1 b2 b : Bool) :
      Eval l s b1 s1 →
      Eval r s1 b2 s2 →
      Eval (.seqBin l r) s b s2
  | landFalse (l r : Expr) (s s1 : InitState) :
      Eval l s false s1 →
      Eval (.land l r) s false s1
  | landTrue (l r : Expr) (s s1 s2 : InitState) (b2 : Bool) :
      Eval l s true s1 →
      Eval r s1 b2 s2 →
      Eval (.land l r) s b2 s2
  | lorTrue (l r : Expr) (s s1 : InitState) :
      Eval l s true s1 →
      Eval (.lor l r) s true s1
  | lorFalse (l r : Expr) (s s1 s2 : InitState) (b2 : Bool) :
      Eval l s false s1 →
      Eval r s1 b2 s2 →
      Eval (.lor l r) s b2 s2
  | not (e : Expr) (s s' : InitState) (b : Bool) :
      Eval e s b s' →
      Eval (.not e) s (!b) s'
  | condTrue (c t f : Expr) (s s1 s2 : InitState) (b : Bool) :
      Eval c s true s1 →
      Eval t s1 b s2 →
      Eval (.cond c t f) s b s2
  | condFalse (c t f : Expr) (s s1 s2 : InitState) (b : Bool) :
      Eval c s false s1 →
      Eval f s1 b s2 →
      Eval (.cond c t f) s b s2
  | uneval (e : Expr) (s : InitState) (b : Bool) :
      Eval (.uneval e) s b s

/-- Evaluation is monotone: initialized variables remain initialized. -/
theorem eval_monotone {e : Expr} {s s' : InitState} {b : Bool}
    (h : Eval e s b s') : Sound s s' := by
  induction h with
  | pure _ _ => intro y hy; exact hy
  | assign v _ _ _ _ _ ih =>
      intro y hy
      simp [writeVar, ih y hy]
  | seqBin _ _ _ _ _ _ _ _ _ _ ihl ihr =>
      intro y hy
      exact ihr y (ihl y hy)
  | landFalse _ _ _ _ _ ihl => exact ihl
  | landTrue _ _ _ _ _ _ _ _ ihl ihr =>
      intro y hy
      exact ihr y (ihl y hy)
  | lorTrue _ _ _ _ _ ihl => exact ihl
  | lorFalse _ _ _ _ _ _ _ _ ihl ihr =>
      intro y hy
      exact ihr y (ihl y hy)
  | not _ _ _ _ _ ih => exact ih
  | condTrue _ _ _ _ _ _ _ _ _ ihc iht =>
      intro y hy
      exact iht y (ihc y hy)
  | condFalse _ _ _ _ _ _ _ _ _ ihc ihf =>
      intro y hy
      exact ihf y (ihc y hy)
  | uneval _ _ _ => intro y hy; exact hy

/-- Exact Lean mirror of `collect_expr_must_assigned` in `source_observations.rs`:
variables unconditionally written by a plain assignment whenever `e` evaluates
to completion. -/
def mustAssigned : Expr → InitState
  | .pure => emptyState
  | .assign v rhs => writeVar (mustAssigned rhs) v
  | .seqBin l r => fun y => mustAssigned l y || mustAssigned r y
  | .land l _ => mustAssigned l
  | .lor l _ => mustAssigned l
  | .not e => mustAssigned e
  | .cond c _ _ => mustAssigned c
  | .uneval _ => emptyState

/-- Soundness of `collect_expr_must_assigned`: any variable it reports is
guaranteed initialized in every concrete post-state of `e`. -/
theorem mustAssigned_sound {e : Expr} {s s' : InitState} {b : Bool}
    (h : Eval e s b s') : Sound (mustAssigned e) s' := by
  induction h with
  | pure _ _ =>
      intro y hy
      simp [mustAssigned, emptyState] at hy
  | assign v rhs s s' b _ ih =>
      intro y hy
      simp only [mustAssigned, writeVar, Bool.or_eq_true, beq_iff_eq] at hy ⊢
      rcases hy with rfl | hy
      · exact Or.inl rfl
      · exact Or.inr (ih y hy)
  | seqBin l r s s1 s2 b1 b2 b _ hr ihl ihr =>
      intro y hy
      simp only [mustAssigned, Bool.or_eq_true] at hy
      rcases hy with hl | hr'
      · exact eval_monotone hr y (ihl y hl)
      · exact ihr y hr'
  | landFalse l _ _ _ _ ihl =>
      intro y hy
      exact ihl y hy
  | landTrue l r _ _ _ _ _ hr ihl _ =>
      intro y hy
      exact eval_monotone hr y (ihl y hy)
  | lorTrue l _ _ _ _ ihl =>
      intro y hy
      exact ihl y hy
  | lorFalse l r _ _ _ _ _ hr ihl _ =>
      intro y hy
      exact eval_monotone hr y (ihl y hy)
  | not _ _ _ _ _ ih =>
      intro y hy
      exact ih y hy
  | condTrue c t _ _ _ _ _ _ ht ihc _ =>
      intro y hy
      exact eval_monotone ht y (ihc y hy)
  | condFalse c _ f _ _ _ _ _ hf ihc _ =>
      intro y hy
      exact eval_monotone hf y (ihc y hy)
  | uneval _ _ _ =>
      intro y hy
      simp [mustAssigned, emptyState] at hy

/-- Exact Lean mirror of `on_edge`'s assignment discharge in `source_observations.rs`:
only `&&` on the `true` edge (and recursively under `!`) discharges the RHS's
unconditional assignments. Short-circuit false edges and `||` RHS stay
strictly fail-closed (`emptyState`). -/
def onEdgeAssigned : Expr → Bool → InitState
  | .not e, truth => onEdgeAssigned e (!truth)
  | .land l r, true =>
      fun y => onEdgeAssigned l true y || mustAssigned r y || onEdgeAssigned r true y
  | _, _ => emptyState

/-- Soundness of `onEdgeAssigned`: every variable discharged on edge `truth`
is guaranteed initialized whenever `e` evaluates to `truth`. -/
theorem onEdgeAssigned_sound {e : Expr} {s s' : InitState} {truth : Bool}
    (h : Eval e s truth s') : Sound (onEdgeAssigned e truth) s' := by
  induction h with
  | not e s s' b _ ih =>
      intro y hy
      simp only [onEdgeAssigned, Bool.not_not] at hy
      exact ih y hy
  | landTrue l r s s1 s2 b2 hl hr ihl ihr =>
      cases b2 with
      | false =>
          intro y hy
          simp [onEdgeAssigned, emptyState] at hy
      | true =>
          intro y hy
          simp only [onEdgeAssigned, Bool.or_eq_true] at hy
          rcases hy with (h1 | h2) | h3
          · exact eval_monotone hr y (ihl y h1)
          · exact mustAssigned_sound hr y h2
          · exact ihr y h3
  | pure _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | assign _ _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | seqBin _ _ _ _ _ _ _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | landFalse _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | lorTrue _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | lorFalse _ _ _ _ _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | condTrue _ _ _ _ _ _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | condFalse _ _ _ _ _ _ _ _ _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy
  | uneval _ _ _ => intro y hy; simp [onEdgeAssigned, emptyState] at hy

/-- Abstract state after `walk(e, state)` (joining any short-circuited RHS
back with the pre-RHS state, so only `mustAssigned e` survives unconditionally). -/
def afterWalkExpr (e : Expr) (abs : InitState) : InitState :=
  fun y => abs y || mustAssigned e y

/-- Abstract state after `walk(e, state)` followed by `on_edge(e, truth, state)`. -/
def afterEdge (e : Expr) (truth : Bool) (abs : InitState) : InitState :=
  fun y => afterWalkExpr e abs y || onEdgeAssigned e truth y

theorem afterWalkExpr_sound {e : Expr} {abs conc conc' : InitState} {b : Bool}
    (hs : Sound abs conc) (he : Eval e conc b conc') :
    Sound (afterWalkExpr e abs) conc' := by
  intro y hy
  simp only [afterWalkExpr, Bool.or_eq_true] at hy
  rcases hy with h1 | h2
  · exact eval_monotone he y (hs y h1)
  · exact mustAssigned_sound he y h2

theorem afterEdge_sound {e : Expr} {abs conc conc' : InitState} {truth : Bool}
    (hs : Sound abs conc) (he : Eval e conc truth conc') :
    Sound (afterEdge e truth abs) conc' := by
  intro y hy
  simp only [afterEdge, Bool.or_eq_true] at hy
  rcases hy with h1 | h2
  · exact afterWalkExpr_sound hs he y h1
  · exact onEdgeAssigned_sound he y h2

theorem joinState_sound_left {a b conc : InitState} (ha : Sound a conc) :
    Sound (joinState a b) conc := by
  intro y hy
  simp only [joinState, Bool.and_eq_true] at hy
  exact ha y hy.1

theorem joinState_sound_right {a b conc : InitState} (hb : Sound b conc) :
    Sound (joinState a b) conc := by
  intro y hy
  simp only [joinState, Bool.and_eq_true] at hy
  exact hb y hy.2

/-! ## Loop models: `while` and `for` exit joins -/

/-- Post-`while` abstract state: joins the state after evaluating the first
condition (zero iterations) with the state after the body. -/
def whileExitState (cond : Expr) (abs bodyOut : InitState) : InitState :=
  joinState (afterWalkExpr cond abs) bodyOut

/-- Post-`for` abstract state: joins `entry` (after `init` and the first
`cond`, per C11 §6.8.5.3) with the state after the body and increment. -/
def forExitState (init cond : Expr) (abs bodyOut : InitState) : InitState :=
  let afterInit := afterWalkExpr init abs
  let entry := afterWalkExpr cond afterInit
  joinState entry bodyOut

/-- Zero-trip `for` exit is sound: every variable claimed initialized by
`forExitState` is initialized after executing `init` and the first `cond`. -/
theorem forExitState_zero_trip_sound {init cond : Expr}
    {abs bodyOut conc conc1 conc2 : InitState} {b1 : Bool}
    (hs : Sound abs conc)
    (hi : Eval init conc b1 conc1)
    (hc : Eval cond conc1 false conc2) :
    Sound (forExitState init cond abs bodyOut) conc2 := by
  apply joinState_sound_left
  exact afterWalkExpr_sound (afterWalkExpr_sound hs hi) hc

/-- Positive-trip `for` exit is sound whenever `bodyOut` is sound for the
post-body concrete state. -/
theorem forExitState_body_sound {init cond : Expr}
    {abs bodyOut conc' : InitState}
    (hb : Sound bodyOut conc') :
    Sound (forExitState init cond abs bodyOut) conc' :=
  joinState_sound_right hb

/-! ## Fail-closed refusal theorems & concrete census-shape witnesses -/

/-- Short-circuit false edge of `a && (v = f())` NEVER discharges `v`. -/
theorem if_false_edge_does_not_leak_and_rhs (v : Nat) :
    afterEdge (.land .pure (.assign v .pure)) false emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Post-`if` join of `if (a && (v = f())) {}` (no `else` write) NEVER discharges `v`. -/
theorem if_post_join_does_not_leak_and_rhs (v : Nat) :
    joinState
      (afterEdge (.land .pure (.assign v .pure)) true emptyState)
      (afterEdge (.land .pure (.assign v .pure)) false emptyState) v = false := by
  simp [joinState, afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Post-`if` join admits `v` when the `else` arm also writes `v`. -/
theorem if_post_join_admits_when_both_arms_write (v : Nat) :
    joinState
      (afterEdge (.land .pure (.assign v .pure)) true emptyState)
      (writeVar (afterEdge (.land .pure (.assign v .pure)) false emptyState) v) v = true := by
  simp [joinState, afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, writeVar, emptyState]

/-- `||` RHS stays strictly fail-closed on the `true` edge. -/
theorem or_true_edge_fail_closed (v : Nat) :
    afterEdge (.lor .pure (.assign v .pure)) true emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- `||` RHS stays strictly fail-closed on the `false` edge. -/
theorem or_false_edge_fail_closed (v : Nat) :
    afterEdge (.lor .pure (.assign v .pure)) false emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Negated inner `&&`: `if (x && !(y && (v = f())))` stays fail-closed on `v`. -/
theorem negated_inner_and_fail_closed (v : Nat) :
    afterEdge (.land .pure (.not (.land .pure (.assign v .pure)))) true emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Unevaluated `sizeof(v = f())` stays fail-closed on `v`. -/
theorem sizeof_assign_fail_closed (v : Nat) :
    afterEdge (.land .pure (.uneval (.assign v .pure))) true emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Ternary branch `if (x && (y ? (v = f()) : 1))` stays fail-closed on `v`. -/
theorem ternary_branch_fail_closed (v : Nat) :
    afterEdge (.land .pure (.cond .pure (.assign v .pure) .pure)) true emptyState v = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, emptyState]

/-- Census shape 1: `while (a && (rkbuf = TAILQ_FIRST(...)))` discharges `rkbuf`
on the true edge (loop body), while post-loop exit keeps `rkbuf` unproved. -/
theorem shape_while_and_assign (rkbuf : Nat) (bodyOut : InitState) :
    afterEdge (.land .pure (.assign rkbuf .pure)) true emptyState rkbuf = true ∧
      whileExitState (.land .pure (.assign rkbuf .pure)) emptyState bodyOut rkbuf = false := by
  simp [afterEdge, afterWalkExpr, whileExitState, joinState, mustAssigned,
    onEdgeAssigned, writeVar, emptyState]

/-- Census shape 2: `if (x && (n = f()) >= (o = g()))` discharges both `n` and `o`
on the true edge and neither on the false edge. -/
theorem shape_if_and_cmp_two_assigns (n o : Nat) :
    let cond := Expr.land .pure (.seqBin (.assign n .pure) (.assign o .pure))
    afterEdge cond true emptyState n = true ∧
      afterEdge cond true emptyState o = true ∧
      afterEdge cond false emptyState n = false ∧
      afterEdge cond false emptyState o = false := by
  simp [afterEdge, afterWalkExpr, mustAssigned, onEdgeAssigned, writeVar, emptyState]

/-- Census shape 3: `for (j = 0; cond; j++)` keeps `j` initialized even after
zero iterations (assuming body preserves `j`). -/
theorem for_init_persists_after_zero_trips (j : Nat) (cond : Expr) :
    let init := Expr.assign j .pure
    let afterInit := afterWalkExpr init emptyState
    forExitState init cond emptyState afterInit j = true := by
  simp [forExitState, afterWalkExpr, joinState, mustAssigned, writeVar, emptyState]

/-- Census shape 4: `for (init; (elem = f()) != 0; inc)` keeps `elem` initialized
after the loop even on zero iterations (first condition always executes). -/
theorem for_unconditional_cond_persists_after_zero_trips (elem : Nat) :
    let cond := Expr.seqBin (.assign elem .pure) .pure
    let bodyOut := writeVar emptyState elem
    forExitState .pure cond emptyState bodyOut elem = true := by
  simp [forExitState, afterWalkExpr, joinState, mustAssigned, writeVar, emptyState]

/-- Zero-trip control: `for (i = 0; i < n && (elem = f(i)) != 0; i++)` discharges
`elem` inside the body, but post-loop exit keeps `elem` unproved. -/
theorem for_and_rhs_not_after_loop (elem : Nat) (bodyOut : InitState) :
    let cond := Expr.land .pure (.seqBin (.assign elem .pure) .pure)
    afterEdge cond true emptyState elem = true ∧
      forExitState .pure cond emptyState bodyOut elem = false := by
  simp [forExitState, afterEdge, afterWalkExpr, joinState, mustAssigned,
    onEdgeAssigned, writeVar, emptyState]

/-- Zero-trip control: a write only in a `for` loop body does not survive
post-loop exit. -/
theorem for_body_only_not_after_loop (v : Nat) :
    forExitState .pure .pure emptyState (writeVar emptyState v) v = false := by
  simp [forExitState, afterWalkExpr, joinState, mustAssigned, emptyState]

end QCore.UninitConditionAssignment

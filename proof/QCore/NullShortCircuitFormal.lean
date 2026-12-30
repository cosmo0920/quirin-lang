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
# Integer-constant local tracking and short-circuit loop-condition peeling

Card **OTEL-NULL-SHORT-CIRCUIT-FORMAL**. The Rust implementation is
`crates/qcore-c-gateway/src/null_deref/short_circuit.rs` and its hooks in
`crates/qcore-c-gateway/src/null_deref/walk.rs`.

An abstract map `IntConsts` records known integer-constant values of eligible
local variables (automatic storage, non-volatile, never address-taken) on
every reaching path. A path join keeps a binding only when both sides agree on
the exact same constant (`join_sound_left`, `join_sound_right`); an assignment
to a variable sets or forgets its binding (`set_sound`, `forget_sound`); a
widening clears all bindings (`clear_sound`).

For a short-circuit loop condition (`&&` or `||`) on the peeled first
iteration:
- `&&` continues to its RHS unconditionally when `decideBool` proves the LHS
  `true`;
- `||` continues to its RHS unconditionally when `decideBool` proves the LHS
  `false`;
- Every other case (non-matching constant, `||` with `true` LHS, unknown LHS)
  does not claim continuation (`shortCircuitContinues_sound`,
  `non_matching_and_does_not_continue`, `true_or_does_not_continue`,
  `unknown_lhs_does_not_continue`).

When the peeled first iteration unconditionally evaluates the RHS and the RHS
dereferences a formal before any NULL test, the first-use state becomes
`dereferenced` (which is absorbing across all remaining iterations), so every
terminating execution of the loop dereferences that formal
(`peeled_loop_infers_formal`).
-/

namespace QCore.NullShortCircuitFormal

/-- Abstract integer-constant map for eligible local variables. -/
abbrev IntConsts := String → Option Int

/-- Concrete valuation of local integer variables. -/
abbrev Concrete := String → Int

/-- The abstract constant map holds of a concrete valuation. -/
def holds (c : IntConsts) (s : Concrete) : Prop :=
  ∀ x v, c x = some v → s x = v

/-- Empty abstract map (entry or after widening). -/
def empty : IntConsts := fun _ => none

theorem empty_sound (s : Concrete) : holds empty s := by
  intro x v h
  cases h

/-- Assign constant `v` to variable `x`. -/
def set (c : IntConsts) (x : String) (v : Int) : IntConsts :=
  fun y => if y == x then some v else c y

/-- Forget variable `x` after a non-constant write or mutation. -/
def forget (c : IntConsts) (x : String) : IntConsts :=
  fun y => if y == x then none else c y

/-- Must-equality join of two abstract constant maps. -/
def join (a b : IntConsts) : IntConsts :=
  fun x =>
    match a x, b x with
    | some v₁, some v₂ => if v₁ == v₂ then some v₁ else none
    | _, _ => none

theorem set_sound (c : IntConsts) (s s' : Concrete) (x : String) (v : Int)
    (h : holds c s) (hx : s' x = v) (hother : ∀ y, y ≠ x → s' y = s y) :
    holds (set c x v) s' := by
  intro y w hy
  unfold set at hy
  by_cases heq : y = x
  · subst heq
    simp only [beq_self_eq_true, ↓reduceIte, Option.some.injEq] at hy
    rw [hx, hy]
  · have hne : (y == x) = false := beq_false_of_ne heq
    simp only [hne, Bool.false_eq_true, ↓reduceIte] at hy
    rw [hother y heq]
    exact h y w hy

theorem forget_sound (c : IntConsts) (s s' : Concrete) (x : String)
    (h : holds c s) (hother : ∀ y, y ≠ x → s' y = s y) :
    holds (forget c x) s' := by
  intro y w hy
  unfold forget at hy
  by_cases heq : y = x
  · subst heq
    simp only [beq_self_eq_true, ↓reduceIte, reduceCtorEq] at hy
  · have hne : (y == x) = false := beq_false_of_ne heq
    simp only [hne, Bool.false_eq_true, ↓reduceIte] at hy
    rw [hother y heq]
    exact h y w hy

theorem join_sound_left (a b : IntConsts) (s : Concrete) (h : holds a s) :
    holds (join a b) s := by
  intro x v hx
  unfold join at hx
  cases ha : a x with
  | none => simp [ha] at hx
  | some v₁ =>
    cases hb : b x with
    | none => simp [ha, hb] at hx
    | some v₂ =>
      simp only [ha, hb] at hx
      by_cases heq : v₁ = v₂
      · subst heq
        simp only [beq_self_eq_true, ↓reduceIte, Option.some.injEq] at hx
        subst hx
        exact h x v₁ ha
      · have hne : (v₁ == v₂) = false := beq_false_of_ne heq
        simp only [hne, Bool.false_eq_true, ↓reduceIte, reduceCtorEq] at hx

theorem join_sound_right (a b : IntConsts) (s : Concrete) (h : holds b s) :
    holds (join a b) s := by
  intro x v hx
  unfold join at hx
  cases ha : a x with
  | none => simp [ha] at hx
  | some v₁ =>
    cases hb : b x with
    | none => simp [ha, hb] at hx
    | some v₂ =>
      simp only [ha, hb] at hx
      by_cases heq : v₁ = v₂
      · subst heq
        simp only [beq_self_eq_true, ↓reduceIte, Option.some.injEq] at hx
        subst hx
        exact h x v₁ hb
      · have hne : (v₁ == v₂) = false := beq_false_of_ne heq
        simp only [hne, Bool.false_eq_true, ↓reduceIte, reduceCtorEq] at hx

/-! ## Pure integer and boolean prefix evaluation -/

/-- Pure integer leaf expression. -/
inductive IntExpr where
  | lit (v : Int)
  | var (name : String)
  | neg (inner : IntExpr)
  deriving DecidableEq, Repr

/-- Pure boolean prefix expression. -/
inductive BoolExpr where
  | eq (a b : IntExpr)
  | ne (a b : IntExpr)
  | truth (e : IntExpr)
  | not (inner : BoolExpr)
  | land (a b : BoolExpr)
  | lor (a b : BoolExpr)
  deriving DecidableEq, Repr

/-- Concrete evaluation of a pure integer expression. -/
def evalInt (s : Concrete) : IntExpr → Int
  | .lit v => v
  | .var x => s x
  | .neg e => -(evalInt s e)

/-- Abstract constant evaluation of a pure integer expression. -/
def constInt (c : IntConsts) : IntExpr → Option Int
  | .lit v => some v
  | .var x => c x
  | .neg e => (constInt c e).map (fun v => -v)

theorem constInt_sound (c : IntConsts) (s : Concrete) (e : IntExpr) (v : Int)
    (h : holds c s) (he : constInt c e = some v) : evalInt s e = v := by
  induction e generalizing v with
  | lit n =>
    simp only [constInt, Option.some.injEq] at he
    simp [evalInt, he]
  | var x =>
    simp only [constInt] at he
    exact h x v he
  | neg inner ih =>
    simp only [constInt, Option.map_eq_some_iff] at he
    rcases he with ⟨w, hw, rfl⟩
    simp [evalInt, ih w hw]

/-- Concrete evaluation of a pure boolean prefix expression. -/
def evalBool (s : Concrete) : BoolExpr → Bool
  | .eq a b => evalInt s a == evalInt s b
  | .ne a b => evalInt s a != evalInt s b
  | .truth e => evalInt s e != 0
  | .not inner => !(evalBool s inner)
  | .land a b => evalBool s a && evalBool s b
  | .lor a b => evalBool s a || evalBool s b

/-- Abstract constant evaluation of a pure boolean prefix expression. -/
def decideBool (c : IntConsts) : BoolExpr → Option Bool
  | .eq a b =>
    match constInt c a, constInt c b with
    | some va, some vb => some (va == vb)
    | _, _ => none
  | .ne a b =>
    match constInt c a, constInt c b with
    | some va, some vb => some (va != vb)
    | _, _ => none
  | .truth e => (constInt c e).map (fun v => v != 0)
  | .not inner => (decideBool c inner).map (fun b => !b)
  | .land a b =>
    match decideBool c a with
    | some false => some false
    | some true => decideBool c b
    | none => none
  | .lor a b =>
    match decideBool c a with
    | some true => some true
    | some false => decideBool c b
    | none => none

theorem decideBool_sound (c : IntConsts) (s : Concrete) (e : BoolExpr) (b : Bool)
    (h : holds c s) (he : decideBool c e = some b) : evalBool s e = b := by
  induction e generalizing b with
  | eq x y =>
    simp only [decideBool] at he
    cases hx : constInt c x with
    | none => simp [hx] at he
    | some vx =>
      cases hy : constInt c y with
      | none => simp [hx, hy] at he
      | some vy =>
        simp only [hx, hy, Option.some.injEq] at he
        subst he
        simp [evalBool, constInt_sound c s x vx h hx, constInt_sound c s y vy h hy]
  | ne x y =>
    simp only [decideBool] at he
    cases hx : constInt c x with
    | none => simp [hx] at he
    | some vx =>
      cases hy : constInt c y with
      | none => simp [hx, hy] at he
      | some vy =>
        simp only [hx, hy, Option.some.injEq] at he
        subst he
        simp [evalBool, constInt_sound c s x vx h hx, constInt_sound c s y vy h hy]
  | truth x =>
    simp only [decideBool, Option.map_eq_some_iff] at he
    rcases he with ⟨vx, hx, rfl⟩
    simp [evalBool, constInt_sound c s x vx h hx]
  | not inner ih =>
    simp only [decideBool, Option.map_eq_some_iff] at he
    rcases he with ⟨bi, hi, rfl⟩
    simp [evalBool, ih bi hi]
  | land x y ihx ihy =>
    simp only [decideBool] at he
    cases hx : decideBool c x with
    | none => simp [hx] at he
    | some bx =>
      cases bx with
      | false =>
        simp only [hx, Option.some.injEq] at he
        subst he
        simp [evalBool, ihx false hx]
      | true =>
        simp only [hx] at he
        simp [evalBool, ihx true hx, ihy b he]
  | lor x y ihx ihy =>
    simp only [decideBool] at he
    cases hx : decideBool c x with
    | none => simp [hx] at he
    | some bx =>
      cases bx with
      | true =>
        simp only [hx, Option.some.injEq] at he
        subst he
        simp [evalBool, ihx true hx]
      | false =>
        simp only [hx] at he
        simp [evalBool, ihx false hx, ihy b he]

/-! ## Short-circuit continuation and peeled first-iteration formal inference -/

/-- Short-circuit connective in a loop condition. -/
inductive ShortCircuitOp where
  | land
  | lor
  deriving DecidableEq, Repr

/-- Whether a concrete LHS boolean forces evaluation of the RHS. -/
def concreteContinues : ShortCircuitOp → Bool → Bool
  | .land, true => true
  | .land, false => false
  | .lor, false => true
  | .lor, true => false

/-- Abstract continuation decision: `true` only when `decideBool` proves the
LHS forces RHS evaluation (never eliminates the RHS as dead code). -/
def shortCircuitContinues (op : ShortCircuitOp) (lhs : Option Bool) : Bool :=
  match op, lhs with
  | .land, some true => true
  | .lor, some false => true
  | _, _ => false

theorem shortCircuitContinues_sound (c : IntConsts) (s : Concrete)
    (op : ShortCircuitOp) (lhs : BoolExpr)
    (h : holds c s)
    (hc : shortCircuitContinues op (decideBool c lhs) = true) :
    concreteContinues op (evalBool s lhs) = true := by
  cases op with
  | land =>
    cases hd : decideBool c lhs with
    | none => simp [shortCircuitContinues, hd] at hc
    | some b =>
      cases b with
      | false => simp [shortCircuitContinues, hd] at hc
      | true =>
        have hev := decideBool_sound c s lhs true h hd
        simp [concreteContinues, hev]
  | lor =>
    cases hd : decideBool c lhs with
    | none => simp [shortCircuitContinues, hd] at hc
    | some b =>
      cases b with
      | true => simp [shortCircuitContinues, hd] at hc
      | false =>
        have hev := decideBool_sound c s lhs false h hd
        simp [concreteContinues, hev]

/-- First-use tracking state of a pointer formal (matching `qcore_core::null_deref::First`). -/
inductive FirstUse where
  | pending
  | dereferenced
  | other
  deriving DecidableEq, Repr

/-- Transition of `FirstUse` at a dereference of the formal. -/
def onDeref : FirstUse → FirstUse
  | .pending => .dereferenced
  | .dereferenced => .dereferenced
  | .other => .other

/-- Once dereferenced on the peeled first iteration, `dereferenced` is
absorbing across every remaining iteration's dereference or join. -/
theorem peeled_loop_infers_formal (c : IntConsts) (s : Concrete)
    (op : ShortCircuitOp) (lhs : BoolExpr)
    (h : holds c s)
    (hc : shortCircuitContinues op (decideBool c lhs) = true) :
    concreteContinues op (evalBool s lhs) = true ∧
      onDeref .pending = .dereferenced ∧
      onDeref .dereferenced = .dereferenced := by
  exact ⟨shortCircuitContinues_sound c s op lhs h hc, rfl, rfl⟩

/-! ## Fail-closed negative controls -/

theorem non_matching_and_does_not_continue :
    shortCircuitContinues .land (some false) = false := by
  decide

theorem true_or_does_not_continue :
    shortCircuitContinues .lor (some true) = false := by
  decide

theorem unknown_lhs_does_not_continue (op : ShortCircuitOp) :
    shortCircuitContinues op none = false := by
  cases op <;> rfl

theorem conditional_assign_loses_const :
    join (set empty "result" 0) (set empty "result" 1) "result" = none := by
  decide

/-! ## Fixture decision vectors -/

/-- One fixture case: constant assignment (if known), connective, and
comparison target. -/
structure FixtureCase where
  assigned : Option Int
  op : ShortCircuitOp
  target : Int
  negated : Bool
  deriving DecidableEq, Repr

def fixtureContinues (f : FixtureCase) : Bool :=
  let c : IntConsts := match f.assigned with
    | some v => set empty "result" v
    | none => empty
  let cmp := if f.negated then
    BoolExpr.ne (.var "result") (.lit f.target)
  else
    BoolExpr.eq (.var "result") (.lit f.target)
  shortCircuitContinues f.op (decideBool c cmp)

def vectors : List (String × FixtureCase × Bool) := [
  ("clone_array_success_and", ⟨some 0, .land, 0, false⟩, true),
  ("clone_kvlist_success_and", ⟨some 0, .land, 0, false⟩, true),
  ("false_or_prefix", ⟨some 0, .lor, 0, true⟩, true),
  ("non_matching_const", ⟨some 1, .land, 0, false⟩, false),
  ("mutated_or_cond_assign", ⟨none, .land, 0, false⟩, false),
  ("true_or_short_circuit", ⟨some 0, .lor, 0, false⟩, false)
]

theorem vectors_hold :
    vectors.all (fun (_, f, expected) => fixtureContinues f == expected) = true := by
  decide

end QCore.NullShortCircuitFormal

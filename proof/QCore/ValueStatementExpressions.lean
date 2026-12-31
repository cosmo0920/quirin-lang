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

import QCore.ScalarTypes
import QCore.ScalarTypedErrors

/-! Nested value-statement expressions and flattening to checked temporary
steps (card `W48-QR-VALUE-STATEMENT-EXPRESSIONS`).

The Lean model of `qcore_core::scalar_values::Decider::decide_expr` shared by
the extern, task, and buffer value-statement routes:

* nested expressions (`VExpr`) with unary negation, binary arithmetic,
  comparisons, and `as` conversions;
* bidirectional type synthesis (`synth`) and checking/flattening (`elabExpr`)
  into a left-to-right post-order sequence of atomic `CheckedStep`s;
* exact value and first-error preservation between direct big-step evaluation
  of the nested expression and sequential evaluation of the flattened steps,
  for both statically folded and runtime subexpressions
  (`elabExpr_preserves_eval`, `decideExpr_preserves_eval`);
* fail-closed refusal on type mismatch, missing `throws<ArithmeticError>`
  permission for runtime fallible operations, and missing `partial_eq` /
  `partial_ord` permission for float comparisons. -/
namespace QCore.ValueStatementExpressions

open QCore.ScalarTypes
open QCore.ScalarTypedErrors

/-- Scalar type in a value statement, including IEEE floats for float-effect
permission checking. -/
inductive VTy where
  | scalar (ty : Ty)
  | f32
  | f64
  deriving DecidableEq, Repr

def VTy.isFloat : VTy → Bool
  | .f32 | .f64 => true
  | .scalar _ => false

def VTy.isBool : VTy → Bool
  | .scalar .bool => true
  | _ => false

/-- Comparison effect required for a float comparison. -/
inductive FloatEffect where
  | partialEq
  | partialOrd
  deriving DecidableEq, Repr

def FloatEffect.ofCmp : Cmp → FloatEffect
  | .eq | .ne => .partialEq
  | .lt | .le | .gt | .ge => .partialOrd

def isOrderingCmp : Cmp → Bool
  | .eq | .ne => false
  | .lt | .le | .gt | .ge => true

/-- Permissions declared on the enclosing function's effect row. -/
structure Perm where
  throwsArith : Bool
  partialEq : Bool
  partialOrd : Bool
  deriving DecidableEq, Repr

def Perm.hasFloatEffect (p : Perm) : FloatEffect → Bool
  | .partialEq => p.partialEq
  | .partialOrd => p.partialOrd

/-- Checked unary negation on the typed error path (`0 - a`). -/
def negateE (t : Option Width) (ty : Ty) (a : Int) : Except ArithError Int :=
  checkedE t .sub ty 0 a

/-- Total-conversion predicate for integer/float pairs. -/
def conversionIsTotal (t : Option Width) : VTy → VTy → Bool
  | .scalar src, .scalar dst =>
    if src = .bool ∨ dst = .bool then false
    else
      match src.range t, dst.range t with
      | some (slo, shi), some (dlo, dhi) => decide (dlo ≤ slo) && decide (shi ≤ dhi)
      | _, _ => false
  | .f32, .f32 | .f64, .f64 | .f32, .f64 => true
  | _, _ => false

/-- Nested value-statement expression tree. -/
inductive VExpr where
  | var (id : Nat)
  | litInt (n : Int)
  | litBool (b : Bool)
  | litFloat (bits : Int)
  | binary (op : Op) (a b : VExpr)
  | compare (cmp : Cmp) (a b : VExpr)
  | negate (a : VExpr)
  | convert (a : VExpr) (to : VTy)
  deriving DecidableEq, Repr

/-- Refusal reasons produced fail-closed by the value-statement checker. -/
inductive Refusal where
  | unboundVar (id : Nat)
  | mixedTypes (left right : VTy)
  | notAnInteger
  | literalOutOfRange
  | literalKind
  | noConversion
  | noRecordedTarget
  | noFloatRem
  | staticFault (err : ArithError)
  | needsArithPermission
  | needsFloatEffect (effect : FloatEffect)
  deriving DecidableEq, Repr

/-- Static environment: each bound variable has a type and an optional
check-time folded value. -/
abbrev StaticEnv := Nat → Option (VTy × Option Int)

/-- Dynamic environment: each bound variable holds its runtime integer/bit
representation. -/
abbrev DynEnv := Nat → Int

/-- Agreement between the static environment's known constants and the dynamic
environment's runtime values. -/
def EnvAgrees (senv : StaticEnv) (denv : DynEnv) : Prop :=
  ∀ id ty k, senv id = some (ty, some k) → denv id = k

/-- An operand in a flattened checked step. -/
inductive StepOperand where
  | var (id : Nat)
  | temp (idx : Nat)
  | const (v : Int)
  deriving DecidableEq, Repr

/-- An atomic operation in a flattened checked step. -/
inductive StepOp where
  | binary (op : Op) (ty : VTy) (a b : StepOperand)
  | compare (cmp : Cmp) (ty : VTy) (a b : StepOperand)
  | negate (ty : VTy) (a : StepOperand)
  | convert (fromTy toTy : VTy) (a : StepOperand)
  | copy (a : StepOperand)
  deriving DecidableEq, Repr

/-- One checked, flattened step in left-to-right post-order. -/
structure CheckedStep where
  op : StepOp
  ty : VTy
  known : Option Int
  raises : Bool
  deriving DecidableEq, Repr

/-- Atomic semantics of binary operations (exact checked integer ops; abstract
total float ops represented as deterministic integer-bit functions). -/
def evalBinaryAtom (t : Option Width) (op : Op) (ty : VTy) (a b : Int) :
    Except ArithError Int :=
  match ty with
  | .scalar s => checkedE t op s a b
  | .f32 | .f64 => .ok (exact op a b)

/-- Atomic semantics of unary negation. -/
def evalNegateAtom (t : Option Width) (ty : VTy) (a : Int) :
    Except ArithError Int :=
  match ty with
  | .scalar s => negateE t s a
  | .f32 | .f64 => .ok (-a)

/-- Atomic semantics of comparison. -/
def evalCompareAtom (cmp : Cmp) (ty : VTy) (a b : Int) : Int :=
  match ty with
  | .scalar s =>
    match compare cmp s a b with
    | some true => 1
    | _ => 0
  | .f32 | .f64 =>
    match compare cmp .i64 a b with
    | some true => 1
    | _ => 0

/-- Atomic semantics of explicit conversion. -/
def evalConvertAtom (t : Option Width) (fromTy toTy : VTy) (a : Int) :
    Except ArithError Int :=
  match fromTy, toTy with
  | .scalar s, .scalar d => convertE t s d a
  | _, _ => .ok a

/-- Bidirectional type synthesis, matching `source.scalar-calls.v1`. -/
def synth (senv : StaticEnv) : VExpr → Except Refusal (Option VTy)
  | .var id =>
    match senv id with
    | some (ty, _) => .ok (some ty)
    | none => .error (.unboundVar id)
  | .litInt _ | .litFloat _ => .ok none
  | .litBool _ => .ok (some (.scalar .bool))
  | .compare _ _ _ => .ok (some (.scalar .bool))
  | .convert _ to => .ok (some to)
  | .negate x =>
    match synth senv x with
    | .error e => .error e
    | .ok (some (.scalar .bool)) => .error .notAnInteger
    | .ok ty => .ok ty
  | .binary _ a b =>
    match synth senv a, synth senv b with
    | .error e, _ => .error e
    | _, .error e => .error e
    | .ok (some (.scalar .bool)), _ | _, .ok (some (.scalar .bool)) => .error .notAnInteger
    | .ok (some l), .ok (some r) =>
      if l = r then .ok (some l) else .error (.mixedTypes l r)
    | .ok (some ty), .ok none | .ok none, .ok (some ty) => .ok (some ty)
    | .ok none, .ok none => .ok none

/-- Whether a literal-only expression contains a float literal. -/
def hasFloatLit : VExpr → Bool
  | .litFloat _ => true
  | .negate x => hasFloatLit x
  | .binary _ a b => hasFloatLit a || hasFloatLit b
  | _ => false

/-- Default type for a literal-only expression. -/
def literalDefault (e : VExpr) : VTy :=
  if hasFloatLit e then .f64 else .scalar .i32

/-- Source type for a conversion `a as to`: `synth a` when known, otherwise
`to` if both `to` and `literalDefault a` are floats, else `literalDefault a`. -/
def convertFromTy (senv : StaticEnv) (a : VExpr) (to : VTy) : Except Refusal VTy :=
  match synth senv a with
  | .error e => .error e
  | .ok (some ty) => .ok ty
  | .ok none =>
    let d := literalDefault a
    .ok (if to.isFloat && d.isFloat then to else d)

/-- Width check for a scalar type under recorded target `t`. -/
def checkWidth (t : Option Width) : VTy → Except Refusal Unit
  | .scalar s =>
    if s = .bool then .ok ()
    else
      match s.range t with
      | some _ => .ok ()
      | none => .error .noRecordedTarget
  | .f32 | .f64 => .ok ()

/-- Bidirectional elaboration, constant folding, permission checking, and
left-to-right post-order flattening into `CheckedStep`s. -/
def elabExpr (t : Option Width) (perm : Perm) (senv : StaticEnv)
    (want : VTy) (e : VExpr) (base : Nat) :
    Except Refusal (List CheckedStep × StepOperand × Option Int) :=
  match e with
  | .var id =>
    match senv id with
    | none => .error (.unboundVar id)
    | some (ty, known) =>
      if ty ≠ want then .error (.mixedTypes want ty)
      else
        match checkWidth t ty with
        | .error e => .error e
        | .ok () => .ok ([], .var id, known)
  | .litInt n =>
    match want with
    | .scalar .bool => .error .literalOutOfRange
    | .f32 | .f64 => .error .literalKind
    | .scalar s =>
      match checkWidth t (.scalar s) with
      | .error e => .error e
      | .ok () =>
        if fits t s n then .ok ([], .const n, some n)
        else .error .literalOutOfRange
  | .litBool b =>
    if want ≠ .scalar .bool then .error (.mixedTypes want (.scalar .bool))
    else
      let v : Int := if b then 1 else 0
      .ok ([], .const v, some v)
  | .litFloat bits =>
    if !want.isFloat then .error .literalKind
    else .ok ([], .const bits, some bits)
  | .negate x =>
    if want.isBool then .error .notAnInteger
    else
      match checkWidth t want with
      | .error e => .error e
      | .ok () =>
        match elabExpr t perm senv want x base with
        | .error e => .error e
        | .ok (sx, ox, kx) =>
          let foldRes : Except Refusal (Option Int) :=
            match kx with
            | some vx =>
              match evalNegateAtom t want vx with
              | .ok r => .ok (some r)
              | .error err => .error (.staticFault err)
            | none => .ok none
          match foldRes with
          | .error e => .error e
          | .ok known =>
            let raises := known.isNone && !want.isFloat
            if raises && !perm.throwsArith then .error .needsArithPermission
            else
              let step : CheckedStep := {
                op := .negate want ox
                ty := want
                known := known
                raises := raises
              }
              .ok (sx ++ [step], .temp (base + sx.length), known)
  | .binary op a b =>
    if want.isBool then .error .notAnInteger
    else if want.isFloat && op = .rem then .error .noFloatRem
    else
      match checkWidth t want with
      | .error e => .error e
      | .ok () =>
        match elabExpr t perm senv want a base with
        | .error e => .error e
        | .ok (sa, oa, ka) =>
          match elabExpr t perm senv want b (base + sa.length) with
          | .error e => .error e
          | .ok (sb, ob, kb) =>
            let foldRes : Except Refusal (Option Int) :=
              match ka, kb with
              | some va, some vb =>
                match evalBinaryAtom t op want va vb with
                | .ok r => .ok (some r)
                | .error err => .error (.staticFault err)
              | _, _ => .ok none
            match foldRes with
            | .error e => .error e
            | .ok known =>
              let raises := known.isNone && !want.isFloat
              if raises && !perm.throwsArith then .error .needsArithPermission
              else
                let step : CheckedStep := {
                  op := .binary op want oa ob
                  ty := want
                  known := known
                  raises := raises
                }
                .ok (sa ++ sb ++ [step], .temp (base + sa.length + sb.length), known)
  | .compare cmp a b =>
    if want ≠ .scalar .bool then .error (.mixedTypes want (.scalar .bool))
    else
      match synth senv a, synth senv b with
      | .error e, _ => .error e
      | _, .error e => .error e
      | .ok lt, .ok rt =>
        let opTyRes : Except Refusal VTy :=
          match lt, rt with
          | some l, some r => if l = r then .ok l else .error (.mixedTypes l r)
          | some ty, none | none, some ty => .ok ty
          | none, none =>
            let l := literalDefault a
            let r := literalDefault b
            if l = r then .ok l else .error .literalKind
        match opTyRes with
        | .error e => .error e
        | .ok opTy =>
          if opTy.isBool && isOrderingCmp cmp then .error .notAnInteger
          else
            match checkWidth t opTy with
            | .error e => .error e
            | .ok () =>
              if opTy.isFloat && !perm.hasFloatEffect (FloatEffect.ofCmp cmp) then
                .error (.needsFloatEffect (FloatEffect.ofCmp cmp))
              else
                match elabExpr t perm senv opTy a base with
                | .error e => .error e
                | .ok (sa, oa, ka) =>
                  match elabExpr t perm senv opTy b (base + sa.length) with
                  | .error e => .error e
                  | .ok (sb, ob, kb) =>
                    let known : Option Int :=
                      match ka, kb with
                      | some va, some vb => some (evalCompareAtom cmp opTy va vb)
                      | _, _ => none
                    let step : CheckedStep := {
                      op := .compare cmp opTy oa ob
                      ty := .scalar .bool
                      known := known
                      raises := false
                    }
                    .ok (sa ++ sb ++ [step], .temp (base + sa.length + sb.length), known)
  | .convert a to =>
    if want ≠ to then .error (.mixedTypes want to)
    else
      match convertFromTy senv a to with
      | .error e => .error e
      | .ok fromTy =>
        if fromTy.isBool || to.isBool then .error .noConversion
        else
          match checkWidth t fromTy with
          | .error e => .error e
          | .ok () =>
            match checkWidth t to with
            | .error e => .error e
            | .ok () =>
            match elabExpr t perm senv fromTy a base with
            | .error e => .error e
            | .ok (sa, oa, ka) =>
              let foldRes : Except Refusal (Option Int) :=
                match ka with
                | some va =>
                  match evalConvertAtom t fromTy to va with
                  | .ok r => .ok (some r)
                  | .error err => .error (.staticFault err)
                | none => .ok none
              match foldRes with
              | .error e => .error e
              | .ok known =>
                let raises := known.isNone && !(conversionIsTotal t fromTy to)
                if raises && !perm.throwsArith then .error .needsArithPermission
                else
                  let step : CheckedStep := {
                    op := .convert fromTy to oa
                    ty := to
                    known := known
                    raises := raises
                  }
                  .ok (sa ++ [step], .temp (base + sa.length), known)

/-- Direct big-step evaluator for a nested expression at expected type `want`,
evaluating subexpressions left-to-right and returning either the exact value
or the first `ArithError`. -/
def evalExpr (t : Option Width) (senv : StaticEnv) (denv : DynEnv)
    (want : VTy) (e : VExpr) : Except ArithError Int :=
  match e with
  | .var id => .ok (denv id)
  | .litInt n => .ok n
  | .litBool b => .ok (if b then 1 else 0)
  | .litFloat bits => .ok bits
  | .negate x =>
    match evalExpr t senv denv want x with
    | .error err => .error err
    | .ok vx => evalNegateAtom t want vx
  | .binary op a b =>
    match evalExpr t senv denv want a with
    | .error err => .error err
    | .ok va =>
      match evalExpr t senv denv want b with
      | .error err => .error err
      | .ok vb => evalBinaryAtom t op want va vb
  | .compare cmp a b =>
    let opTy : VTy :=
      match synth senv a, synth senv b with
      | .ok (some l), _ => l
      | .ok none, .ok (some r) => r
      | _, _ => literalDefault a
    match evalExpr t senv denv opTy a with
    | .error err => .error err
    | .ok va =>
      match evalExpr t senv denv opTy b with
      | .error err => .error err
      | .ok vb => .ok (evalCompareAtom cmp opTy va vb)
  | .convert a to =>
    let fromTy : VTy :=
      match convertFromTy senv a to with
      | .ok ty => ty
      | .error _ => literalDefault a
    match evalExpr t senv denv fromTy a with
    | .error err => .error err
    | .ok va => evalConvertAtom t fromTy to va

/-- Read an operand from the dynamic environment and temporary store. -/
def readOperand (denv : DynEnv) (temps : List Int) : StepOperand → Int
  | .var id => denv id
  | .temp idx => temps.getD idx 0
  | .const v => v

/-- Execute one flattened step against the current temporary store. -/
def evalStep (t : Option Width) (denv : DynEnv) (temps : List Int)
    (step : CheckedStep) : Except ArithError Int :=
  match step.op with
  | .binary op ty a b =>
    evalBinaryAtom t op ty (readOperand denv temps a) (readOperand denv temps b)
  | .compare cmp ty a b =>
    .ok (evalCompareAtom cmp ty (readOperand denv temps a) (readOperand denv temps b))
  | .negate ty a =>
    evalNegateAtom t ty (readOperand denv temps a)
  | .convert fromTy toTy a =>
    evalConvertAtom t fromTy toTy (readOperand denv temps a)
  | .copy a => .ok (readOperand denv temps a)

/-- Execute a list of flattened steps sequentially, appending each temporary
value and stopping at the first error. -/
def evalSteps (t : Option Width) (denv : DynEnv) :
    List Int → List CheckedStep → Except ArithError (List Int)
  | temps, [] => .ok temps
  | temps, s :: rest =>
    match evalStep t denv temps s with
    | .error err => .error err
    | .ok v => evalSteps t denv (temps ++ [v]) rest

/-- Running `evalSteps` over `xs ++ ys` splits cleanly at the boundary. -/
theorem evalSteps_append (t : Option Width) (denv : DynEnv)
    (temps : List Int) (xs ys : List CheckedStep) :
    evalSteps t denv temps (xs ++ ys) =
      match evalSteps t denv temps xs with
      | .error err => .error err
      | .ok temps' => evalSteps t denv temps' ys := by
  induction xs generalizing temps with
  | nil => simp [evalSteps]
  | cons s rest ih =>
    simp only [List.cons_append, evalSteps]
    cases evalStep t denv temps s with
    | error err => rfl
    | ok v => exact ih (temps ++ [v])

/-- Running `evalSteps` on a singleton list `[s]`. -/
theorem evalSteps_singleton (t : Option Width) (denv : DynEnv)
    (temps : List Int) (s : CheckedStep) :
    evalSteps t denv temps [s] =
      match evalStep t denv temps s with
      | .error err => .error err
      | .ok v => .ok (temps ++ [v]) := by
  simp [evalSteps]

/-- All temporary indices inside an operand are strictly less than `bound`. -/
def OperandBounded (bound : Nat) : StepOperand → Prop
  | .var _ => True
  | .const _ => True
  | .temp idx => idx < bound

/-- Appending extra temporaries after `temps` does not change reading any
operand bounded by `temps.length`. -/
theorem readOperand_append (denv : DynEnv) (temps extra : List Int)
    (op : StepOperand) (hb : OperandBounded temps.length op) :
    readOperand denv (temps ++ extra) op = readOperand denv temps op := by
  cases op with
  | var _ => rfl
  | const _ => rfl
  | temp idx =>
    simp only [readOperand, List.getD]
    have h1 : (temps ++ extra)[idx]? = temps[idx]? := List.getElem?_append_left hb
    rw [h1]

/-- Successful `evalSteps` only appends to `temps`, preserving every prior
element and increasing length by `steps.length`. -/
theorem evalSteps_extends (t : Option Width) (denv : DynEnv)
    (temps temps' : List Int) (steps : List CheckedStep)
    (h : evalSteps t denv temps steps = .ok temps') :
    ∃ suffix, temps' = temps ++ suffix ∧ suffix.length = steps.length := by
  induction steps generalizing temps temps' with
  | nil =>
    simp only [evalSteps] at h
    cases h
    exact ⟨[], by simp, rfl⟩
  | cons s rest ih =>
    simp only [evalSteps] at h
    cases hs : evalStep t denv temps s with
    | error err => simp [hs] at h
    | ok v =>
      simp [hs] at h
      obtain ⟨suffix, hcat, hlen⟩ := ih (temps ++ [v]) temps' h
      refine ⟨v :: suffix, ?_, ?_⟩
      · simp [hcat, List.append_assoc]
      · simp [hlen]

/-- **Core preservation theorem**: for every nested expression `e` that
`elabExpr` admits into `(steps, op, known)`:
1. `op` is bounded by `temps.length + steps.length`;
2. executing `evalSteps t denv temps steps` either returns the exact same
   first error as `evalExpr t senv denv want e`, or succeeds with an extended
   temporary store whose `op` reads the exact value of `evalExpr`;
3. whenever `known = some k`, `evalExpr` succeeds with `k` (so folded
   subexpressions never disagree with dynamic evaluation and never raise). -/
theorem elabExpr_preserves_eval (t : Option Width) (perm : Perm)
    (senv : StaticEnv) (denv : DynEnv) (hEnv : EnvAgrees senv denv) :
    ∀ (e : VExpr) (want : VTy) (temps : List Int)
      (steps : List CheckedStep) (resOp : StepOperand) (known : Option Int),
      elabExpr t perm senv want e temps.length = .ok (steps, resOp, known) →
      OperandBounded (temps.length + steps.length) resOp ∧
      (∀ k, known = some k → evalExpr t senv denv want e = .ok k) ∧
      (match evalExpr t senv denv want e with
       | .error err => evalSteps t denv temps steps = .error err
       | .ok v =>
         ∃ temps', evalSteps t denv temps steps = .ok temps' ∧
           readOperand denv temps' resOp = v) := by
  intro e
  induction e with
  | var id =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    cases hvar : senv id with
    | none => simp [hvar] at helab
    | some p =>
      rcases p with ⟨ty, k⟩
      simp only [hvar] at helab
      split at helab
      · contradiction
      · rename_i hty
        have hEq : ty = want := Classical.byContradiction hty
        cases hw : checkWidth t ty <;> simp [hw] at helab
        rcases helab with ⟨rfl, rfl, rfl⟩
        refine ⟨trivial, ?_, ?_⟩
        · intro kv hk
          subst hk
          simp [evalExpr, hEnv id ty kv hvar]
        · simp [evalExpr, evalSteps, readOperand]
  | litInt n =>
    intro want temps steps resOp known helab
    cases want with
    | f32 => simp [elabExpr] at helab
    | f64 => simp [elabExpr] at helab
    | scalar s =>
      cases s with
      | bool => simp [elabExpr] at helab
      | _ =>
        simp only [elabExpr] at helab
        split at helab
        · contradiction
        · split at helab
          · rcases helab with ⟨rfl, rfl, rfl⟩
            exact ⟨trivial, fun k hk => by cases hk; rfl, by simp [evalExpr, evalSteps, readOperand]⟩
          · contradiction
  | litBool b =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · rcases helab with ⟨rfl, rfl, rfl⟩
      exact ⟨trivial, fun k hk => by cases hk; rfl, by simp [evalExpr, evalSteps, readOperand]⟩
  | litFloat bits =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · rcases helab with ⟨rfl, rfl, rfl⟩
      exact ⟨trivial, fun k hk => by cases hk; rfl, by simp [evalExpr, evalSteps, readOperand]⟩
  | negate x ih =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · cases hw : checkWidth t want <;> simp [hw] at helab
      cases hx : elabExpr t perm senv want x temps.length with
      | error e => simp [hx] at helab
      | ok rx =>
        rcases rx with ⟨sx, ox, kx⟩
        simp only [hx] at helab
        have ⟨hbx, hkx, hevx⟩ := ih want temps sx ox kx hx
        cases hfold : (match kx with
          | some vx => match evalNegateAtom t want vx with
            | .ok r => Except.ok (some r)
            | .error err => Except.error (Refusal.staticFault err)
          | none => Except.ok none) with
        | error e => simp [hfold] at helab
        | ok kn =>
          simp only [hfold] at helab
          split at helab
          · contradiction
          · rcases helab with ⟨rfl, rfl, rfl⟩
            refine ⟨?_, ?_, ?_⟩
            · simp [OperandBounded]
            · intro k hk
              subst hk
              cases kx with
              | none => simp at hfold
              | some vx =>
                simp only at hfold
                cases hneg : evalNegateAtom t want vx with
                | error err => simp [hneg] at hfold
                | ok r =>
                  simp [hneg] at hfold
                  subst hfold
                  have hvx := hkx vx rfl
                  simp [evalExpr, hvx, hneg]
            · simp only [evalExpr]
              cases hxval : evalExpr t senv denv want x with
              | error err =>
                rw [hxval] at hevx
                simp [evalSteps_append, hevx]
              | ok vx =>
                rw [hxval] at hevx
                obtain ⟨temps1, hsteps1, hread1⟩ := hevx
                obtain ⟨suf1, hcat1, hlen1⟩ := evalSteps_extends t denv temps temps1 sx hsteps1
                simp only [evalSteps_append, hsteps1, evalSteps_singleton, evalStep, hread1]
                cases hneg : evalNegateAtom t want vx with
                | error err => rfl
                | ok v =>
                  refine ⟨temps1 ++ [v], rfl, ?_⟩
                  have hlen : temps1.length = temps.length + sx.length := by
                    simp [hcat1, hlen1]
                  simp [readOperand, List.getD, ← hlen]
  | binary op a b iha ihb =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · split at helab
      · contradiction
      · cases hw : checkWidth t want <;> simp [hw] at helab
        cases ha : elabExpr t perm senv want a temps.length with
        | error e => simp [ha] at helab
        | ok ra =>
          rcases ra with ⟨sa, oa, ka⟩
          simp only [ha] at helab
          cases hb : elabExpr t perm senv want b (temps.length + sa.length) with
          | error e => simp [hb] at helab
          | ok rb =>
            rcases rb with ⟨sb, ob, kb⟩
            simp only [hb] at helab
            cases hfold : (match ka, kb with
              | some va, some vb => match evalBinaryAtom t op want va vb with
                | .ok r => Except.ok (some r)
                | .error err => Except.error (Refusal.staticFault err)
              | _, _ => Except.ok none) with
            | error e => simp [hfold] at helab
            | ok kn =>
              simp only [hfold] at helab
              split at helab
              · contradiction
              · rcases helab with ⟨rfl, rfl, rfl⟩
                have ⟨hba, hka, heva⟩ := iha want temps sa oa ka ha
                refine ⟨?_, ?_, ?_⟩
                · simp [OperandBounded, List.length_append]; omega
                · intro k hk
                  subst hk
                  cases ka with
                  | none => simp at hfold
                  | some va =>
                    cases kb with
                    | none => simp at hfold
                    | some vb =>
                      simp only at hfold
                      cases hbin : evalBinaryAtom t op want va vb with
                      | error err => simp [hbin] at hfold
                      | ok r =>
                        simp [hbin] at hfold
                        subst hfold
                        have hva := hka va rfl
                        rw [hva] at heva
                        obtain ⟨temps1, hsteps1, _⟩ := heva
                        obtain ⟨suf1, hcat1, hlen1⟩ :=
                          evalSteps_extends t denv temps temps1 sa hsteps1
                        have hlen1' : temps1.length = temps.length + sa.length := by
                          simp [hcat1, hlen1]
                        rw [← hlen1'] at hb
                        have ⟨_, hkb, _⟩ := ihb want temps1 sb ob (some vb) hb
                        have hvb := hkb vb rfl
                        simp [evalExpr, hva, hvb, hbin]
                · simp only [evalExpr]
                  cases haval : evalExpr t senv denv want a with
                  | error err =>
                    rw [haval] at heva
                    simp [evalSteps_append, heva]
                  | ok va =>
                    rw [haval] at heva
                    obtain ⟨temps1, hsteps1, hreada⟩ := heva
                    obtain ⟨suf1, hcat1, hlen1⟩ :=
                      evalSteps_extends t denv temps temps1 sa hsteps1
                    have hlen1' : temps1.length = temps.length + sa.length := by
                      simp [hcat1, hlen1]
                    rw [← hlen1'] at hb
                    have ⟨_, _, hevb⟩ := ihb want temps1 sb ob kb hb
                    cases hbval : evalExpr t senv denv want b with
                    | error err =>
                      rw [hbval] at hevb
                      simp [evalSteps_append, hsteps1, hevb]
                    | ok vb =>
                      rw [hbval] at hevb
                      obtain ⟨temps2, hsteps2, hreadb⟩ := hevb
                      obtain ⟨suf2, hcat2, hlen2⟩ :=
                        evalSteps_extends t denv temps1 temps2 sb hsteps2
                      have hreada2 : readOperand denv temps2 oa = va := by
                        rw [hcat2, readOperand_append denv temps1 suf2 oa (by rw [hlen1']; exact hba)]
                        exact hreada
                      simp only [evalSteps_append, hsteps1, hsteps2,
                        evalSteps_singleton, evalStep, hreada2, hreadb]
                      cases hbin : evalBinaryAtom t op want va vb with
                      | error err => rfl
                      | ok v =>
                        refine ⟨temps2 ++ [v], rfl, ?_⟩
                        have hlen2' : temps2.length = temps.length + sa.length + sb.length := by
                          simp [hcat2, hlen2, hlen1']
                        simp [readOperand, List.getD, ← hlen2']
  | compare cmp a b iha ihb =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · cases hsa : synth senv a with
      | error e => simp [hsa] at helab
      | ok lt =>
        cases hsb : synth senv b with
        | error e => simp [hsa, hsb] at helab
        | ok rt =>
          simp only [hsa, hsb] at helab
          cases hopTy : (match lt, rt with
            | some l, some r => if l = r then Except.ok l else Except.error (Refusal.mixedTypes l r)
            | some ty, none | none, some ty => Except.ok ty
            | none, none =>
              let l := literalDefault a
              let r := literalDefault b
              if l = r then Except.ok l else Except.error Refusal.literalKind) with
          | error e => simp [hopTy] at helab
          | ok opTy =>
            simp only [hopTy] at helab
            have hOpTyMatch :
                (match synth senv a, synth senv b with
                 | .ok (some l), _ => l
                 | .ok none, .ok (some r) => r
                 | _, _ => literalDefault a) = opTy := by
              rw [hsa, hsb]
              cases lt <;> cases rt <;> simp_all
              · split at hopTy <;> simp_all
              · split at hopTy <;> simp_all
            split at helab
            · contradiction
            · cases hw : checkWidth t opTy <;> simp [hw] at helab
              split at helab
              · contradiction
              · cases ha : elabExpr t perm senv opTy a temps.length with
                | error e => simp [ha] at helab
                | ok ra =>
                  rcases ra with ⟨sa, oa, ka⟩
                  simp only [ha] at helab
                  cases hb : elabExpr t perm senv opTy b (temps.length + sa.length) with
                  | error e => simp [hb] at helab
                  | ok rb =>
                    rcases rb with ⟨sb, ob, kb⟩
                    simp only [hb] at helab
                    rcases helab with ⟨rfl, rfl, rfl⟩
                    have ⟨hba, hka, heva⟩ := iha opTy temps sa oa ka ha
                    refine ⟨?_, ?_, ?_⟩
                    · simp [OperandBounded, List.length_append]; omega
                    · intro k hk
                      cases ka with
                      | none => simp at hk
                      | some va =>
                        cases kb with
                        | none => simp at hk
                        | some vb =>
                          simp only [Option.some.injEq] at hk
                          subst hk
                          have hva := hka va rfl
                          rw [hva] at heva
                          obtain ⟨temps1, hsteps1, _⟩ := heva
                          obtain ⟨suf1, hcat1, hlen1⟩ :=
                            evalSteps_extends t denv temps temps1 sa hsteps1
                          have hlen1' : temps1.length = temps.length + sa.length := by
                            simp [hcat1, hlen1]
                          rw [← hlen1'] at hb
                          have ⟨_, hkb, _⟩ := ihb opTy temps1 sb ob (some vb) hb
                          have hvb := hkb vb rfl
                          simp [evalExpr, hOpTyMatch, hva, hvb]
                    · simp only [evalExpr, hOpTyMatch]
                      cases haval : evalExpr t senv denv opTy a with
                      | error err =>
                        rw [haval] at heva
                        simp [evalSteps_append, heva]
                      | ok va =>
                        rw [haval] at heva
                        obtain ⟨temps1, hsteps1, hreada⟩ := heva
                        obtain ⟨suf1, hcat1, hlen1⟩ :=
                          evalSteps_extends t denv temps temps1 sa hsteps1
                        have hlen1' : temps1.length = temps.length + sa.length := by
                          simp [hcat1, hlen1]
                        rw [← hlen1'] at hb
                        have ⟨_, _, hevb⟩ := ihb opTy temps1 sb ob kb hb
                        cases hbval : evalExpr t senv denv opTy b with
                        | error err =>
                          rw [hbval] at hevb
                          simp [evalSteps_append, hsteps1, hevb]
                        | ok vb =>
                          rw [hbval] at hevb
                          obtain ⟨temps2, hsteps2, hreadb⟩ := hevb
                          obtain ⟨suf2, hcat2, hlen2⟩ :=
                            evalSteps_extends t denv temps1 temps2 sb hsteps2
                          have hreada2 : readOperand denv temps2 oa = va := by
                            rw [hcat2, readOperand_append denv temps1 suf2 oa
                              (by rw [hlen1']; exact hba)]
                            exact hreada
                          simp only [evalSteps_append, hsteps1, hsteps2,
                            evalSteps_singleton, evalStep, hreada2, hreadb]
                          refine ⟨temps2 ++ [evalCompareAtom cmp opTy va vb], rfl, ?_⟩
                          have hlen2' : temps2.length = temps.length + sa.length + sb.length := by
                            simp [hcat2, hlen2, hlen1']
                          simp [readOperand, List.getD, ← hlen2']
  | convert a to iha =>
    intro want temps steps resOp known helab
    simp only [elabExpr] at helab
    split at helab
    · contradiction
    · cases hfrom : convertFromTy senv a to with
      | error e => simp [hfrom] at helab
      | ok fromTy =>
        simp only [hfrom] at helab
        split at helab
        · contradiction
        · cases hw1 : checkWidth t fromTy with
          | error e => simp [hw1] at helab
          | ok u1 =>
            simp only [hw1] at helab
            cases hw2 : checkWidth t to with
            | error e => simp [hw2] at helab
            | ok u2 =>
              simp only [hw2] at helab
              cases ha : elabExpr t perm senv fromTy a temps.length with
              | error e => simp [ha] at helab
              | ok ra =>
                rcases ra with ⟨sa, oa, ka⟩
                simp only [ha] at helab
                cases hfold : (match ka with
                  | some va => match evalConvertAtom t fromTy to va with
                    | .ok r => Except.ok (some r)
                    | .error err => Except.error (Refusal.staticFault err)
                  | none => Except.ok none) with
                | error e => simp [hfold] at helab
                | ok kn =>
                  simp only [hfold] at helab
                  split at helab
                  · contradiction
                  · rcases helab with ⟨rfl, rfl, rfl⟩
                    have ⟨hba, hka, heva⟩ := iha fromTy temps sa oa ka ha
                    refine ⟨?_, ?_, ?_⟩
                    · simp [OperandBounded]
                    · intro k hk
                      subst hk
                      cases ka with
                      | none => simp at hfold
                      | some va =>
                        simp only at hfold
                        cases hconv : evalConvertAtom t fromTy to va with
                        | error err => simp [hconv] at hfold
                        | ok r =>
                          simp [hconv] at hfold
                          subst hfold
                          have hva := hka va rfl
                          simp [evalExpr, hfrom, hva, hconv]
                    · simp only [evalExpr, hfrom]
                      cases haval : evalExpr t senv denv fromTy a with
                      | error err =>
                        rw [haval] at heva
                        simp [evalSteps_append, heva]
                      | ok va =>
                        rw [haval] at heva
                        obtain ⟨temps1, hsteps1, hreada⟩ := heva
                        obtain ⟨suf1, hcat1, hlen1⟩ :=
                          evalSteps_extends t denv temps temps1 sa hsteps1
                        simp only [evalSteps_append, hsteps1, evalSteps_singleton, evalStep, hreada]
                        cases hconv : evalConvertAtom t fromTy to va with
                        | error err => rfl
                        | ok v =>
                          refine ⟨temps1 ++ [v], rfl, ?_⟩
                          have hlen1' : temps1.length = temps.length + sa.length := by
                            simp [hcat1, hlen1]
                          simp [readOperand, List.getD, ← hlen1']

/-- Top-level decision wrapper matching `Decider::decide_expr`. -/
def decideExpr (t : Option Width) (perm : Perm) (senv : StaticEnv) (e : VExpr) :
    Except Refusal (VTy × List CheckedStep × StepOperand × Option Int) :=
  match synth senv e with
  | .error err => .error err
  | .ok st =>
    let want := st.getD (literalDefault e)
    match elabExpr t perm senv want e 0 with
    | .error err => .error err
    | .ok (steps, op, known) => .ok (want, steps, op, known)

/-- **Top-level flattening soundness**: executing the flattened steps returned
by `decideExpr` from an empty temporary store reproduces the exact value or
exact first `ArithError` of direct big-step evaluation. -/
theorem decideExpr_preserves_eval (t : Option Width) (perm : Perm)
    (senv : StaticEnv) (denv : DynEnv) (hEnv : EnvAgrees senv denv)
    (e : VExpr) (want : VTy) (steps : List CheckedStep) (op : StepOperand)
    (known : Option Int)
    (h : decideExpr t perm senv e = .ok (want, steps, op, known)) :
    (∀ k, known = some k → evalExpr t senv denv want e = .ok k) ∧
    (match evalExpr t senv denv want e with
     | .error err => evalSteps t denv [] steps = .error err
     | .ok v =>
       ∃ temps', evalSteps t denv [] steps = .ok temps' ∧
         readOperand denv temps' op = v) := by
  unfold decideExpr at h
  cases hs : synth senv e with
  | error err => simp [hs] at h
  | ok st =>
    simp only [hs] at h
    cases he : elabExpr t perm senv (st.getD (literalDefault e)) e 0 with
    | error err => simp [he] at h
    | ok r =>
      rcases r with ⟨s, o, k⟩
      simp only [he, Except.ok.injEq, Prod.mk.injEq] at h
      rcases h with ⟨rfl, rfl, rfl, rfl⟩
      have hpres := elabExpr_preserves_eval t perm senv denv hEnv e
        (st.getD (literalDefault e)) [] s o k he
      exact ⟨hpres.2.1, hpres.2.2⟩

/-- **Fail-closed on type mismatch (variable)**: a variable whose static type
disagrees with the expected type is refused with `Refusal.mixedTypes`. -/
theorem elabExpr_var_type_mismatch_refuses (t : Option Width) (perm : Perm)
    (senv : StaticEnv) (want ty : VTy) (id base : Nat) (known : Option Int)
    (hvar : senv id = some (ty, known)) (hne : ty ≠ want) :
    elabExpr t perm senv want (.var id) base = .error (.mixedTypes want ty) := by
  simp [elabExpr, hvar, hne]

/-- **Fail-closed on mixed-type binary operands**: a binary expression whose
two operands synthesize distinct types is refused with `Refusal.mixedTypes`. -/
theorem synth_binary_mixed_types_refuses (senv : StaticEnv) (op : Op)
    (a b : VExpr) (l r : VTy)
    (ha : synth senv a = .ok (some l)) (hb : synth senv b = .ok (some r))
    (hl : l ≠ .scalar .bool) (hr : r ≠ .scalar .bool) (hne : l ≠ r) :
    synth senv (.binary op a b) = .error (.mixedTypes l r) := by
  simp only [synth, ha, hb]
  cases l with
  | f32 => simp [hne]
  | f64 => simp [hne]
  | scalar ls =>
    cases ls with
    | bool => exact absurd rfl hl
    | _ =>
      cases r with
      | f32 => simp [hne]
      | f64 => simp [hne]
      | scalar rs =>
        cases rs with
        | bool => exact absurd rfl hr
        | _ => simp [hne] <;> exact absurd rfl hne

/-- **Fail-closed on missing `throws<ArithmeticError>`**: a runtime integer
binary operation (with at least one unknown operand) is refused when
`perm.throwsArith = false`. -/
theorem elabExpr_runtime_binary_without_permission_refuses
    (t : Option Width) (perm : Perm) (senv : StaticEnv)
    (op : Op) (s : Ty) (a b : VExpr) (base : Nat)
    (hs : s ≠ .bool) (hw : checkWidth t (.scalar s) = .ok ())
    (hperm : perm.throwsArith = false)
    (sa sb : List CheckedStep) (oa ob : StepOperand)
    (ha : elabExpr t perm senv (.scalar s) a base = .ok (sa, oa, none))
    (hb : elabExpr t perm senv (.scalar s) b (base + sa.length) = .ok (sb, ob, none)) :
    elabExpr t perm senv (.scalar s) (.binary op a b) base =
      .error .needsArithPermission := by
  have hnb : (VTy.scalar s).isBool = false := by cases s <;> simp_all [VTy.isBool]
  simp [elabExpr, hnb, VTy.isFloat, hw, ha, hb, hperm]

/-- **Fail-closed on missing float comparison effect (`partial_eq` /
`partial_ord`)**: comparing two float expressions without the required effect
in `perm` is refused with `Refusal.needsFloatEffect`. -/
theorem elabExpr_float_compare_without_permission_refuses
    (t : Option Width) (perm : Perm) (senv : StaticEnv)
    (cmp : Cmp) (fty : VTy) (a b : VExpr) (base : Nat)
    (hf : fty.isFloat = true)
    (ha : synth senv a = .ok (some fty))
    (hb : synth senv b = .ok (some fty))
    (hperm : perm.hasFloatEffect (FloatEffect.ofCmp cmp) = false) :
    elabExpr t perm senv (.scalar .bool) (.compare cmp a b) base =
      .error (.needsFloatEffect (FloatEffect.ofCmp cmp)) := by
  cases fty with
  | scalar _ => simp [VTy.isFloat] at hf
  | f32 => simp [elabExpr, ha, hb, VTy.isBool, VTy.isFloat, checkWidth, hperm]
  | f64 => simp [elabExpr, ha, hb, VTy.isBool, VTy.isFloat, checkWidth, hperm]

end QCore.ValueStatementExpressions

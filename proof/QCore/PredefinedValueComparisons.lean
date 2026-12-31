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

/-! Card **W47-PREDEFINED-VALUE-COMPARISONS**: integer comparisons of recorded
`-dM` predefined macro values in the directive reader.

This module models the directive reader's three-valued Kleene evaluator over
recorded `-dM` integer values (`PpInt`), comparison operators (`CmpOp`),
boolean connectives (`!`, `&&`, `||`), and `defined(...)`, and proves:

1. **Multi-command agreement** (`decideValue_agrees_with_command`): a decided
   integer value agrees with every command's `-dM` definition and requires that
   no preprocessed file `#define`s or `#undef`s the macro.
2. **Soundness of three-valued evaluation** (`eval_sound`): whenever `eval`
   returns `some true` or `some false`, every concrete environment extending
   the recorded `-dM` definedness and value tables evaluates the directive to
   the same boolean.
3. **Fail-closed behavior**: missing, non-integer, function-like, file-modified,
   or disagreeing macro definitions yield `none` (`Undecided`), and unsupported
   operators or comparisons against undecided macros yield `none`.
4. **Concrete witnesses** for `#if __GNUC__ >= 4`,
   `#if __STDC_VERSION__ >= 201112L`, `#if __SIZEOF_POINTER__ == 8`, and
   Kleene short-circuiting (`False && Undecided = False`,
   `True || Undecided = True`).
-/

namespace QCore.PredefinedValueComparisons

/-- A C preprocessor integer literal's mathematical value and signedness
(mirroring `PpInt` in `loop_owner_predefined_macros.rs`). -/
structure PpInt where
  value : Int
  unsigned : Bool
  deriving DecidableEq, Repr

/-- A signed preprocessor integer. -/
def PpInt.signed (v : Int) : PpInt := ⟨v, false⟩

/-- An unsigned preprocessor integer. -/
def PpInt.ofNatUnsigned (v : Nat) : PpInt := ⟨Int.ofNat v, true⟩

/-- Comparison operators supported in `#if`/`#elif` integer comparisons. -/
inductive CmpOp where
  | eq
  | ne
  | lt
  | le
  | gt
  | ge
  deriving DecidableEq, Repr

/-- Mathematical integer comparison for `CmpOp`. -/
def cmpInt (lhs : Int) (op : CmpOp) (rhs : Int) : Bool :=
  match op with
  | .eq => decide (lhs = rhs)
  | .ne => decide (lhs ≠ rhs)
  | .lt => decide (lhs < rhs)
  | .le => decide (lhs ≤ rhs)
  | .gt => decide (lhs > rhs)
  | .ge => decide (lhs ≥ rhs)

/-- Compare two C preprocessor integers under C11 6.10.1p4, failing closed
(`none`) when a negative signed value is compared with an unsigned value. -/
def comparePpInt (lhs : PpInt) (op : CmpOp) (rhs : PpInt) : Option Bool :=
  if (lhs.unsigned || rhs.unsigned) && (decide (lhs.value < 0) || decide (rhs.value < 0)) then
    none
  else
    some (cmpInt lhs.value op rhs.value)

/-- What one compile command's `-dM` listing records for a macro name. -/
inductive MacroDef where
  | absent
  | intVal (v : PpInt)
  | nonInt
  | funcLike
  deriving DecidableEq, Repr

/-- One compile command's `-dM` definitions and `-E -dD` file-modification set. -/
structure CommandRecord where
  defs : String → MacroDef
  fileModified : String → Bool

/-- Decide a macro's integer value across a file's commands: every command must
record the exact same object-like integer literal, and no preprocessed file in
any command may `#define` or `#undef` the name. -/
def decideValue (cmds : List CommandRecord) (name : String) : Option PpInt :=
  match cmds with
  | [] => none
  | c :: rest =>
    if cmds.any (fun cmd => cmd.fileModified name) then
      none
    else
      match c.defs name with
      | .intVal v =>
        if rest.all (fun cmd => decide (cmd.defs name = .intVal v)) then
          some v
        else
          none
      | _ => none

/-- Decide a macro's definedness across a file's commands. -/
def decideDefined (cmds : List CommandRecord) (name : String) : Option Bool :=
  match cmds with
  | [] => none
  | _ =>
    if cmds.all (fun cmd => decide (cmd.defs name ≠ .absent) && !cmd.fileModified name) then
      some true
    else if cmds.all (fun cmd => decide (cmd.defs name = .absent) && !cmd.fileModified name) then
      some false
    else
      none

/-- Three-valued Kleene negation (`none` = undecided). -/
def kNot : Option Bool → Option Bool
  | some true => some false
  | some false => some true
  | none => none

/-- Three-valued Kleene conjunction: `false && undecided = false`. -/
def kAnd : Option Bool → Option Bool → Option Bool
  | some false, _ => some false
  | _, some false => some false
  | some true, some true => some true
  | _, _ => none

/-- Three-valued Kleene disjunction: `true || undecided = true`. -/
def kOr : Option Bool → Option Bool → Option Bool
  | some true, _ => some true
  | _, some true => some true
  | some false, some false => some false
  | _, _ => none

/-- Integer operand AST for `#if`/`#elif` comparisons. -/
inductive IntExpr where
  | lit (v : PpInt)
  | var (name : String)
  | pos (e : IntExpr)
  | neg (e : IntExpr)
  deriving DecidableEq, Repr

/-- Conditional directive expression AST. -/
inductive CondExpr where
  | defined (name : String)
  | cmp (op : CmpOp) (lhs rhs : IntExpr)
  | not (e : CondExpr)
  | and (a b : CondExpr)
  | or (a b : CondExpr)
  | unsupported
  deriving DecidableEq, Repr

/-- Evaluate an integer operand against a partial value table. Unary `-` on an
unsigned value fails closed (`none`). -/
def evalInt (valTable : String → Option PpInt) : IntExpr → Option PpInt
  | .lit v => some v
  | .var name => valTable name
  | .pos e => evalInt valTable e
  | .neg e =>
    match evalInt valTable e with
    | some v => if v.unsigned then none else some (PpInt.signed (-v.value))
    | none => none

/-- Three-valued evaluation of a conditional directive expression against
partial definedness and integer-value tables. -/
def eval (defTable : String → Option Bool) (valTable : String → Option PpInt) :
    CondExpr → Option Bool
  | .defined name => defTable name
  | .cmp op lhs rhs =>
    match evalInt valTable lhs, evalInt valTable rhs with
    | some l, some r => comparePpInt l op r
    | _, _ => none
  | .not e => kNot (eval defTable valTable e)
  | .and a b => kAnd (eval defTable valTable a) (eval defTable valTable b)
  | .or a b => kOr (eval defTable valTable a) (eval defTable valTable b)
  | .unsupported => none

/-- A concrete preprocessor environment at a directive point. -/
structure ConcreteEnv where
  isDefined : String → Bool
  intValue : String → Option PpInt

/-- Concrete evaluation of a conditional directive, using `oracle` for any leaf
that is outside the decided integer-comparison subset (such as `unsupported` or
mixed signed/unsigned comparisons). -/
def evalConcrete (env : ConcreteEnv) (oracle : CondExpr → Bool) : CondExpr → Bool
  | .defined name => env.isDefined name
  | e@(.cmp op lhs rhs) =>
    match evalInt env.intValue lhs, evalInt env.intValue rhs with
    | some l, some r =>
      match comparePpInt l op r with
      | some b => b
      | none => oracle e
    | _, _ => oracle e
  | .not e => !(evalConcrete env oracle e)
  | .and a b => evalConcrete env oracle a && evalConcrete env oracle b
  | .or a b => evalConcrete env oracle a || evalConcrete env oracle b
  | .unsupported => oracle .unsupported

/-- A concrete environment extends the partial definedness and value tables
when it agrees on every decided entry. -/
def extendsTables (defTable : String → Option Bool) (valTable : String → Option PpInt)
    (env : ConcreteEnv) : Prop :=
  (∀ name b, defTable name = some b → env.isDefined name = b) ∧
  (∀ name v, valTable name = some v → env.intValue name = some v)

/-- Every command agrees with a decided integer value and leaves the macro
unmodified in its preprocessed files. -/
theorem decideValue_agrees_with_command {cmds : List CommandRecord} {name : String}
    {v : PpInt} {c : CommandRecord}
    (hdec : decideValue cmds name = some v) (hc : c ∈ cmds) :
    c.defs name = .intVal v ∧ c.fileModified name = false := by
  cases cmds with
  | nil => simp at hc
  | cons first rest =>
    simp only [decideValue] at hdec
    split at hdec
    · simp at hdec
    · rename_i hnoMod
      have hmodFalse : ∀ cmd ∈ first :: rest, cmd.fileModified name = false := by
        intro cmd hcmd
        cases hm : cmd.fileModified name with
        | false => rfl
        | true =>
          exfalso
          apply hnoMod
          exact List.any_eq_true.mpr ⟨cmd, hcmd, hm⟩
      have hcMod := hmodFalse c hc
      cases hfirst : first.defs name with
      | absent => simp [hfirst] at hdec
      | nonInt => simp [hfirst] at hdec
      | funcLike => simp [hfirst] at hdec
      | intVal v0 =>
        simp only [hfirst] at hdec
        split at hdec
        · rename_i hall
          injection hdec with hv
          subst hv
          refine ⟨?_, hcMod⟩
          rcases List.mem_cons.mp hc with rfl | hrest
          · exact hfirst
          · rw [List.all_eq_true] at hall
            exact of_decide_eq_true (hall c hrest)
        · simp at hdec

/-- Soundness of integer-operand evaluation under any extending environment. -/
theorem evalInt_sound {defTable : String → Option Bool} {valTable : String → Option PpInt}
    {env : ConcreteEnv} (hext : extendsTables defTable valTable env) :
    ∀ (e : IntExpr) (v : PpInt), evalInt valTable e = some v → evalInt env.intValue e = some v
  | .lit _, _, h => h
  | .var name, v, h => hext.2 name v h
  | .pos e, v, h => evalInt_sound hext e v h
  | .neg e, v, h => by
    simp only [evalInt] at h ⊢
    cases he : evalInt valTable e with
    | none => simp [he] at h
    | some inner =>
      have hinner := evalInt_sound hext e inner he
      rw [hinner]
      simpa [he] using h

/-- Soundness of three-valued directive evaluation: whenever `eval` returns
`some b`, every concrete environment extending the recorded `-dM` tables
evaluates the expression to `b` (for any oracle on undecided/unsupported
subexpressions). -/
theorem eval_sound {defTable : String → Option Bool} {valTable : String → Option PpInt}
    {env : ConcreteEnv} (oracle : CondExpr → Bool)
    (hext : extendsTables defTable valTable env) :
    ∀ (e : CondExpr) (b : Bool),
      eval defTable valTable e = some b → evalConcrete env oracle e = b
  | .defined name, b, h => hext.1 name b h
  | .cmp op lhs rhs, b, h => by
    simp only [eval] at h
    cases hl : evalInt valTable lhs with
    | none => simp [hl] at h
    | some l =>
      cases hr : evalInt valTable rhs with
      | none => simp [hl, hr] at h
      | some r =>
        simp only [hl, hr] at h
        have hcl := evalInt_sound hext lhs l hl
        have hcr := evalInt_sound hext rhs r hr
        simp [evalConcrete, hcl, hcr, h]
  | .not e, b, h => by
    simp only [eval] at h
    cases he : eval defTable valTable e with
    | none => simp [he, kNot] at h
    | some be =>
      have ih := eval_sound oracle hext e be he
      cases be <;> simp [he, kNot] at h <;> subst h <;> simp [evalConcrete, ih]
  | .and a bExpr, b, h => by
    simp only [eval] at h
    cases ha : eval defTable valTable a with
    | none =>
      cases hb : eval defTable valTable bExpr with
      | none => simp [ha, hb, kAnd] at h
      | some bb =>
        cases bb with
        | true => simp [ha, hb, kAnd] at h
        | false =>
          have ihb := eval_sound oracle hext bExpr false hb
          simp [ha, hb, kAnd] at h
          subst h
          simp [evalConcrete, ihb]
    | some ba =>
      cases ba with
      | false =>
        have iha := eval_sound oracle hext a false ha
        simp [ha, kAnd] at h
        subst h
        simp [evalConcrete, iha]
      | true =>
        cases hb : eval defTable valTable bExpr with
        | none => simp [ha, hb, kAnd] at h
        | some bb =>
          have iha := eval_sound oracle hext a true ha
          have ihb := eval_sound oracle hext bExpr bb hb
          cases bb <;> simp [ha, hb, kAnd] at h <;> subst h <;> simp [evalConcrete, iha, ihb]
  | .or a bExpr, b, h => by
    simp only [eval] at h
    cases ha : eval defTable valTable a with
    | none =>
      cases hb : eval defTable valTable bExpr with
      | none => simp [ha, hb, kOr] at h
      | some bb =>
        cases bb with
        | false => simp [ha, hb, kOr] at h
        | true =>
          have ihb := eval_sound oracle hext bExpr true hb
          simp [ha, hb, kOr] at h
          subst h
          simp [evalConcrete, ihb]
    | some ba =>
      cases ba with
      | true =>
        have iha := eval_sound oracle hext a true ha
        simp [ha, kOr] at h
        subst h
        simp [evalConcrete, iha]
      | false =>
        cases hb : eval defTable valTable bExpr with
        | none => simp [ha, hb, kOr] at h
        | some bb =>
          have iha := eval_sound oracle hext a false ha
          have ihb := eval_sound oracle hext bExpr bb hb
          cases bb <;> simp [ha, hb, kOr] at h <;> subst h <;> simp [evalConcrete, iha, ihb]
  | .unsupported, _, h => by simp [eval] at h

/-! ### Fail-closed theorems -/

/-- A macro absent from any command's `-dM` listing is undecided. -/
theorem fail_closed_missing {cmds : List CommandRecord} {name : String} {c : CommandRecord}
    (hc : c ∈ cmds) (habs : c.defs name = .absent) :
    decideValue cmds name = none := by
  cases hdec : decideValue cmds name with
  | none => rfl
  | some v =>
    have hagree := (decideValue_agrees_with_command hdec hc).1
    rw [habs] at hagree
    cases hagree

/-- A macro with a non-integer `-dM` definition in any command is undecided. -/
theorem fail_closed_non_int {cmds : List CommandRecord} {name : String} {c : CommandRecord}
    (hc : c ∈ cmds) (hni : c.defs name = .nonInt) :
    decideValue cmds name = none := by
  cases hdec : decideValue cmds name with
  | none => rfl
  | some v =>
    have hagree := (decideValue_agrees_with_command hdec hc).1
    rw [hni] at hagree
    cases hagree

/-- A function-like macro in any command's `-dM` listing is undecided. -/
theorem fail_closed_func_like {cmds : List CommandRecord} {name : String} {c : CommandRecord}
    (hc : c ∈ cmds) (hfn : c.defs name = .funcLike) :
    decideValue cmds name = none := by
  cases hdec : decideValue cmds name with
  | none => rfl
  | some v =>
    have hagree := (decideValue_agrees_with_command hdec hc).1
    rw [hfn] at hagree
    cases hagree

/-- A macro with disagreeing integer values across commands is undecided. -/
theorem fail_closed_disagreeing {cmds : List CommandRecord} {name : String}
    {c1 c2 : CommandRecord} {v1 v2 : PpInt}
    (hc1 : c1 ∈ cmds) (hc2 : c2 ∈ cmds)
    (h1 : c1.defs name = .intVal v1) (h2 : c2.defs name = .intVal v2) (hne : v1 ≠ v2) :
    decideValue cmds name = none := by
  cases hdec : decideValue cmds name with
  | none => rfl
  | some v =>
    have ha1 := (decideValue_agrees_with_command hdec hc1).1
    have ha2 := (decideValue_agrees_with_command hdec hc2).1
    rw [h1] at ha1
    rw [h2] at ha2
    injection ha1 with hv1
    injection ha2 with hv2
    exact absurd (hv1.trans hv2.symm) hne

/-- A macro `#define`d or `#undef`d in any preprocessed file is undecided. -/
theorem fail_closed_file_modified {cmds : List CommandRecord} {name : String} {c : CommandRecord}
    (hc : c ∈ cmds) (hmod : c.fileModified name = true) :
    decideValue cmds name = none := by
  cases hdec : decideValue cmds name with
  | none => rfl
  | some v =>
    have hnotMod := (decideValue_agrees_with_command hdec hc).2
    rw [hmod] at hnotMod
    cases hnotMod

/-- Any unsupported expression evaluates to `none` (undecided). -/
theorem fail_closed_unsupported (defTable : String → Option Bool)
    (valTable : String → Option PpInt) :
    eval defTable valTable .unsupported = none := rfl

/-- Comparing an undecided macro against an integer literal evaluates to `none`. -/
theorem fail_closed_cmp_missing (defTable : String → Option Bool)
    (valTable : String → Option PpInt) (op : CmpOp) (name : String) (v : PpInt)
    (hmiss : valTable name = none) :
    eval defTable valTable (.cmp op (.var name) (.lit v)) = none := by
  simp [eval, evalInt, hmiss]

/-! ### Concrete witnesses -/

private def sampleDefTable : String → Option Bool
  | "__GNUC__" => some true
  | "__STDC_VERSION__" => some true
  | "__SIZEOF_POINTER__" => some true
  | "_WIN32" => some false
  | _ => none

private def sampleValTable : String → Option PpInt
  | "__GNUC__" => some (PpInt.signed 12)
  | "__STDC_VERSION__" => some (PpInt.signed 201710)
  | "__SIZEOF_POINTER__" => some (PpInt.signed 8)
  | _ => none

/-- Witness: `#if __GNUC__ >= 4` with `__GNUC__ = 12` evaluates to `some true`. -/
theorem witness_gnuc_ge_4 :
    eval sampleDefTable sampleValTable
      (.cmp .ge (.var "__GNUC__") (.lit (PpInt.signed 4))) = some true := by
  decide

/-- Witness: `#if __STDC_VERSION__ >= 201112L` with `__STDC_VERSION__ = 201710L`
evaluates to `some true`. -/
theorem witness_stdc_version_ge_201112L :
    eval sampleDefTable sampleValTable
      (.cmp .ge (.var "__STDC_VERSION__") (.lit (PpInt.signed 201112))) = some true := by
  decide

/-- Witness: `#if __SIZEOF_POINTER__ == 8U` with `__SIZEOF_POINTER__ = 8`
evaluates to `some true`. -/
theorem witness_sizeof_pointer_eq_8 :
    eval sampleDefTable sampleValTable
      (.cmp .eq (.var "__SIZEOF_POINTER__") (.lit (PpInt.ofNatUnsigned 8))) = some true := by
  decide

/-- Witness: Kleene short-circuiting `False && Undecided = False` for
`#if defined(_WIN32) && _MSC_VER >= 1900` on Linux. -/
theorem witness_kleene_false_and_undecided :
    eval sampleDefTable sampleValTable
      (.and (.defined "_WIN32")
            (.cmp .ge (.var "_MSC_VER") (.lit (PpInt.signed 1900)))) = some false := by
  decide

/-- Witness: Kleene short-circuiting `True || Undecided = True` for
`#if (__GNUC__ >= 4) || (__UNKNOWN__ == 1)`. -/
theorem witness_kleene_true_or_undecided :
    eval sampleDefTable sampleValTable
      (.or (.cmp .ge (.var "__GNUC__") (.lit (PpInt.signed 4)))
           (.cmp .eq (.var "__UNKNOWN__") (.lit (PpInt.signed 1)))) = some true := by
  decide

/-- Witness: `True && Undecided = Undecided` for
`#if defined(__GNUC__) && (__UNKNOWN__ == 1)`. -/
theorem witness_kleene_true_and_undecided :
    eval sampleDefTable sampleValTable
      (.and (.defined "__GNUC__")
            (.cmp .eq (.var "__UNKNOWN__") (.lit (PpInt.signed 1)))) = none := by
  decide

end QCore.PredefinedValueComparisons

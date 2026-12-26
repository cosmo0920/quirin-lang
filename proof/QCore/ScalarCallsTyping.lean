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

import QCore.ScalarTypedErrors
import QCore.ScalarCallRecursion

/-! Type soundness of a fragment of `source.scalar-calls.v1` (card
SCALAR-CALLS-TYPE-SOUNDNESS, row R04).

**The fragment.** Functions over `unit`, `bool` and the integer types of
`QCore.ScalarTypes` (`isize`/`usize` under a recorded width). A body is a list of
`let`s and discarded calls, then one `return`. Expressions are integer and
`bool` literals, locals, unary minus, the five checked operations, comparisons,
`as` conversions and direct calls. The call graph is acyclic.

**What is defined.** `check` follows the Rust `scalar_calls::check_for_target`
on this fragment: `synth` finds an expression's own type, `elabExpr` types it at the
wanted type and folds constants, and `depthOk` bounds the call graph. It returns
the typed program. `invoke` runs a typed program. Its values carry their type,
and every type confusion, unbound slot, wrong argument or unknown callee is the
outcome `stuck`, so the evaluator does not assume what the checker should have
ensured.

**What is proved.** `check_sound`: an accepted program satisfies the typing
relation. `checked_program_is_sound`: a call of any function of an accepted
program, with arguments of its parameter types, returns a value of its declared
result type, raises a named `ArithError`, or reaches the step or call bound.
`checked_program_is_total`: without those bounds only the first two remain. It is
never stuck, and it never reaches the nesting bound.

**What stays a premise.** That the Rust checker and evaluator compute these
functions. `scalar_calls_typing.vectors.json` tests it on finitely many programs,
refused ones included. Nothing here is about the parser or the emitted C. -/
namespace QCore.ScalarCallsTyping

open QCore.ScalarTypes (Width Op Cmp fits checked)
open QCore.ScalarTypedErrors (ArithError checkedE convertE)

abbrev Scalar := ScalarTypes.Ty

inductive Ty where
  | unit
  | scalar (s : Scalar)
  deriving DecidableEq, Repr

/-! ## Source programs -/

mutual
  inductive Expr where
    | int (n : Int)
    | bool (b : Bool)
    | slot (i : Nat)
    | neg (e : Expr)
    | binary (op : Op) (a b : Expr)
    | compare (c : Cmp) (a b : Expr)
    | convert (e : Expr) (dst : Scalar)
    | call (f : Nat) (args : Args)
  inductive Args where
    | nil
    | cons (e : Expr) (rest : Args)
end

/-- `let` with an optional annotation binds the next slot; a discarded call
binds none. -/
inductive Stmt where
  | bind (annotation : Option Ty) (e : Expr)
  | discard (e : Expr)

structure Sig where
  params : List Ty
  result : Ty
  deriving DecidableEq, Repr

inductive Function where
  | fn (params : List Ty) (result : Ty) (body : List Stmt) (returned : Option Expr)

def Function.sig : Function → Sig
  | .fn params result _ _ => ⟨params, result⟩

/-! ## Typed programs -/

mutual
  inductive TExpr where
    | int (s : Scalar) (n : Int)
    | bool (b : Bool)
    | slot (i : Nat)
    | neg (s : Scalar) (e : TExpr)
    | binary (op : Op) (s : Scalar) (a b : TExpr)
    | compare (c : Cmp) (s : Scalar) (a b : TExpr)
    | convert (src dst : Scalar) (e : TExpr)
    | call (f : Nat) (args : TArgs)
  inductive TArgs where
    | nil
    | cons (e : TExpr) (rest : TArgs)
end

inductive TStmt where
  | bind (e : TExpr)
  | discard (e : TExpr)

structure TFunction where
  sig : Sig
  body : List TStmt
  returned : Option TExpr

/-! ## The typing relation -/

/-- A type with arithmetic: an integer type whose width is known. -/
def Integer (t : Option Width) (s : Scalar) : Prop := s ≠ .bool ∧ (s.range t).isSome = true

def ordering : Cmp → Bool
  | .eq | .ne => false
  | _ => true

mutual
  /-- `HasTy t sigs locals e ty`: `e` has type `ty` when the slots hold `locals`
  and the module's functions have the signatures `sigs`. -/
  inductive HasTy (t : Option Width) (sigs : List Sig) (locals : List Ty) : TExpr → Ty → Prop where
    | int {s n} (hs : s ≠ .bool) (hn : fits t s n = true) :
        HasTy t sigs locals (.int s n) (.scalar s)
    | bool {b} : HasTy t sigs locals (.bool b) (.scalar .bool)
    | slot {i ty} (h : locals[i]? = some ty) : HasTy t sigs locals (.slot i) ty
    | neg {s e} (hs : Integer t s) (he : HasTy t sigs locals e (.scalar s)) :
        HasTy t sigs locals (.neg s e) (.scalar s)
    | binary {op s a b} (hs : Integer t s) (ha : HasTy t sigs locals a (.scalar s))
        (hb : HasTy t sigs locals b (.scalar s)) :
        HasTy t sigs locals (.binary op s a b) (.scalar s)
    | compare {c s a b} (hs : s = .bool → ordering c = false)
        (ha : HasTy t sigs locals a (.scalar s)) (hb : HasTy t sigs locals b (.scalar s)) :
        HasTy t sigs locals (.compare c s a b) (.scalar .bool)
    | convert {src dst e} (hs : Integer t src) (hd : Integer t dst)
        (he : HasTy t sigs locals e (.scalar src)) :
        HasTy t sigs locals (.convert src dst e) (.scalar dst)
    | call {f args sig} (hf : sigs[f]? = some sig) (ha : HasTys t sigs locals args sig.params) :
        HasTy t sigs locals (.call f args) sig.result
  inductive HasTys (t : Option Width) (sigs : List Sig) (locals : List Ty) :
      TArgs → List Ty → Prop where
    | nil : HasTys t sigs locals .nil []
    | cons {e rest ty tys} (he : HasTy t sigs locals e ty) (hr : HasTys t sigs locals rest tys) :
        HasTys t sigs locals (.cons e rest) (ty :: tys)
end

/-- A body from the slots `locals` to a `return` of type `result`. A `let` binds
a scalar, never `unit`. -/
inductive BodyTyped (t : Option Width) (sigs : List Sig) (result : Ty) :
    List Ty → List TStmt → Option TExpr → Prop where
  | done {locals} (h : result = .unit) : BodyTyped t sigs result locals [] none
  | value {locals e} (h : HasTy t sigs locals e result) :
      BodyTyped t sigs result locals [] (some e)
  | bind {locals s e rest r} (he : HasTy t sigs locals e (.scalar s))
      (hr : BodyTyped t sigs result (locals ++ [.scalar s]) rest r) :
      BodyTyped t sigs result locals (.bind e :: rest) r
  | discard {locals ty e rest r} (he : HasTy t sigs locals e ty)
      (hr : BodyTyped t sigs result locals rest r) :
      BodyTyped t sigs result locals (.discard e :: rest) r

def FunctionTyped (t : Option Width) (sigs : List Sig) (f : TFunction) : Prop :=
  BodyTyped t sigs f.sig.result f.sig.params f.body f.returned

/-- Every function of the module is typed against the module's signatures. -/
def ProgramTyped (t : Option Width) (tp : List TFunction) : Prop :=
  ∀ (f : Nat) (tf : TFunction), tp[f]? = some tf → FunctionTyped t (tp.map (·.sig)) tf

/-! ## The checker -/

/-- The operand rule of arithmetic: `unit` and `bool` refuse. `none` inside is a
literal-only operand, which takes its type from context. -/
def operand : Option Ty → Option (Option Ty)
  | none => some none
  | some .unit => none
  | some (.scalar s) => if s = .bool then none else some (some (.scalar s))

/-- No implicit conversion: two operand types must be equal. -/
def common : Option Ty → Option Ty → Option (Option Ty)
  | none, b => some b
  | a, none => some a
  | some a, some b => if a = b then some (some a) else none

/-- The expression's own type; `some none` for a literal-only integer
expression, and `none` for a refusal. -/
def synth (sigs : List Sig) (locals : List Ty) : Expr → Option (Option Ty)
  | .int _ => some none
  | .bool _ => some (some (.scalar .bool))
  | .slot i => (locals[i]?).map some
  | .neg e => (synth sigs locals e).bind operand
  | .binary _ a b =>
    (synth sigs locals a).bind fun x => (operand x).bind fun x =>
      (synth sigs locals b).bind fun y => (operand y).bind fun y => common x y
  | .compare _ _ _ => some (some (.scalar .bool))
  | .convert _ dst => some (some (.scalar dst))
  | .call f _ => (sigs[f]?).map fun sig => some sig.result

def integerAt (t : Option Width) : Ty → Option Scalar
  | .unit => none
  | .scalar s => if s ≠ .bool ∧ (s.range t).isSome = true then some s else none

/-- The type two compared operands share: literals alone default to `i32`. -/
def comparedAt (c : Cmp) (x y : Option Ty) : Option Scalar :=
  (common x y).bind fun ty =>
    match ty.getD (.scalar .i32) with
    | .unit => none
    | .scalar s => if s = .bool ∧ ordering c = true then none else some s

/-- Fold a constant operation: an unknown operand folds to nothing, and a fault
refuses the program. -/
def folded (operand : Option Int) (op : Int → Option Int) : Option (Option Int) :=
  match operand with
  | none => some none
  | some v => (op v).map some

def pair (a b : Option Int) : Option (Int × Int) :=
  match a, b with
  | some x, some y => some (x, y)
  | _, _ => none

def folded₂ (a b : Option Int) (op : Int → Int → Option Int) : Option (Option Int) :=
  match pair a b with
  | none => some none
  | some (x, y) => (op x y).map some

mutual
  /-- Type `e` at `want`; the second component is its value when every leaf is a
  literal. -/
  def elabExpr (t : Option Width) (sigs : List Sig) (locals : List Ty) :
      Expr → Ty → Option (TExpr × Option Int)
    | .int n, want =>
      (integerAt t want).bind fun s => if fits t s n = true then some (.int s n, some n) else none
    | .bool b, want =>
      if want = .scalar .bool then some (.bool b, some (if b then 1 else 0)) else none
    | .slot i, want => if locals[i]? = some want then some (.slot i, none) else none
    | .neg e, want =>
      (integerAt t want).bind fun s =>
        ((synth sigs locals e).bind operand).bind fun _ =>
          (elabExpr t sigs locals e want).bind fun x =>
            (folded x.2 fun v => checked t .sub s 0 v).map fun c => (.neg s x.1, c)
    | .binary op a b, want =>
      (integerAt t want).bind fun s =>
        (synth sigs locals (.binary op a b)).bind fun _ =>
          (elabExpr t sigs locals a want).bind fun x =>
            (elabExpr t sigs locals b want).bind fun y =>
              (folded₂ x.2 y.2 fun v w => checked t op s v w).map fun c =>
                (.binary op s x.1 y.1, c)
    | .compare c a b, want =>
      if want = .scalar .bool then
        (synth sigs locals a).bind fun sa => (synth sigs locals b).bind fun sb =>
          (comparedAt c sa sb).bind fun s =>
            (elabExpr t sigs locals a (.scalar s)).bind fun x =>
              (elabExpr t sigs locals b (.scalar s)).bind fun y =>
                some (.compare c s x.1 y.1, (pair x.2 y.2).bind fun v =>
                  (ScalarTypes.compare c s v.1 v.2).map fun r => if r then 1 else 0)
      else none
    | .convert e dst, want =>
      if want = .scalar dst then
        (synth sigs locals e).bind fun se =>
          (integerAt t (se.getD (.scalar .i32))).bind fun src =>
            (integerAt t (.scalar dst)).bind fun dst =>
              (elabExpr t sigs locals e (.scalar src)).bind fun x =>
                (folded x.2 fun v => ScalarTypes.convert t src dst v).map fun c =>
                  (.convert src dst x.1, c)
      else none
    | .call f args, want =>
      match sigs[f]? with
      | none => none
      | some sig =>
        if sig.result = want then
          (elabArgs t sigs locals args sig.params).map fun xs => (.call f xs, none)
        else none
  def elabArgs (t : Option Width) (sigs : List Sig) (locals : List Ty) :
      Args → List Ty → Option TArgs
    | .nil, [] => some .nil
    | .cons e rest, ty :: tys =>
      (synth sigs locals e).bind fun found =>
        if found.getD ty = ty then
          (elabExpr t sigs locals e ty).bind fun x =>
            (elabArgs t sigs locals rest tys).map fun xs => .cons x.1 xs
        else none
    | _, _ => none
end

/-- A type the target gives a meaning: `isize`/`usize` need a recorded width. -/
def known (t : Option Width) : Ty → Bool
  | .unit => true
  | .scalar s => (s.range t).isSome

/-- The slots grow by one per `let`; `returned` is typed after the last one. -/
def elabBody (t : Option Width) (sigs : List Sig) (result : Ty) (returned : Option Expr) :
    List Ty → List Stmt → Option (List TStmt × Option TExpr)
  | locals, [] =>
    match returned with
    | none => if result = .unit then some ([], none) else none
    | some e =>
      (synth sigs locals e).bind fun found =>
        if found.getD result = result then
          (elabExpr t sigs locals e result).map fun x => ([], some x.1)
        else none
  | locals, .bind annotation e :: rest =>
    (synth sigs locals e).bind fun found =>
      match annotation.getD (found.getD (.scalar .i32)) with
      | .unit => none
      | .scalar s =>
        if found.getD (.scalar s) = .scalar s ∧ known t (.scalar s) = true then
          (elabExpr t sigs locals e (.scalar s)).bind fun x =>
            (elabBody t sigs result returned (locals ++ [.scalar s]) rest).map fun r =>
              (.bind x.1 :: r.1, r.2)
        else none
  | locals, .discard e :: rest =>
    (synth sigs locals e).bind fun found =>
      (elabExpr t sigs locals e (found.getD (.scalar .i32))).bind fun x =>
        (elabBody t sigs result returned locals rest).map fun r => (.discard x.1 :: r.1, r.2)

def elabFunction (t : Option Width) (sigs : List Sig) : Function → Option TFunction
  | .fn params result body returned =>
    if params.all (fun ty => decide (ty ≠ .unit) && known t ty) && known t result then
      (elabBody t sigs result returned params body).map fun r => ⟨⟨params, result⟩, r.1, r.2⟩
    else none

def elabFunctions (t : Option Width) (sigs : List Sig) : List Function → Option (List TFunction)
  | [] => some []
  | f :: rest =>
    (elabFunction t sigs f).bind fun x => (elabFunctions t sigs rest).map fun xs => x :: xs

/-! The call graph, read off the typed bodies. -/

mutual
  /-- Whether every function `e` calls satisfies `ok`. -/
  def TExpr.callsAll (ok : Nat → Bool) : TExpr → Bool
    | .int _ _ => true
    | .bool _ => true
    | .slot _ => true
    | .neg _ e => e.callsAll ok
    | .binary _ _ a b => a.callsAll ok && b.callsAll ok
    | .compare _ _ a b => a.callsAll ok && b.callsAll ok
    | .convert _ _ e => e.callsAll ok
    | .call f args => ok f && args.callsAll ok
  def TArgs.callsAll (ok : Nat → Bool) : TArgs → Bool
    | .nil => true
    | .cons e rest => e.callsAll ok && rest.callsAll ok
end

def TStmt.callsAll (ok : Nat → Bool) : TStmt → Bool
  | .bind e => e.callsAll ok
  | .discard e => e.callsAll ok

def returnedCallsAll (ok : Nat → Bool) : Option TExpr → Bool
  | none => true
  | some e => e.callsAll ok

/-- Every call chain from `f`, `f` counted, has at most `n` functions. False for
a function that reaches a cycle, whatever `n` is. -/
def depthOk (tp : List TFunction) : Nat → Nat → Bool
  | 0, _ => false
  | n + 1, f =>
    match tp[f]? with
    | none => false
    | some tf => tf.body.all (·.callsAll (depthOk tp n)) && returnedCallsAll (depthOk tp n) tf.returned

/-- The most functions of one module (`MAX_FUNCTIONS`). -/
def maxFunctions : Nat := 256

/-- The checker. `some` is acceptance, with the typed program. -/
def check (t : Option Width) (p : List Function) : Option (List TFunction) :=
  if p.length = 0 ∨ maxFunctions < p.length then none
  else
    (elabFunctions t (p.map Function.sig) p).bind fun tp =>
      if (List.range tp.length).all (depthOk tp ScalarCallRecursion.maxDepth) then some tp else none

/-! ## The evaluator -/

/-- A value with its type. The Rust evaluator carries the bare number. -/
inductive Value where
  | unit
  | scalar (s : Scalar) (n : Int)
  deriving DecidableEq, Repr

def Value.is (t : Option Width) : Value → Ty → Bool
  | .unit, .unit => true
  | .scalar s n, .scalar s' => decide (s = s') && fits t s n
  | _, _ => false

/-- The values are of the types, position by position, and as many. -/
def valuesAre (t : Option Width) : List Value → List Ty → Bool
  | [], [] => true
  | v :: vs, ty :: tys => v.is t ty && valuesAre t vs tys
  | _, _ => false

/-- Why a run ends without a value. `stuck` is a state no rule covers: an
operand of another type, an unbound slot, an unknown callee, a wrong argument
list, arithmetic at a type that has none. -/
inductive Stop where
  | fault (e : ArithError)
  | steps
  | calls
  | depth
  | stuck
  deriving DecidableEq, Repr

/-- What is left of the run's step and call bounds; `none` is unbounded. -/
structure Fuel where
  steps : Option Nat
  calls : Option Nat
  deriving DecidableEq, Repr

def Fuel.unlimited : Fuel := ⟨none, none⟩

abbrev Run (α : Type) := Except Stop (α × Fuel)

def andThen {α β : Type} (r : Run α) (k : α → Fuel → Run β) : Run β :=
  match r with
  | .ok (a, fuel) => k a fuel
  | .error stop => .error stop

def Fuel.step (fuel : Fuel) : Run Unit :=
  match fuel.steps with
  | none => .ok ((), fuel)
  | some n => if n = 0 then .error .steps else .ok ((), { fuel with steps := some (n - 1) })

def Fuel.call (fuel : Fuel) : Run Unit :=
  match fuel.calls with
  | none => .ok ((), fuel)
  | some n => if n = 0 then .error .calls else .ok ((), { fuel with calls := some (n - 1) })

/-- The number of a value of type `s`, or `stuck`. -/
def number (s : Scalar) (v : Value) (fuel : Fuel) : Run Int :=
  match v with
  | .unit => .error .stuck
  | .scalar s' n => if s' = s then .ok (n, fuel) else .error .stuck

def raised (s : Scalar) (r : Except ArithError Int) (fuel : Fuel) : Run Value :=
  match r with
  | .ok n => .ok (.scalar s n, fuel)
  | .error e => .error (.fault e)

def isInteger (t : Option Width) (s : Scalar) : Bool := decide (s ≠ .bool) && (s.range t).isSome

mutual
  /-- `call` is the meaning of a direct call. Operands and arguments run left to
  right, and every expression costs one step before its operands run. -/
  def eval (t : Option Width) (call : Nat → List Value → Fuel → Run Value) (frame : List Value) :
      TExpr → Fuel → Run Value
    | .int s n, fuel => andThen fuel.step fun _ fuel => .ok (.scalar s n, fuel)
    | .bool b, fuel =>
      andThen fuel.step fun _ fuel => .ok (.scalar .bool (if b then 1 else 0), fuel)
    | .slot i, fuel =>
      andThen fuel.step fun _ fuel =>
        match frame[i]? with
        | some v => .ok (v, fuel)
        | none => .error .stuck
    | .neg s e, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval t call frame e fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          if isInteger t s then raised s (checkedE t .sub s 0 x) fuel else .error .stuck
    | .binary op s a b, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval t call frame a fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          andThen (eval t call frame b fuel) fun w fuel => andThen (number s w fuel) fun y fuel =>
            if isInteger t s then raised s (checkedE t op s x y) fuel else .error .stuck
    | .compare c s a b, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval t call frame a fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          andThen (eval t call frame b fuel) fun w fuel => andThen (number s w fuel) fun y fuel =>
            match ScalarTypes.compare c s x y with
            | some r => .ok (.scalar .bool (if r then 1 else 0), fuel)
            | none => .error .stuck
    | .convert src dst e, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval t call frame e fuel) fun v fuel => andThen (number src v fuel) fun x fuel =>
          if isInteger t src && isInteger t dst then raised dst (convertE t src dst x) fuel
          else .error .stuck
    | .call f args, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (evalArgs t call frame args fuel) fun vs fuel => call f vs fuel
  def evalArgs (t : Option Width) (call : Nat → List Value → Fuel → Run Value)
      (frame : List Value) : TArgs → Fuel → Run (List Value)
    | .nil, fuel => .ok ([], fuel)
    | .cons e rest, fuel =>
      andThen (eval t call frame e fuel) fun v fuel =>
        andThen (evalArgs t call frame rest fuel) fun vs fuel => .ok (v :: vs, fuel)
end

/-- A `let` appends its value to the frame; a `unit` value cannot be bound. -/
def runBody (t : Option Width) (call : Nat → List Value → Fuel → Run Value)
    (returned : Option TExpr) : List Value → List TStmt → Fuel → Run Value
  | frame, [], fuel =>
    match returned with
    | none => .ok (.unit, fuel)
    | some e => eval t call frame e fuel
  | frame, .bind e :: rest, fuel =>
    andThen (eval t call frame e fuel) fun v fuel =>
      if v = .unit then .error .stuck else runBody t call returned (frame ++ [v]) rest fuel
  | frame, .discard e :: rest, fuel =>
    andThen (eval t call frame e fuel) fun _ fuel => runBody t call returned frame rest fuel

/-- One invocation, with at most `d` nested frames, this one counted. -/
def invoke (t : Option Width) (tp : List TFunction) : Nat → Nat → List Value → Fuel → Run Value
  | 0, _, _, _ => .error .depth
  | d + 1, f, args, fuel =>
    andThen fuel.call fun _ fuel =>
      match tp[f]? with
      | none => .error .stuck
      | some tf =>
        if valuesAre t args tf.sig.params then
          runBody t (invoke t tp d) tf.returned args tf.body fuel
        else .error .stuck

/-- The most expressions one run evaluates (`MAX_STEPS`). -/
def maxSteps : Nat := 100000

def Fuel.route : Fuel := ⟨some maxSteps, some ScalarCallRecursion.maxCalls⟩

/-- The frames the route's evaluator admits: it refuses an invocation nested
deeper than `maxDepth`, and the entry is at depth 0. -/
def frames : Nat := ScalarCallRecursion.maxDepth + 1

/-! ## Soundness of the operations -/

theorem isInteger_iff {t : Option Width} {s : Scalar} : isInteger t s = true ↔ Integer t s := by
  simp [isInteger, Integer]

/-- What a run may be: a value satisfying `P`, a named arithmetic error, or a
bound the caller set. `stuck` and `depth` are excluded. -/
def Sound {α : Type} (fuel : Fuel) (P : α → Prop) : Run α → Prop
  | .ok (a, rest) => P a ∧ (fuel = .unlimited → rest = .unlimited)
  | .error (.fault _) => True
  | .error .steps => fuel ≠ .unlimited
  | .error .calls => fuel ≠ .unlimited
  | .error .depth => False
  | .error .stuck => False

theorem Sound.andThen {α β : Type} {fuel : Fuel} {P : α → Prop} {Q : β → Prop} {r : Run α}
    {k : α → Fuel → Run β} (hr : Sound fuel P r)
    (hk : ∀ a rest, P a → Sound rest Q (k a rest)) : Sound fuel Q (andThen r k) := by
  match r, hr with
  | .ok (a, rest), ⟨ha, hrest⟩ =>
    have h := hk a rest ha
    simp only [ScalarCallsTyping.andThen]
    revert h
    match k a rest with
    | .ok (b, last) => exact fun h => ⟨h.1, fun hf => h.2 (hrest hf)⟩
    | .error (.fault _) => exact fun _ => trivial
    | .error .steps => exact fun h hf => h (hrest hf)
    | .error .calls => exact fun h hf => h (hrest hf)
    | .error .depth => exact fun h => h
    | .error .stuck => exact fun h => h
  | .error (.fault _), _ => trivial
  | .error .steps, h => exact h
  | .error .calls, h => exact h

theorem sound_ok {α : Type} {fuel : Fuel} {P : α → Prop} {a : α} (h : P a) :
    Sound fuel P (.ok (a, fuel)) := ⟨h, id⟩

theorem step_sound (fuel : Fuel) : Sound fuel (fun _ => True) fuel.step := by
  unfold Fuel.step
  split
  · exact sound_ok trivial
  · rename_i n hn
    have hf : fuel ≠ .unlimited := by intro h; simp [h, Fuel.unlimited] at hn
    split
    · exact hf
    · exact ⟨trivial, fun h => absurd h hf⟩

theorem call_sound (fuel : Fuel) : Sound fuel (fun _ => True) fuel.call := by
  unfold Fuel.call
  split
  · exact sound_ok trivial
  · rename_i n hn
    have hf : fuel ≠ .unlimited := by intro h; simp [h, Fuel.unlimited] at hn
    split
    · exact hf
    · exact ⟨trivial, fun h => absurd h hf⟩

theorem number_sound {t : Option Width} {s : Scalar} {v : Value} (fuel : Fuel)
    (h : v.is t (.scalar s) = true) : Sound fuel (fun n => fits t s n = true) (number s v fuel) := by
  cases v with
  | unit => simp [Value.is] at h
  | scalar s' n =>
    simp only [Value.is, Bool.and_eq_true, decide_eq_true_eq] at h
    obtain ⟨rfl, hn⟩ := h
    simp only [number, ↓reduceIte]
    exact sound_ok hn

theorem raised_sound {t : Option Width} {s : Scalar} {r : Except ArithError Int} (fuel : Fuel)
    (h : ∀ n, r = .ok n → fits t s n = true) :
    Sound fuel (fun v => v.is t (.scalar s) = true) (raised s r fuel) := by
  cases r with
  | error e => trivial
  | ok n => exact sound_ok (by simp [Value.is, h n rfl])

theorem bool_is_bool (t : Option Width) (b : Bool) :
    (Value.scalar .bool (if b then 1 else 0)).is t (.scalar .bool) = true := by
  cases b <;> simp [Value.is, fits, ScalarTypes.Ty.range]

theorem compare_total {c : Cmp} {s : Scalar} (h : s = .bool → ordering c = false) (x y : Int) :
    ∃ r, ScalarTypes.compare c s x y = some r := by
  by_cases hs : s = .bool
  · have hc := h hs
    cases c <;> first | exact ⟨_, rfl⟩ | simp [ordering] at hc
  · exact ScalarTypes.integer_comparison_total c s x y hs

/-- **A fault names what happened.** For operands of an integer type, an
arithmetic error is a zero divisor, an exact result outside the type, or the one
signed remainder `MIN % -1`. -/
theorem arithmetic_fault_is_genuine {t : Option Width} {op : Op} {s : Scalar} {a b : Int}
    {e : ArithError} (hs : Integer t s) (ha : fits t s a = true) (hb : fits t s b = true)
    (h : checkedE t op s a b = .error e) :
    (e = .divisionByZero ∧ (op = .div ∨ op = .rem) ∧ b = 0) ∨
      (e = .overflow ∧ (fits t s (ScalarTypes.exact op a b) = false ∨
        ((op = .div ∨ op = .rem) ∧ s.signed = true ∧ b = -1 ∧
          ∃ hi, s.range t = some (a, hi)))) := by
  have hc : checked t op s a b = none := ScalarTypedErrors.checkedE_raises_iff.mp ⟨e, h⟩
  have he := ScalarTypedErrors.checkedE_raises_classified h
  obtain ⟨hbool, hr⟩ := hs
  obtain ⟨⟨lo, hi⟩, hr⟩ := Option.isSome_iff_exists.mp hr
  simp only [checked, hbool, ↓reduceIte, hr, ha, hb, and_self] at hc
  have out : ∀ r, ScalarTypes.raw s.signed lo op a b = some r → fits t s r = false := by
    intro r hraw
    rw [hraw] at hc
    simpa [ScalarTypes.narrow] using hc
  cases op with
  | add => exact .inr ⟨he, .inl (out _ rfl)⟩
  | sub => exact .inr ⟨he, .inl (out _ rfl)⟩
  | mul => exact .inr ⟨he, .inl (out _ rfl)⟩
  | div | rem =>
    by_cases hz : b = 0
    · exact .inl ⟨by simpa [ScalarTypedErrors.classify, hz] using he, by simp, hz⟩
    · refine .inr ⟨by simpa [ScalarTypedErrors.classify, hz] using he, ?_⟩
      by_cases hm : s.signed = true ∧ a = lo ∧ b = -1
      · exact .inr ⟨by simp, hm.1, hm.2.2, hi, by rw [hm.2.1]; exact hr⟩
      · exact .inl (out _ (by simp [ScalarTypes.raw, hz, hm]))

/-! ## Soundness of the evaluator on typed terms -/

theorem slot_typed {t : Option Width} : ∀ {frame : List Value} {locals : List Ty} {i : Nat} {ty : Ty},
    valuesAre t frame locals = true → locals[i]? = some ty →
      ∃ v, frame[i]? = some v ∧ v.is t ty = true := by
  intro frame
  induction frame with
  | nil =>
    intro locals i ty h hi
    cases locals with
    | nil => simp at hi
    | cons _ _ => simp [valuesAre] at h
  | cons v vs ih =>
    intro locals i ty h hi
    cases locals with
    | nil => simp [valuesAre] at h
    | cons ty' tys =>
      simp only [valuesAre, Bool.and_eq_true] at h
      cases i with
      | zero =>
        simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
        exact ⟨v, by simp, hi ▸ h.1⟩
      | succ j =>
        simp only [List.getElem?_cons_succ] at hi ⊢
        exact ih h.2 hi

theorem frame_push {t : Option Width} {v : Value} {ty : Ty} (hv : v.is t ty = true) :
    ∀ {frame : List Value} {locals : List Ty}, valuesAre t frame locals = true →
      valuesAre t (frame ++ [v]) (locals ++ [ty]) = true
  | [], [], _ => by simp [valuesAre, hv]
  | [], _ :: _, h => by simp [valuesAre] at h
  | _ :: _, [], h => by simp [valuesAre] at h
  | w :: ws, ty' :: tys, h => by
    simp only [valuesAre, Bool.and_eq_true, List.cons_append] at h ⊢
    exact ⟨h.1, frame_push hv h.2⟩

/-- The meaning of a call is sound for every callee `ok` admits. -/
def CallSound (t : Option Width) (sigs : List Sig) (ok : Nat → Bool)
    (call : Nat → List Value → Fuel → Run Value) : Prop :=
  ∀ f sig args fuel, ok f = true → sigs[f]? = some sig → valuesAre t args sig.params = true →
    Sound fuel (fun v => v.is t sig.result = true) (call f args fuel)

mutual
  theorem eval_sound {t : Option Width} {sigs : List Sig} {locals : List Ty} {ok : Nat → Bool}
      {call : Nat → List Value → Fuel → Run Value} {frame : List Value}
      (hc : CallSound t sigs ok call) (hf : valuesAre t frame locals = true) :
      ∀ (e : TExpr) (ty : Ty) (fuel : Fuel), HasTy t sigs locals e ty → e.callsAll ok = true →
        Sound fuel (fun v => v.is t ty = true) (eval t call frame e fuel)
    | .int s n, ty, fuel, h, _ => by
      cases h with
      | int hs hn =>
        exact (step_sound fuel).andThen fun _ _ _ => sound_ok (by simp [Value.is, hn])
    | .bool b, ty, fuel, h, _ => by
      cases h
      exact (step_sound fuel).andThen fun _ _ _ => sound_ok (bool_is_bool t b)
    | .slot i, ty, fuel, h, _ => by
      cases h with
      | slot hi =>
        obtain ⟨v, hv, hty⟩ := slot_typed hf hi
        refine (step_sound fuel).andThen fun _ _ _ => ?_
        simp only [hv]
        exact sound_ok hty
    | .neg s e, ty, fuel, h, ho => by
      cases h with
      | neg hs he =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hc hf e _ fuel he ho).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        simp only [isInteger_iff.mpr hs, ↓reduceIte]
        exact raised_sound fuel fun n => ScalarTypedErrors.checkedE_in_range
    | .binary op s a b, ty, fuel, h, ho => by
      simp only [TExpr.callsAll, Bool.and_eq_true] at ho
      cases h with
      | binary hs ha hb =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hc hf a _ fuel ha ho.1).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        refine (eval_sound hc hf b _ fuel hb ho.2).andThen fun w fuel hw => ?_
        refine (number_sound fuel hw).andThen fun y fuel _ => ?_
        simp only [isInteger_iff.mpr hs, ↓reduceIte]
        exact raised_sound fuel fun n => ScalarTypedErrors.checkedE_in_range
    | .compare c s a b, ty, fuel, h, ho => by
      simp only [TExpr.callsAll, Bool.and_eq_true] at ho
      cases h with
      | compare hs ha hb =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hc hf a _ fuel ha ho.1).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        refine (eval_sound hc hf b _ fuel hb ho.2).andThen fun w fuel hw => ?_
        refine (number_sound fuel hw).andThen fun y fuel _ => ?_
        obtain ⟨r, hr⟩ := compare_total hs x y
        simp only [hr]
        exact sound_ok (bool_is_bool t r)
    | .convert src dst e, ty, fuel, h, ho => by
      cases h with
      | convert hs hd he =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hc hf e _ fuel he ho).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel hx => ?_
        simp only [isInteger_iff.mpr hs, isInteger_iff.mpr hd, Bool.and_self, ↓reduceIte]
        refine raised_sound fuel fun n hn => ?_
        unfold convertE at hn
        split at hn
        · rename_i w hw
          cases hn
          exact (ScalarTypes.convert_value hw).2
        · contradiction
    | .call f args, ty, fuel, h, ho => by
      simp only [TExpr.callsAll, Bool.and_eq_true] at ho
      cases h with
      | call hsig ha =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (evalArgs_sound hc hf args _ fuel ha ho.2).andThen fun vs fuel hvs => ?_
        exact hc f _ vs fuel ho.1 hsig hvs
  theorem evalArgs_sound {t : Option Width} {sigs : List Sig} {locals : List Ty} {ok : Nat → Bool}
      {call : Nat → List Value → Fuel → Run Value} {frame : List Value}
      (hc : CallSound t sigs ok call) (hf : valuesAre t frame locals = true) :
      ∀ (args : TArgs) (tys : List Ty) (fuel : Fuel), HasTys t sigs locals args tys →
        args.callsAll ok = true →
        Sound fuel (fun vs => valuesAre t vs tys = true) (evalArgs t call frame args fuel)
    | .nil, tys, fuel, h, _ => by
      cases h
      exact sound_ok (by simp [valuesAre])
    | .cons e rest, tys, fuel, h, ho => by
      simp only [TArgs.callsAll, Bool.and_eq_true] at ho
      cases h with
      | cons he hr =>
        refine (eval_sound hc hf e _ fuel he ho.1).andThen fun v fuel hv => ?_
        refine (evalArgs_sound hc hf rest _ fuel hr ho.2).andThen fun vs fuel hvs => ?_
        exact sound_ok (by simp [valuesAre, hv, hvs])
end

theorem runBody_sound {t : Option Width} {sigs : List Sig} {ok : Nat → Bool}
    {call : Nat → List Value → Fuel → Run Value} {result : Ty} (hc : CallSound t sigs ok call)
    {locals : List Ty} {body : List TStmt} {returned : Option TExpr}
    (h : BodyTyped t sigs result locals body returned) :
    ∀ (frame : List Value) (fuel : Fuel), valuesAre t frame locals = true →
      body.all (·.callsAll ok) = true → returnedCallsAll ok returned = true →
      Sound fuel (fun v => v.is t result = true) (runBody t call returned frame body fuel) := by
  induction h with
  | done hr =>
    intro frame fuel _ _ _
    subst hr
    exact sound_ok (by simp [Value.is])
  | value he =>
    intro frame fuel hf _ ho
    exact eval_sound hc hf _ _ fuel he ho
  | bind he _ ih =>
    intro frame fuel hf ho hr
    simp only [List.all_cons, Bool.and_eq_true] at ho
    refine (eval_sound hc hf _ _ fuel he ho.1).andThen fun v fuel hv => ?_
    have hu : v ≠ .unit := by intro hu; simp [hu, Value.is] at hv
    simp only [hu, ↓reduceIte]
    exact ih _ fuel (frame_push hv hf) ho.2 hr
  | discard he _ ih =>
    intro frame fuel hf ho hr
    simp only [List.all_cons, Bool.and_eq_true] at ho
    exact (eval_sound hc hf _ _ fuel he ho.1).andThen fun _ fuel _ => ih _ fuel hf ho.2 hr

/-- An invocation of a typed program is sound whenever the frames allowed cover
the callee's longest call chain. -/
theorem invoke_sound {t : Option Width} {tp : List TFunction} (hp : ProgramTyped t tp) :
    ∀ d n, n ≤ d → CallSound t (tp.map (·.sig)) (depthOk tp n) (invoke t tp d) := by
  intro d
  induction d with
  | zero =>
    intro n hn f sig args fuel ho _ _
    obtain rfl : n = 0 := by omega
    simp [depthOk] at ho
  | succ d ih =>
    intro n hn f sig args fuel ho hsig hargs
    cases n with
    | zero => simp [depthOk] at ho
    | succ m =>
      refine (call_sound fuel).andThen fun _ fuel _ => ?_
      simp only [depthOk] at ho
      cases htf : tp[f]? with
      | none => simp [htf] at ho
      | some tf =>
        simp only [htf, Bool.and_eq_true] at ho
        simp only [List.getElem?_map, htf, Option.map_some, Option.some.injEq] at hsig
        subst hsig
        simp only [hargs, ↓reduceIte]
        exact runBody_sound (ih m (by omega)) (hp f tf htf) args fuel hargs ho.1 ho.2

/-! ## Soundness of the checker -/

theorem integerAt_some {t : Option Width} {ty : Ty} {s : Scalar} (h : integerAt t ty = some s) :
    ty = .scalar s ∧ Integer t s := by
  cases ty with
  | unit => simp [integerAt] at h
  | scalar s' =>
    simp only [integerAt] at h
    split at h
    · rename_i hi
      cases h
      exact ⟨rfl, hi⟩
    · contradiction

theorem comparedAt_some {c : Cmp} {x y : Option Ty} {s : Scalar} (h : comparedAt c x y = some s) :
    s = .bool → ordering c = false := by
  simp only [comparedAt, Option.bind_eq_some_iff] at h
  obtain ⟨ty, _, h⟩ := h
  split at h
  · contradiction
  · split at h
    · contradiction
    · rename_i hn
      cases h
      intro hs
      simpa [hs] using hn

mutual
  theorem elabExpr_sound {t : Option Width} {sigs : List Sig} {locals : List Ty} :
      ∀ (e : Expr) (want : Ty) (x : TExpr × Option Int), elabExpr t sigs locals e want = some x →
        HasTy t sigs locals x.1 want
    | .int n, want, x, h => by
      simp only [elabExpr, Option.bind_eq_some_iff] at h
      obtain ⟨s, hs, h⟩ := h
      obtain ⟨rfl, hi⟩ := integerAt_some hs
      split at h
      · rename_i hn
        cases h
        exact .int hi.1 hn
      · contradiction
    | .bool b, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · rename_i hw
        cases h
        subst hw
        exact .bool
      · contradiction
    | .slot i, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · rename_i hi
        cases h
        exact .slot hi
      · contradiction
    | .neg e, want, x, h => by
      simp only [elabExpr, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
      obtain ⟨s, hs, _, _, y, hy, c, _, rfl⟩ := h
      obtain ⟨rfl, hi⟩ := integerAt_some hs
      exact .neg hi (elabExpr_sound e _ y hy)
    | .binary op a b, want, x, h => by
      simp only [elabExpr, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
      obtain ⟨s, hs, _, _, y, hy, z, hz, c, _, rfl⟩ := h
      obtain ⟨rfl, hi⟩ := integerAt_some hs
      exact .binary hi (elabExpr_sound a _ y hy) (elabExpr_sound b _ z hz)
    | .compare c a b, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · rename_i hw
        subst hw
        simp only [Option.bind_eq_some_iff] at h
        obtain ⟨_, _, _, _, s, hs, y, hy, z, hz, h⟩ := h
        cases h
        exact .compare (comparedAt_some hs) (elabExpr_sound a _ y hy) (elabExpr_sound b _ z hz)
      · contradiction
    | .convert e dst, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · rename_i hw
        subst hw
        simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
        obtain ⟨_, _, src, hsrc, dst', hdst, y, hy, c, _, rfl⟩ := h
        obtain ⟨hd, hdi⟩ := integerAt_some hdst
        cases hd
        exact .convert (integerAt_some hsrc).2 hdi (elabExpr_sound e _ y hy)
      · contradiction
    | .call f args, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · contradiction
      · rename_i sig hsig
        split at h
        · rename_i hr
          simp only [Option.map_eq_some_iff] at h
          obtain ⟨xs, hxs, rfl⟩ := h
          subst hr
          exact .call hsig (elabArgs_sound args _ xs hxs)
        · contradiction
  theorem elabArgs_sound {t : Option Width} {sigs : List Sig} {locals : List Ty} :
      ∀ (args : Args) (tys : List Ty) (xs : TArgs), elabArgs t sigs locals args tys = some xs →
        HasTys t sigs locals xs tys
    | .nil, [], xs, h => by
      simp only [elabArgs, Option.some.injEq] at h
      subst h
      exact .nil
    | .nil, _ :: _, xs, h => by simp [elabArgs] at h
    | .cons _ _, [], xs, h => by simp [elabArgs] at h
    | .cons e rest, ty :: tys, xs, h => by
      simp only [elabArgs, Option.bind_eq_some_iff] at h
      obtain ⟨_, _, h⟩ := h
      split at h
      · simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
        obtain ⟨y, hy, ys, hys, rfl⟩ := h
        exact .cons (elabExpr_sound e _ y hy) (elabArgs_sound rest _ ys hys)
      · contradiction
end

theorem elabBody_sound {t : Option Width} {sigs : List Sig} {result : Ty}
    {returned : Option Expr} : ∀ (body : List Stmt) (locals : List Ty)
      (r : List TStmt × Option TExpr), elabBody t sigs result returned locals body = some r →
        BodyTyped t sigs result locals r.1 r.2 := by
  intro body
  induction body with
  | nil =>
    intro locals r h
    simp only [elabBody] at h
    split at h
    · split at h
      · rename_i hr
        cases h
        exact .done hr
      · contradiction
    · simp only [Option.bind_eq_some_iff] at h
      obtain ⟨_, _, h⟩ := h
      split at h
      · simp only [Option.map_eq_some_iff] at h
        obtain ⟨x, hx, rfl⟩ := h
        exact .value (elabExpr_sound _ _ x hx)
      · contradiction
  | cons s rest ih =>
    intro locals r h
    cases s with
    | bind annotation e =>
      simp only [elabBody, Option.bind_eq_some_iff] at h
      obtain ⟨_, _, h⟩ := h
      split at h
      · contradiction
      · split at h
        · simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
          obtain ⟨x, hx, y, hy, rfl⟩ := h
          exact .bind (elabExpr_sound e _ x hx) (ih _ y hy)
        · contradiction
    | discard e =>
      simp only [elabBody, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
      obtain ⟨_, _, x, hx, y, hy, rfl⟩ := h
      exact .discard (elabExpr_sound e _ x hx) (ih _ y hy)

theorem elabFunction_sound {t : Option Width} {sigs : List Sig} {f : Function} {x : TFunction}
    (h : elabFunction t sigs f = some x) : FunctionTyped t sigs x ∧ x.sig = f.sig := by
  cases f with
  | fn params result body returned =>
    simp only [elabFunction] at h
    split at h
    · simp only [Option.map_eq_some_iff] at h
      obtain ⟨r, hr, rfl⟩ := h
      exact ⟨elabBody_sound body params r hr, rfl⟩
    · contradiction

theorem elabFunctions_sound {t : Option Width} {sigs : List Sig} :
    ∀ (p : List Function) (tp : List TFunction), elabFunctions t sigs p = some tp →
      tp.map (·.sig) = p.map Function.sig ∧ ∀ (f : Nat) (tf : TFunction), tp[f]? = some tf → FunctionTyped t sigs tf
  | [], tp, h => by
    simp only [elabFunctions, Option.some.injEq] at h
    subst h
    exact ⟨rfl, by simp⟩
  | g :: rest, tp, h => by
    simp only [elabFunctions, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨x, hx, xs, hxs, rfl⟩ := h
    obtain ⟨hty, hsig⟩ := elabFunction_sound hx
    obtain ⟨hsigs, hrest⟩ := elabFunctions_sound rest xs hxs
    refine ⟨by simp [hsig, hsigs], fun f tf hf => ?_⟩
    cases f with
    | zero =>
      simp only [List.getElem?_cons_zero, Option.some.injEq] at hf
      exact hf ▸ hty
    | succ f => exact hrest f tf (by simpa using hf)

/-- **An accepted program is typed**, its functions keep their declared
signatures, and no function reaches a call cycle: every chain of calls has at
most `maxDepth` functions. -/
theorem check_sound {t : Option Width} {p : List Function} {tp : List TFunction}
    (h : check t p = some tp) :
    ProgramTyped t tp ∧ tp.map (·.sig) = p.map Function.sig ∧
      ∀ f, f < tp.length → depthOk tp ScalarCallRecursion.maxDepth f = true := by
  simp only [check] at h
  split at h
  · contradiction
  · simp only [Option.bind_eq_some_iff] at h
    obtain ⟨tp', helab, h⟩ := h
    split at h
    · rename_i hd
      cases h
      obtain ⟨hsigs, hty⟩ := elabFunctions_sound p tp helab
      refine ⟨fun f tf hf => hsigs ▸ hty f tf hf, hsigs, fun f hf => ?_⟩
      exact List.all_eq_true.mp hd f (List.mem_range.mpr hf)
    · contradiction

/-! ## Type soundness -/

theorem checked_invocation_is_sound {t : Option Width} {p : List Function} {tp : List TFunction}
    (accepted : check t p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre t args fn.sig.params = true) (fuel : Fuel) :
    Sound fuel (fun v => v.is t fn.sig.result = true) (invoke t tp frames f args fuel) := by
  obtain ⟨hty, hsigs, hdepth⟩ := check_sound accepted
  have hsig : (tp.map (·.sig))[f]? = some fn.sig := by rw [hsigs]; simp [hf]
  have hlt : f < tp.length := by
    have := (List.getElem?_eq_some_iff.mp hsig).1
    simpa using this
  exact invoke_sound hty frames ScalarCallRecursion.maxDepth (by simp [frames]) f fn.sig args fuel
    (hdepth f hlt) hsig typed

/-- **Type soundness of the fragment.** Call any function of an accepted program
with arguments of its parameter types, under any step and call bounds. The run
returns a value of the declared result type, or raises a named arithmetic error,
or reaches one of the bounds that were set. No other outcome exists: the run is
never stuck and never nests deeper than the route allows. -/
theorem checked_program_is_sound {t : Option Width} {p : List Function} {tp : List TFunction}
    (accepted : check t p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre t args fn.sig.params = true) (fuel : Fuel) :
    (∃ v rest, invoke t tp frames f args fuel = .ok (v, rest) ∧ v.is t fn.sig.result = true) ∨
      (∃ e, invoke t tp frames f args fuel = .error (.fault e)) ∨
      (fuel ≠ .unlimited ∧ (invoke t tp frames f args fuel = .error .steps ∨
        invoke t tp frames f args fuel = .error .calls)) := by
  have h := checked_invocation_is_sound accepted hf typed fuel
  revert h
  match invoke t tp frames f args fuel with
  | .ok (v, rest) => exact fun h => .inl ⟨v, rest, rfl, h.1⟩
  | .error (.fault e) => exact fun _ => .inr (.inl ⟨e, rfl⟩)
  | .error .steps => exact fun h => .inr (.inr ⟨h, .inl rfl⟩)
  | .error .calls => exact fun h => .inr (.inr ⟨h, .inr rfl⟩)
  | .error .depth => exact fun h => h.elim
  | .error .stuck => exact fun h => h.elim

/-- **Without the resource bounds** every call of an accepted program ends, in a
value of the declared result type or in a named arithmetic error. -/
theorem checked_program_is_total {t : Option Width} {p : List Function} {tp : List TFunction}
    (accepted : check t p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre t args fn.sig.params = true) :
    (∃ v rest, invoke t tp frames f args .unlimited = .ok (v, rest) ∧
        v.is t fn.sig.result = true) ∨
      (∃ e, invoke t tp frames f args .unlimited = .error (.fault e)) := by
  rcases checked_program_is_sound accepted hf typed .unlimited with h | h | ⟨h, _⟩
  · exact .inl h
  · exact .inr h
  · exact absurd rfl h

/-! ## The decision the vectors compare -/

/-- The checker's decision, then the outcome of one run under the route's
bounds. The arguments are bare numbers, as the Rust `invoke` takes them. -/
inductive Outcome where
  | refused
  | noEntry
  | badArguments
  | unit
  | value (n : Int)
  | fault (e : ArithError)
  | steps
  | calls
  | depth
  | stuck
  deriving DecidableEq, Repr

/-- Bare numbers as values of the parameter types. -/
def supply : List Int → List Ty → List Value
  | n :: ns, .scalar s :: tys => .scalar s n :: supply ns tys
  | _ :: ns, .unit :: tys => .unit :: supply ns tys
  | _, _ => []

def outcome : Run Value → Outcome
  | .ok (.unit, _) => .unit
  | .ok (.scalar _ n, _) => .value n
  | .error (.fault e) => .fault e
  | .error .steps => .steps
  | .error .calls => .calls
  | .error .depth => .depth
  | .error .stuck => .stuck

structure Case where
  target : Option Width
  program : List Function
  entry : Nat
  arguments : List Int

def decideCase (c : Case) : Outcome :=
  match check c.target c.program with
  | none => .refused
  | some tp =>
    match tp[c.entry]? with
    | none => .noEntry
    | some tf =>
      let args := supply c.arguments tf.sig.params
      if c.arguments.length = tf.sig.params.length ∧
          valuesAre c.target args tf.sig.params = true then
        outcome (invoke c.target tp frames c.entry args .route)
      else .badArguments

/-- **No case is decided `stuck` or `depth`.** -/
theorem decideCase_never_stuck (c : Case) : decideCase c ≠ .stuck ∧ decideCase c ≠ .depth := by
  unfold decideCase
  split
  · simp
  · rename_i tp hc
    split
    · simp
    · rename_i tf htf
      simp only
      split
      · rename_i ha
        obtain ⟨_, hsigs, _⟩ := check_sound hc
        have hsig : (c.program.map Function.sig)[c.entry]? = some tf.sig := by
          rw [← hsigs]; simp [htf]
        simp only [List.getElem?_map, Option.map_eq_some_iff] at hsig
        obtain ⟨fn, hfn, hsig⟩ := hsig
        have h := checked_program_is_sound hc hfn (args := supply c.arguments tf.sig.params)
          (by rw [hsig]; exact ha.2) .route
        rcases h with ⟨v, rest, h, _⟩ | ⟨e, h⟩ | ⟨_, h | h⟩ <;> rw [h]
        · cases v <;> simp [outcome]
        all_goals simp [outcome]
      · simp

/-! ## The hypotheses are needed, and the statement is not vacuous -/

def i32 : Ty := .scalar .i32
def boolTy : Ty := .scalar .bool

/-- `fn inc(x: i32) -> i32 { let y = x + 1; return y; }`, `fn main() -> i32 { return inc(41); }`. -/
def incProgram : List Function :=
  [.fn [i32] i32 [.bind none (.binary .add (.slot 0) (.int 1))] (some (.slot 1)),
   .fn [] i32 [] (some (.call 0 (.cons (.int 41) .nil)))]

theorem inc_is_accepted_and_returns_42 : decideCase ⟨none, incProgram, 1, []⟩ = .value 42 := by
  decide

/-- The same accepted program raises when the argument is the type's maximum. -/
theorem inc_of_the_maximum_raises_overflow :
    decideCase ⟨none, incProgram, 0, [2147483647]⟩ = .fault .overflow := by decide

/-- The evaluator does get stuck on terms the checker does not produce: a `bool`
operand of an `i32` addition, an unbound slot, an unknown callee, a wrong
argument count, a `unit` operand. -/
theorem untyped_terms_get_stuck :
    let run := fun (body : TExpr) =>
      outcome (invoke none [⟨⟨[], i32⟩, [], some body⟩, ⟨⟨[], .unit⟩, [], none⟩] frames 0 []
        .unlimited)
    run (.binary .add .i32 (.bool true) (.int .i32 1)) = .stuck ∧ run (.slot 0) = .stuck ∧
      run (.call 7 .nil) = .stuck ∧ run (.call 1 (.cons (.int .i32 1) .nil)) = .stuck ∧
      run (.neg .i32 (.call 1 .nil)) = .stuck := by decide

/-- A self-call and a mutual call are refused by the call-graph rule alone: both
programs elaborate. The compiler decides recursion by its own budget rule
(`QCore.ScalarCallRecursion`), so recursive programs are outside the fragment. -/
def selfCall : List Function := [.fn [] i32 [] (some (.call 0 .nil))]
def mutualCall : List Function :=
  [.fn [] i32 [] (some (.call 1 .nil)), .fn [] i32 [] (some (.call 0 .nil))]

theorem recursion_is_outside_the_fragment :
    (elabFunctions none (selfCall.map Function.sig) selfCall).isSome = true ∧
      (check none selfCall).isNone = true ∧
      (elabFunctions none (mutualCall.map Function.sig) mutualCall).isSome = true ∧
      (check none mutualCall).isNone = true := by decide

/-- A chain of calls: function `i` calls function `i + 1`, and the last returns 7. -/
def chain (n : Nat) : List Function :=
  (List.range n).map fun i => .fn [] i32 [] (some (if i + 1 = n then .int 7 else .call (i + 1) .nil))

set_option maxRecDepth 20000 in
/-- The longest admitted chain has 64 functions. `scalar_calls_typing_vectors.rs`
checks the same two chains against the compiler. -/
theorem chain_bound :
    decideCase ⟨none, chain 64, 0, []⟩ = .value 7 ∧ decideCase ⟨none, chain 65, 0, []⟩ = .refused := by
  decide

set_option maxRecDepth 4000 in
/-- Without the call-graph rule the nesting bound is reached, so the rule is
needed for the soundness statement. -/
theorem recursion_reaches_the_nesting_bound :
    (elabFunctions none (selfCall.map Function.sig) selfCall).map
      (fun tp => outcome (invoke none tp frames 0 [] .unlimited)) = some .depth := by decide

/-- One refused program per rule: a `bool` returned as `i32`, a `unit` bound by
a `let`, mixed operand types, a wrong argument count, a literal outside its type,
`bool` arithmetic, a `bool` ordering, a constant fault, `usize` with no width. -/
theorem defective_programs_are_refused :
    ([ [.fn [] i32 [] (some (.bool true))],
       [.fn [] .unit [] none, .fn [] i32 [.bind none (.call 0 .nil)] (some (.int 0))],
       [.fn [.scalar .u8, i32] i32 [] (some (.binary .add (.slot 0) (.slot 1)))],
       [.fn [i32] i32 [] (some (.slot 0)), .fn [] i32 [] (some (.call 0 .nil))],
       [.fn [] (.scalar .u8) [] (some (.int 256))],
       [.fn [boolTy] boolTy [] (some (.binary .add (.slot 0) (.slot 0)))],
       [.fn [boolTy] boolTy [] (some (.compare .lt (.slot 0) (.slot 0)))],
       [.fn [] i32 [] (some (.binary .div (.int 1) (.int 0)))],
       [.fn [.scalar .usize] .unit [] none] ] : List (List Function)).all
      (fun p => (check none p).isNone) = true := by decide

/-- The step bound is charged before the call bound, and each stops the run. -/
theorem bounds_stop_the_run :
    ((check none incProgram).map fun tp =>
      [outcome (invoke none tp frames 1 [] ⟨some 5, some 2⟩),
       outcome (invoke none tp frames 1 [] ⟨some 6, some 2⟩),
       outcome (invoke none tp frames 1 [] ⟨some 6, some 1⟩),
       outcome (invoke none tp frames 1 [] ⟨some 0, some 1⟩)]) =
      some [.steps, .value 42, .calls, .steps] := by decide

end QCore.ScalarCallsTyping

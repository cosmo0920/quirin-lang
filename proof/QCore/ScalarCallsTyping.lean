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
import QCore.ScalarCallsFieldWrite
import QCore.ScalarCallsOutput
import QCore.ScalarCallsFloats

/-! Type soundness of a fragment of `source.scalar-calls.v1` (card
SCALAR-CALLS-TYPE-SOUNDNESS, row R04).

**The fragment.** Functions over `unit`, `bool`, the integer types of
`QCore.ScalarTypes` (`isize`/`usize` under a recorded width), `f32`, `f64` and the
module's records of them. Statements are `let`, a discarded call, a field write,
`print(EXPR);`, the line statements `print dec|hex X;` and `log LEVEL dec|hex X;`,
and `flush;`. A block ends in `return`, in `raise` or in a `match` on a call that may
raise. Expressions are integer, float and `bool` literals, locals, unary minus, the five
checked operations (no `%` on floats), comparisons, `as` conversions, direct calls,
`CALL?`, record constructions and field paths. Functions may call themselves and each
other.

**Float `dec` lines are inside the fragment** (card `W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`):
`QCore.FloatRenderRoundtrip.decText` gives the proved shortest round-trip decimal text,
and `check` (`checkWith true`) admits float `dec` lines into `checked_program_is_sound`.

**What is defined.** `check` follows the Rust `scalar_calls::check_for_target`
on this fragment: `synth` finds an expression's own type, `elabExpr` types it at the
wanted type and folds constants, `chainOk` bounds the call graph, `mutOk` and
`ioOk` decide the `mut` and `io` rows, `cmpOk` the `partial_eq` and `partial_ord` rows,
which are never inferred, and `printOk` keeps `print(EXPR);` out of a
module that uses anything newer. It returns the typed program. `invoke` runs a typed
program. Its values carry their type, and every type confusion, unbound slot,
wrong argument, unknown callee, unhandled or undeclared error and forbidden
write, line or float comparison is the outcome `stuck`, so the evaluator does not assume what the checker
should have ensured.

**What is proved.** `check_sound`: an accepted program satisfies the typing
relation. `checked_program_is_sound`: a call of any function of an accepted
program, with arguments of its parameter types, returns a value of its declared
result type, stops at a named arithmetic fault, raises an `ArithmeticError` its
row declares, or reaches a step or call bound the caller set. The error is one
the program's own operations and `raise` statements name. It is never stuck. It
reaches the nesting bound only from a function that reaches a call cycle. A
function whose row does not list `io` prints nothing (`undeclared_output_cannot_happen`).
A function whose row omits a comparison effect reaches no float comparison that needs
it (`undeclared_comparison_cannot_happen`). `QCore.ScalarCallsAdmission` adds the budget and measure rules, under which the
compiler publishes a module with a cycle.

**What stays a premise.** That the Rust checker and evaluator compute these
functions. `scalar_calls_typing.vectors.json`, `scalar_calls_constructs.vectors.json`,
`scalar_calls_printing.vectors.json` and `scalar_calls_floats.vectors.json` test it on finitely many programs, refused
ones included. Nothing here is about the parser or the emitted C. -/
namespace QCore.ScalarCallsTyping

open QCore.ScalarTypes (Width Op Cmp)
open QCore.ScalarTypedErrors (ArithError checkedE)
open QCore.ScalarCallsOutput (Line Event)
open QCore.FloatTypes (Effect)
open QCore.ScalarCallsFloats (fits numeric hasOp arith negate convert needs ordering faultsOf
  conversionFaults printable render render_total)

abbrev Scalar := ScalarCallsFloats.Scalar

inductive Ty where
  | unit
  | scalar (s : Scalar)
  /-- A record the module declares, by its position. -/
  | record (r : Nat)
  deriving DecidableEq, Repr

/-- A record type: each field's name and type, in declared order. Names are
numbers; only their equality matters. -/
abbrev Record := List (Nat × Ty)

/-- What the types of a module mean: the recorded width and its records. -/
structure World where
  target : Option Width
  records : List Record

/-! ## Source programs

A slot counts the names in scope where it is read, parameters first. The Rust
`Expr::Local` numbers the names of the whole function, so the two differ in the
second arm of a `match`; the Rust test translates. -/

mutual
  inductive Expr where
    | int (n : Int)
    /-- A float literal, by the character codes of its spelling. -/
    | float (text : List Nat)
    | bool (b : Bool)
    | slot (i : Nat)
    | neg (e : Expr)
    | binary (op : Op) (a b : Expr)
    | compare (c : Cmp) (a b : Expr)
    | convert (e : Expr) (dst : Scalar)
    | call (f : Nat) (args : Args)
    /-- `f(args)?` -/
    | propagate (f : Nat) (args : Args)
    /-- `R { name: e, … }`, in the order written. -/
    | construct (r : Nat) (fields : Fields)
    /-- `e.name.….name` -/
    | field (e : Expr) (path : List Nat)
  inductive Args where
    | nil
    | cons (e : Expr) (rest : Args)
  inductive Fields where
    | nil
    | cons (name : Nat) (e : Expr) (rest : Fields)
end

/-- `let` with an optional annotation binds the next slot; a discarded call and
the others bind none. -/
inductive Stmt where
  | bind (annotation : Option Ty) (e : Expr)
  | discard (e : Expr)
  | write (slot : Nat) (path : List Nat) (e : Expr)
  /-- `print(e);`, of an `i32` -/
  | print (e : Expr)
  /-- `print dec|hex e;` and `log LEVEL dec|hex e;` -/
  | line (l : Line) (e : Expr)
  | flush

/-- What `raise` raises: a variant, or the error an enclosing `Result::Err` arm
bound, counted from the outermost. -/
inductive Raise where
  | variant (e : ArithError)
  | bound (i : Nat)
  deriving DecidableEq, Repr

/-- Statements, then the block's end. A `match` has one arm per outcome, and
`okFirst` says which is written first. -/
inductive Block where
  | ret (body : List Stmt) (e : Option Expr)
  | raise (body : List Stmt) (r : Raise)
  | handle (body : List Stmt) (f : Nat) (args : Args) (okFirst : Bool) (ok err : Block)

/-- The effect row: absent, or listed with `throws<ArithmeticError>`, `mut`, `io`,
`partial_eq` and `partial_ord` present or not. -/
inductive Row where
  | absent
  | listed (mayThrow mutates : Bool) (io eq ord : Bool := false)
  deriving DecidableEq, Repr

def Row.throws : Row → Bool
  | .absent => false
  | .listed t _ _ _ _ => t

def Row.present : Row → Bool
  | .absent => false
  | .listed _ _ _ _ _ => true

def Row.mutates : Row → Bool
  | .absent => false
  | .listed _ m _ _ _ => m

def Row.io : Row → Bool
  | .absent => false
  | .listed _ _ i _ _ => i

/-- Whether the row declares the comparison effect. An absent row declares none: these
two are never inferred. -/
def Row.compares : Row → Effect → Bool
  | .absent, _ => false
  | .listed _ _ _ e _, .partialEq => e
  | .listed _ _ _ _ o, .partialOrd => o

/-- Whether the row lets the function and what it calls write a field. -/
def Row.permitsMut (r : Row) : Bool := !r.present || r.mutates

/-- Whether the row lets the function and what it calls print. -/
def Row.permitsIo (r : Row) : Bool := !r.present || r.io

structure Sig where
  params : List Ty
  result : Ty
  /-- Whether the row declares `throws<ArithmeticError>`. -/
  throws : Bool := false
  deriving DecidableEq, Repr

structure Function where
  row : Row
  params : List Ty
  result : Ty
  body : Block

/-- A function with no effect row whose body only returns. -/
def Function.fn (params : List Ty) (result : Ty) (body : List Stmt) (returned : Option Expr) :
    Function := ⟨.absent, params, result, .ret body returned⟩

def Function.sig (f : Function) : Sig := ⟨f.params, f.result, f.row.throws⟩

/-! ## Typed programs -/

mutual
  inductive TExpr where
    /-- A literal: an integer, or the pattern of a float. -/
    | int (s : Scalar) (n : Int)
    | bool (b : Bool)
    | slot (i : Nat)
    | neg (s : Scalar) (e : TExpr)
    | binary (op : Op) (s : Scalar) (a b : TExpr)
    | compare (c : Cmp) (s : Scalar) (a b : TExpr)
    | convert (src dst : Scalar) (e : TExpr)
    | call (f : Nat) (args : TArgs)
    | propagate (f : Nat) (args : TArgs)
    /-- The fields in declared order. -/
    | construct (r : Nat) (fields : TArgs)
    | field (r : Nat) (path : List Nat) (e : TExpr)
  inductive TArgs where
    | nil
    | cons (e : TExpr) (rest : TArgs)
end

inductive TStmt where
  | bind (e : TExpr)
  | discard (e : TExpr)
  | write (slot : Nat) (path : List Nat) (e : TExpr)
  | print (e : TExpr)
  | line (l : Line) (e : TExpr)
  | flush

inductive TBlock where
  | ret (body : List TStmt) (e : Option TExpr)
  | raise (body : List TStmt) (r : Raise)
  | handle (body : List TStmt) (f : Nat) (args : TArgs) (ok err : TBlock)

structure TFunction where
  sig : Sig
  row : Row
  body : TBlock

/-! ## The layout of records

A record value is its scalar leaves in declared order at every level. -/

def joinAll {α : Type} : List (Option (List α)) → Option (List α)
  | [] => some []
  | x :: rest => x.bind fun a => (joinAll rest).map fun b => a ++ b

/-- The leaves of a type whose records nest at most `n` deep; `none` for `unit`,
an undeclared record, a deeper nesting and a record that contains itself. -/
def leavesAt (records : List Record) : Nat → Ty → Option (List Scalar)
  | _, .unit => none
  | _, .scalar s => some [s]
  | 0, .record _ => none
  | n + 1, .record r =>
    (records[r]?).bind fun fs => joinAll (fs.map fun f => leavesAt records n f.2)

/-- `MAX_RECORD_NESTING`, `MAX_RECORD_LEAVES` and `source_record::MAX_FIELDS`. -/
def maxNesting : Nat := 8
def maxLeaves : Nat := 256
def maxFields : Nat := 32

def layout (w : World) (ty : Ty) : Option (List Scalar) := leavesAt w.records maxNesting ty

/-- The first leaf and the type of the field `name`; `start` leaves precede `fs`. -/
def fieldAt (w : World) (name : Nat) : Nat → Record → Option (Nat × Ty)
  | _, [] => none
  | start, f :: fs =>
    if f.1 = name then some (start, f.2)
    else (layout w f.2).bind fun l => fieldAt w name (start + l.length) fs

/-- The first leaf and the type of the field at a path below a type. A path
continues only through a record. -/
def locate (w : World) : Ty → List Nat → Option (Nat × Ty)
  | ty, [] => some (0, ty)
  | .record r, name :: rest =>
    (w.records[r]?).bind fun fs => (fieldAt w name 0 fs).bind fun x =>
      (locate w x.2 rest).map fun y => (x.1 + y.1, y.2)
  | _, _ :: _ => none

/-- A field path names at least one field. -/
def fieldPath (w : World) (r : Nat) (path : List Nat) : Option (Nat × Ty) :=
  if path = [] then none else locate w (.record r) path

/-- The formation of the module's records (`check_records`): 1 to 32 fields of
distinct names, a layout, at most 256 leaves, every width known. -/
def recordsOk (w : World) : Bool :=
  (List.range w.records.length).all fun r =>
    match w.records[r]?, layout w (.record r) with
    | some fs, some l =>
      decide (0 < fs.length ∧ fs.length ≤ maxFields ∧ (fs.map (·.1)).Nodup ∧
        l.length ≤ maxLeaves) && l.all fun s => s.known w.target
    | _, _ => false

/-! ## The typing relation -/

/-- What a function's body is typed against: the module's types and signatures,
and whether its own row declares `throws<ArithmeticError>`. -/
structure Scope where
  world : World
  sigs : List Sig
  throws : Bool

mutual
  /-- `HasTy S locals e ty`: `e` has type `ty` when the slots hold `locals`. A
  plain call has a callee that declares no error; `CALL?` has one that does, in a
  function that does. -/
  inductive HasTy (S : Scope) (locals : List Ty) : TExpr → Ty → Prop where
    | int {s n} (hs : s ≠ .bool) (hn : fits S.world.target s n = true) :
        HasTy S locals (.int s n) (.scalar s)
    | bool {b} : HasTy S locals (.bool b) (.scalar .bool)
    | slot {i ty} (h : locals[i]? = some ty) : HasTy S locals (.slot i) ty
    | neg {s e} (hs : numeric S.world.target s = true) (he : HasTy S locals e (.scalar s)) :
        HasTy S locals (.neg s e) (.scalar s)
    | binary {op s a b} (hs : hasOp S.world.target op s = true) (ha : HasTy S locals a (.scalar s))
        (hb : HasTy S locals b (.scalar s)) :
        HasTy S locals (.binary op s a b) (.scalar s)
    | compare {c s a b} (hs : s = .bool → ordering c = false)
        (ha : HasTy S locals a (.scalar s)) (hb : HasTy S locals b (.scalar s)) :
        HasTy S locals (.compare c s a b) (.scalar .bool)
    | convert {src dst e} (hs : numeric S.world.target src = true)
        (hd : numeric S.world.target dst = true)
        (he : HasTy S locals e (.scalar src)) :
        HasTy S locals (.convert src dst e) (.scalar dst)
    | call {f args sig} (hf : S.sigs[f]? = some sig) (hn : sig.throws = false)
        (ha : HasTys S locals args sig.params) :
        HasTy S locals (.call f args) sig.result
    | propagate {f args sig} (hf : S.sigs[f]? = some sig) (hc : sig.throws = true)
        (ho : S.throws = true) (ha : HasTys S locals args sig.params) :
        HasTy S locals (.propagate f args) sig.result
    | construct {r fs args} (hr : S.world.records[r]? = some fs)
        (ha : HasTys S locals args (fs.map (·.2))) :
        HasTy S locals (.construct r args) (.record r)
    | field {r path e start ty} (hp : locate S.world (.record r) path = some (start, ty))
        (he : HasTy S locals e (.record r)) :
        HasTy S locals (.field r path e) ty
  inductive HasTys (S : Scope) (locals : List Ty) : TArgs → List Ty → Prop where
    | nil : HasTys S locals .nil []
    | cons {e rest ty tys} (he : HasTy S locals e ty) (hr : HasTys S locals rest tys) :
        HasTys S locals (.cons e rest) (ty :: tys)
end

/-- `StmtsTyped S before body after`: the statements turn the slots `before`
into `after`. A `let` never binds `unit`, and a write replaces one scalar field
by a value of its type. `print(e);` takes an `i32`, and a line statement any scalar
that has the rendering: `bool` has no `hex`, and a float has no `dec` here. -/
inductive StmtsTyped (S : Scope) : List Ty → List TStmt → List Ty → Prop where
  | nil {locals} : StmtsTyped S locals [] locals
  | bind {locals ty e rest after} (hu : ty ≠ .unit) (he : HasTy S locals e ty)
      (hr : StmtsTyped S (locals ++ [ty]) rest after) :
      StmtsTyped S locals (.bind e :: rest) after
  | discard {locals ty e rest after} (he : HasTy S locals e ty)
      (hr : StmtsTyped S locals rest after) :
      StmtsTyped S locals (.discard e :: rest) after
  | write {locals i r path start s e rest after} (hi : locals[i]? = some (.record r))
      (hp : locate S.world (.record r) path = some (start, .scalar s))
      (he : HasTy S locals e (.scalar s)) (hr : StmtsTyped S locals rest after) :
      StmtsTyped S locals (.write i path e :: rest) after
  | print {locals e rest after} (he : HasTy S locals e (.scalar .i32))
      (hr : StmtsTyped S locals rest after) : StmtsTyped S locals (.print e :: rest) after
  | line {locals l s e rest after} (hl : printable true l.rendering s = true)
      (he : HasTy S locals e (.scalar s)) (hr : StmtsTyped S locals rest after) :
      StmtsTyped S locals (.line l e :: rest) after
  | flush {locals rest after} (hr : StmtsTyped S locals rest after) :
      StmtsTyped S locals (.flush :: rest) after

/-- A block with the slots `locals` and `errors` bound errors, in a function
whose result is `result`. Only a function that declares the error raises one,
and only a call that may raise is matched. -/
inductive BlockTyped (S : Scope) (result : Ty) : List Ty → Nat → TBlock → Prop where
  | unit {locals errors body after} (hb : StmtsTyped S locals body after)
      (h : result = .unit) : BlockTyped S result locals errors (.ret body none)
  | value {locals errors body after e} (hb : StmtsTyped S locals body after)
      (h : HasTy S after e result) : BlockTyped S result locals errors (.ret body (some e))
  | variant {locals errors body after e} (hb : StmtsTyped S locals body after)
      (h : S.throws = true) : BlockTyped S result locals errors (.raise body (.variant e))
  | bound {locals errors body after i} (hb : StmtsTyped S locals body after)
      (h : S.throws = true) (hi : i < errors) :
      BlockTyped S result locals errors (.raise body (.bound i))
  | handle {locals errors body after f args ok err sig} (hb : StmtsTyped S locals body after)
      (hf : S.sigs[f]? = some sig) (hc : sig.throws = true) (hs : sig.result ≠ .unit)
      (ha : HasTys S after args sig.params)
      (hok : BlockTyped S result (after ++ [sig.result]) errors ok)
      (herr : BlockTyped S result after (errors + 1) err) :
      BlockTyped S result locals errors (.handle body f args ok err)

def FunctionTyped (w : World) (sigs : List Sig) (f : TFunction) : Prop :=
  BlockTyped ⟨w, sigs, f.sig.throws⟩ f.sig.result f.sig.params 0 f.body

/-- Every function of the module is typed against the module's signatures. -/
def ProgramTyped (w : World) (tp : List TFunction) : Prop :=
  ∀ (f : Nat) (tf : TFunction), tp[f]? = some tf → FunctionTyped w (tp.map (·.sig)) tf

/-! ## The checker -/

/-- The operand rule of arithmetic: `unit`, `bool` and a record refuse. `none`
inside is a literal-only operand, which takes its type from context. -/
def operand : Option Ty → Option (Option Ty)
  | none => some none
  | some (.scalar s) => if s = .bool then none else some (some (.scalar s))
  | some _ => none

/-- No implicit conversion: two operand types must be equal. -/
def common : Option Ty → Option Ty → Option (Option Ty)
  | none, b => some b
  | a, none => some a
  | some a, some b => if a = b then some (some a) else none

/-- Whether a float literal is among the leaves of a literal-only expression. -/
def Expr.hasFloat : Expr → Bool
  | .float _ => true
  | .neg e => e.hasFloat
  | .binary _ a b => a.hasFloat || b.hasFloat
  | _ => false

/-- The type a literal-only expression takes when its context gives none
(`literal_default`). -/
def Expr.literalType (e : Expr) : Ty := if e.hasFloat then .scalar .f64 else .scalar .i32

/-- The expression's own type; `some none` for a literal-only expression, and `none`
for a refusal. -/
def synth (S : Scope) (locals : List Ty) : Expr → Option (Option Ty)
  | .int _ => some none
  | .float _ => some none
  | .bool _ => some (some (.scalar .bool))
  | .slot i => (locals[i]?).map some
  | .neg e => (synth S locals e).bind operand
  | .binary _ a b =>
    (synth S locals a).bind fun x => (operand x).bind fun x =>
      (synth S locals b).bind fun y => (operand y).bind fun y => common x y
  | .compare _ _ _ => some (some (.scalar .bool))
  | .convert _ dst => some (some (.scalar dst))
  | .call f _ => (S.sigs[f]?).map fun sig => some sig.result
  | .propagate f _ => (S.sigs[f]?).map fun sig => some sig.result
  | .construct r _ => some (some (.record r))
  | .field e path =>
    match synth S locals e with
    | some (some (.record r)) => (fieldPath S.world r path).map fun x => some x.2
    | _ => none

/-- An integer or a float type whose width is known. -/
def numericAt (t : Option Width) : Ty → Option Scalar
  | .scalar s => if numeric t s = true then some s else none
  | _ => none

/-- The type two compared operands share. When both are literals alone, their defaults
`dx` and `dy` must agree. -/
def comparedAt (c : Cmp) (x y : Option Ty) (dx dy : Ty) : Option Scalar :=
  let shared := match x, y with
    | none, none => common (some dx) (some dy)
    | _, _ => common x y
  shared.bind fun ty =>
    match ty with
    | some (.scalar s) => if s = .bool ∧ ordering c = true then none else some s
    | _ => none

/-- A float literal at the context's type, rounded once: at no other type, and not when
it overflows or underflows there. -/
def floatAt (text : List Nat) : Ty → Option (Scalar × Nat)
  | .scalar s =>
    match s.kind with
    | .exact _ => none
    | .float f =>
      (FloatText.readLiteral text).bind fun l =>
        (FloatText.literalBits f l).toOption.map fun b => (s, b)
  | _ => none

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

/-- The values of a construction in declared order, each of the declared type. -/
def inOrder (values : List (Nat × Ty × TExpr)) : Record → Option TArgs
  | [] => some .nil
  | f :: fs =>
    (values.find? fun x => decide (x.1 = f.1 ∧ x.2.1 = f.2)).bind fun x =>
      (inOrder values fs).map fun rest => .cons x.2.2 rest

mutual
  /-- Type `e` at `want`; the second component is its value when every leaf is a
  literal. -/
  def elabExpr (S : Scope) (locals : List Ty) : Expr → Ty → Option (TExpr × Option Int)
    | .int n, want =>
      (numericAt S.world.target want).bind fun s =>
        if s.isFloat = false ∧ fits S.world.target s n = true then some (.int s n, some n) else none
    | .float text, want => (floatAt text want).map fun x => (.int x.1 x.2, some (x.2 : Int))
    | .bool b, want =>
      if want = .scalar .bool then some (.bool b, some (if b then 1 else 0)) else none
    | .slot i, want => if locals[i]? = some want then some (.slot i, none) else none
    | .neg e, want =>
      (numericAt S.world.target want).bind fun s =>
        ((synth S locals e).bind operand).bind fun _ =>
          (elabExpr S locals e want).bind fun x =>
            (folded x.2 fun v => (negate S.world.target s v).toOption).map fun c => (.neg s x.1, c)
    | .binary op a b, want =>
      (numericAt S.world.target want).bind fun s =>
        if hasOp S.world.target op s = true then
          (synth S locals (.binary op a b)).bind fun _ =>
            (elabExpr S locals a want).bind fun x =>
              (elabExpr S locals b want).bind fun y =>
                (folded₂ x.2 y.2 fun v w => (arith S.world.target op s v w).toOption).map fun c =>
                  (.binary op s x.1 y.1, c)
        else none
    | .compare c a b, want =>
      if want = .scalar .bool then
        (synth S locals a).bind fun sa => (synth S locals b).bind fun sb =>
          (comparedAt c sa sb a.literalType b.literalType).bind fun s =>
            (elabExpr S locals a (.scalar s)).bind fun x =>
              (elabExpr S locals b (.scalar s)).bind fun y =>
                some (.compare c s x.1 y.1, (pair x.2 y.2).bind fun v =>
                  (ScalarCallsFloats.compare c s v.1 v.2).map fun r => if r then 1 else 0)
      else none
    -- Literals alone that become a float are typed at that type, so a float literal is
    -- rounded once.
    | .convert e dst, want =>
      if want = .scalar dst then
        (synth S locals e).bind fun se =>
          (numericAt S.world.target
              (se.getD (if dst.isFloat && e.hasFloat then .scalar dst else e.literalType))).bind
            fun src => (numericAt S.world.target (.scalar dst)).bind fun dst =>
              (elabExpr S locals e (.scalar src)).bind fun x =>
                (folded x.2 fun v => (convert S.world.target src dst v).toOption).map fun c =>
                  (.convert src dst x.1, c)
      else none
    -- A call that may raise is propagated or matched, never plain.
    | .call f args, want =>
      match S.sigs[f]? with
      | none => none
      | some sig =>
        if sig.result = want ∧ sig.throws = false then
          (elabArgs S locals args sig.params).map fun xs => (.call f xs, none)
        else none
    | .propagate f args, want =>
      match S.sigs[f]? with
      | none => none
      | some sig =>
        if sig.result = want ∧ sig.throws = true ∧ S.throws = true then
          (elabArgs S locals args sig.params).map fun xs => (.propagate f xs, none)
        else none
    -- Every declared field exactly once, and no other.
    | .construct r fields, want =>
      if want = .record r then
        (S.world.records[r]?).bind fun fs =>
          (elabFields S locals fs fields).bind fun values =>
            if values.length = fs.length then
              (inOrder values fs).map fun xs => (.construct r xs, none)
            else none
      else none
    | .field e path, want =>
      match synth S locals e with
      | some (some (.record r)) =>
        (fieldPath S.world r path).bind fun x =>
          if x.2 = want then
            (elabExpr S locals e (.record r)).map fun y => (.field r path y.1, none)
          else none
      | _ => none
  def elabArgs (S : Scope) (locals : List Ty) : Args → List Ty → Option TArgs
    | .nil, [] => some .nil
    | .cons e rest, ty :: tys =>
      (synth S locals e).bind fun found =>
        if found.getD ty = ty then
          (elabExpr S locals e ty).bind fun x =>
            (elabArgs S locals rest tys).map fun xs => .cons x.1 xs
        else none
    | _, _ => none
  /-- The values as written, each with its field's declared type. -/
  def elabFields (S : Scope) (locals : List Ty) (fs : Record) :
      Fields → Option (List (Nat × Ty × TExpr))
    | .nil => some []
    | .cons name e rest =>
      (fs.find? fun f => decide (f.1 = name)).bind fun f =>
        (synth S locals e).bind fun found =>
          if found.getD f.2 = f.2 then
            (elabExpr S locals e f.2).bind fun x =>
              (elabFields S locals fs rest).map fun xs => (name, f.2, x.1) :: xs
          else none
end

/-- A type the module gives a meaning: `isize`/`usize` need a recorded width, and
a record needs its declaration. -/
def known (w : World) : Ty → Bool
  | .unit => true
  | .scalar s => s.known w.target
  | .record r => (layout w (.record r)).isSome

/-- One statement, and the slots after it. `dec` lets a `dec` line of a float through,
as the compiler does; `check` does not. -/
def elabStmt (S : Scope) (dec : Bool) (locals : List Ty) : Stmt → Option (TStmt × List Ty)
  | .bind annotation e =>
    (synth S locals e).bind fun found =>
      let ty := annotation.getD (found.getD e.literalType)
      if ty ≠ .unit ∧ found.getD ty = ty ∧ known S.world ty = true then
        (elabExpr S locals e ty).map fun x => (.bind x.1, locals ++ [ty])
      else none
  | .discard e =>
    (synth S locals e).bind fun found =>
      (elabExpr S locals e (found.getD e.literalType)).map fun x => (.discard x.1, locals)
  -- One scalar field: a path to a whole record field refuses.
  | .write i path e =>
    match locals[i]? with
    | some (.record r) =>
      match fieldPath S.world r path with
      | some (_, .scalar s) =>
        (synth S locals e).bind fun found =>
          if found.getD (.scalar s) = .scalar s then
            (elabExpr S locals e (.scalar s)).map fun x => (.write i path x.1, locals)
          else none
      | _ => none
    | _ => none
  | .print e =>
    (synth S locals e).bind fun found =>
      if found.getD (.scalar .i32) = .scalar .i32 then
        (elabExpr S locals e (.scalar .i32)).map fun x => (.print x.1, locals)
      else none
  | .line l e =>
    (synth S locals e).bind fun found =>
      match found.getD e.literalType with
      | .scalar s =>
        if printable dec l.rendering s = true then
          (elabExpr S locals e (.scalar s)).map fun x => (.line l x.1, locals)
        else none
      | _ => none
  | .flush => some (.flush, locals)

def elabStmts (S : Scope) (dec : Bool) : List Ty → List Stmt → Option (List TStmt × List Ty)
  | locals, [] => some ([], locals)
  | locals, s :: rest =>
    (elabStmt S dec locals s).bind fun x =>
      (elabStmts S dec x.2 rest).map fun r => (x.1 :: r.1, r.2)

def elabBlock (S : Scope) (dec : Bool) (result : Ty) : Block → List Ty → Nat → Option TBlock
  | .ret body returned, locals, _ =>
    (elabStmts S dec locals body).bind fun b =>
      match returned with
      | none => if result = .unit then some (.ret b.1 none) else none
      | some e =>
        (synth S b.2 e).bind fun found =>
          if found.getD result = result then
            (elabExpr S b.2 e result).map fun x => .ret b.1 (some x.1)
          else none
  | .raise body r, locals, errors =>
    (elabStmts S dec locals body).bind fun b =>
      if S.throws = true then
        match r with
        | .variant e => some (.raise b.1 (.variant e))
        | .bound i => if i < errors then some (.raise b.1 (.bound i)) else none
      else none
  | .handle body f args _ ok err, locals, errors =>
    (elabStmts S dec locals body).bind fun b =>
      match S.sigs[f]? with
      | none => none
      | some sig =>
        if sig.throws = true ∧ sig.result ≠ .unit then
          (elabArgs S b.2 args sig.params).bind fun xs =>
            (elabBlock S dec result ok (b.2 ++ [sig.result]) errors).bind fun x =>
              (elabBlock S dec result err b.2 (errors + 1)).map fun y => .handle b.1 f xs x y
        else none

/-- A parameter is not `unit`, and every type is one the module knows. A function
that may raise returns a value of any of them (`W48-QR-RECORD-THROWS-RESULT`). -/
def signatureOk (w : World) (sig : Sig) : Bool :=
  sig.params.all (fun ty => decide (ty ≠ .unit) && known w ty) && known w sig.result

def elabFunction (dec : Bool) (w : World) (sigs : List Sig) (f : Function) : Option TFunction :=
  if signatureOk w f.sig = true then
    (elabBlock ⟨w, sigs, f.row.throws⟩ dec f.result f.body f.params 0).map fun b => ⟨f.sig, f.row, b⟩
  else none

def elabFunctions (dec : Bool) (w : World) (sigs : List Sig) : List Function → Option (List TFunction)
  | [] => some []
  | f :: rest =>
    (elabFunction dec w sigs f).bind fun x => (elabFunctions dec w sigs rest).map fun xs => x :: xs

/-! What a typed body calls, writes and may raise. -/

mutual
  /-- The functions `e` calls. -/
  def TExpr.calls : TExpr → List Nat
    | .int _ _ => []
    | .bool _ => []
    | .slot _ => []
    | .neg _ e => e.calls
    | .binary _ _ a b => a.calls ++ b.calls
    | .compare _ _ a b => a.calls ++ b.calls
    | .convert _ _ e => e.calls
    | .call f args => f :: args.calls
    | .propagate f args => f :: args.calls
    | .construct _ args => args.calls
    | .field _ _ e => e.calls
  def TArgs.calls : TArgs → List Nat
    | .nil => []
    | .cons e rest => e.calls ++ rest.calls
end

mutual
  /-- The errors the operations of `e` can fault with, its callees' left out. -/
  def TExpr.errors : TExpr → List ArithError
    | .int _ _ => []
    | .bool _ => []
    | .slot _ => []
    | .neg s e => faultsOf .sub s ++ e.errors
    | .binary op s a b => faultsOf op s ++ (a.errors ++ b.errors)
    | .compare _ _ a b => a.errors ++ b.errors
    | .convert _ dst e => conversionFaults dst ++ e.errors
    | .call _ args => args.errors
    | .propagate _ args => args.errors
    | .construct _ args => args.errors
    | .field _ _ e => e.errors
  def TArgs.errors : TArgs → List ArithError
    | .nil => []
    | .cons e rest => e.errors ++ rest.errors
end

mutual
  /-- The effects the float comparisons of `e` need, its callees' left out. -/
  def TExpr.compares : TExpr → List Effect
    | .int _ _ => []
    | .bool _ => []
    | .slot _ => []
    | .neg _ e => e.compares
    | .binary _ _ a b => a.compares ++ b.compares
    | .compare c s a b => (needs c s).toList ++ (a.compares ++ b.compares)
    | .convert _ _ e => e.compares
    | .call _ args => args.compares
    | .propagate _ args => args.compares
    | .construct _ args => args.compares
    | .field _ _ e => e.compares
  def TArgs.compares : TArgs → List Effect
    | .nil => []
    | .cons e rest => e.compares ++ rest.compares
end

/-- The expression a statement evaluates. `flush` has none: `false` stands for it, which
calls nothing and cannot fail. -/
def TStmt.expr : TStmt → TExpr
  | .bind e => e
  | .discard e => e
  | .write _ _ e => e
  | .print e => e
  | .line _ e => e
  | .flush => .bool false

def stmtCalls (body : List TStmt) : List Nat := body.flatMap (·.expr.calls)
def stmtErrors (body : List TStmt) : List ArithError := body.flatMap (·.expr.errors)

def stmtCompares (body : List TStmt) : List Effect := body.flatMap (·.expr.compares)

def TStmt.writes : TStmt → Bool
  | .write _ _ _ => true
  | _ => false

def TStmt.prints : TStmt → Bool
  | .print _ => true
  | .line _ _ => true
  | .flush => true
  | _ => false

def TBlock.calls : TBlock → List Nat
  | .ret body none => stmtCalls body
  | .ret body (some e) => stmtCalls body ++ e.calls
  | .raise body _ => stmtCalls body
  | .handle body f args ok err => stmtCalls body ++ (f :: args.calls ++ (ok.calls ++ err.calls))

/-- The errors of the block's operations and of its `raise ArithmeticError::…`.
A re-raised error is a callee's. -/
def TBlock.errors : TBlock → List ArithError
  | .ret body none => stmtErrors body
  | .ret body (some e) => stmtErrors body ++ e.errors
  | .raise body (.variant e) => e :: stmtErrors body
  | .raise body (.bound _) => stmtErrors body
  | .handle body _ args ok err => stmtErrors body ++ (args.errors ++ (ok.errors ++ err.errors))

def TBlock.compares : TBlock → List Effect
  | .ret body none => stmtCompares body
  | .ret body (some e) => stmtCompares body ++ e.compares
  | .raise body _ => stmtCompares body
  | .handle body _ args ok err =>
    stmtCompares body ++ (args.compares ++ (ok.compares ++ err.compares))

def TBlock.writes : TBlock → Bool
  | .ret body _ => body.any (·.writes)
  | .raise body _ => body.any (·.writes)
  | .handle body _ _ ok err => body.any (·.writes) || (ok.writes || err.writes)

/-- Whether the block has a statement that needs `io`, `flush` included. -/
def TBlock.prints : TBlock → Bool
  | .ret body _ => body.any (·.prints)
  | .raise body _ => body.any (·.prints)
  | .handle body _ _ ok err => body.any (·.prints) || (ok.prints || err.prints)

/-- Every error an operation or a `raise` of the program names. -/
def programErrors (tp : List TFunction) : List ArithError := tp.flatMap (·.body.errors)

def callees (tp : List TFunction) (f : Nat) : List Nat :=
  match tp[f]? with
  | none => []
  | some tf => tf.body.calls

/-- Every call chain from `f`, `f` counted, has at most `n` functions. False for
a function that reaches a cycle, whatever `n` is. -/
def depthOk (tp : List TFunction) : Nat → Nat → Bool
  | 0, _ => false
  | n + 1, f =>
    match tp[f]? with
    | none => false
    | some tf => tf.body.calls.all (depthOk tp n)

/-! The `mut`, `io` and comparison rows. -/

/-- `seen` and what it calls, repeated until nothing is new or `n` rounds ran. -/
def spread (tp : List TFunction) : Nat → List Nat → List Nat
  | 0, seen => seen
  | n + 1, seen =>
    let next := ((seen.flatMap (callees tp)).filter fun f => !seen.contains f).eraseDups
    if next = [] then seen else spread tp n (seen ++ next)

/-- The functions `f` reaches, itself included. -/
def reached (tp : List TFunction) (f : Nat) : List Nat := spread tp tp.length [f]

/-- `f`'s own body has the effect that `own` finds in a body. -/
def holder (tp : List TFunction) (own : TBlock → Bool) (f : Nat) : Bool :=
  match tp[f]? with
  | none => false
  | some tf => own tf.body

/-- `f` has the effect or reaches a function that does. -/
def derives (tp : List TFunction) (own : TBlock → Bool) (f : Nat) : Bool :=
  (reached tp f).any (holder tp own)

/-- The derived effect is closed under every call, as the Rust `effects_closed`
checks again, and every row `permits` it. -/
def rowsOk (own : TBlock → Bool) (permits : Row → Bool) (tp : List TFunction) : Bool :=
  !(tp.any fun tf => own tf.body) ||
    (List.range tp.length).all fun f =>
      match tp[f]? with
      | none => true
      | some tf =>
        (!own tf.body || derives tp own f) &&
          (ScalarCallRecursion.closedCheck (derives tp own) (tf.body.calls.map fun g => (f, g)) &&
            (permits tf.row || !derives tp own f))

def mutOk : List TFunction → Bool := rowsOk TBlock.writes Row.permitsMut
def ioOk : List TFunction → Bool := rowsOk TBlock.prints Row.permitsIo

/-- `mutOk` admits a row exactly when the Rust `mut_row_admitted` does. -/
theorem permitsMut_admitted (r : Row) (derived : Bool) :
    (r.permitsMut || !derived) =
      ScalarCallsFieldWrite.mutRowAdmitted r.present r.mutates derived := by
  simp [Row.permitsMut, ScalarCallsFieldWrite.mutRowAdmitted]

/-- A body has a float comparison that needs the effect. -/
def TBlock.uses (e : Effect) (b : TBlock) : Bool := b.compares.contains e

/-- Each function declares both comparison effects of its own body and of everything it
calls; a row that is absent declares none. -/
def cmpOk (tp : List TFunction) : Bool :=
  [Effect.partialEq, .partialOrd].all fun e => rowsOk (TBlock.uses e) (·.compares e) tp

/-! `print(EXPR);` is the form of modules that use `i32` alone: a module that uses
anything newer prints by line statements. -/

mutual
  /-- `e` has a part of another type than `i32`, or one of the newer forms. A slot of
  another type was bound by one. -/
  def TExpr.widened : TExpr → Bool
    | .int s _ => decide (s ≠ .i32)
    | .bool _ => true
    | .slot _ => false
    | .neg _ e => e.widened
    | .binary _ _ a b => a.widened || b.widened
    | .compare _ _ _ _ => true
    | .convert _ _ _ => true
    | .call _ args => args.widened
    | .propagate _ _ => true
    | .construct _ _ => true
    | .field _ _ _ => true
  def TArgs.widened : TArgs → Bool
    | .nil => false
    | .cons e rest => e.widened || rest.widened
end

def TStmt.widened : TStmt → Bool
  | .bind e => e.widened
  | .discard e => e.widened
  | .print e => e.widened
  | _ => true

def TBlock.widened : TBlock → Bool
  | .ret body none => body.any (·.widened)
  | .ret body (some e) => body.any (·.widened) || e.widened
  | _ => true

def TFunction.widened (f : TFunction) : Bool :=
  (f.sig.throws || (f.sig.result :: f.sig.params).any fun ty =>
    decide (ty ≠ .unit ∧ ty ≠ .scalar .i32)) ||
      (f.row.compares .partialEq || f.row.compares .partialOrd) || f.body.widened

def TStmt.number : TStmt → Bool
  | .print _ => true
  | _ => false

def TBlock.numbers : TBlock → Bool
  | .ret body _ => body.any (·.number)
  | .raise body _ => body.any (·.number)
  | .handle body _ _ ok err => body.any (·.number) || (ok.numbers || err.numbers)

/-- No module has both `print(EXPR);` and something newer. -/
def printOk (tp : List TFunction) : Bool :=
  !(tp.any (·.body.numbers)) || !(tp.any (·.widened))

/-! The call graph. -/

/-- Some call chain from `f` has more functions than the module, so it repeats
one: `f` reaches a cycle. -/
def recurs (tp : List TFunction) (f : Nat) : Bool := !depthOk tp tp.length f

/-- The functions of `f`'s cycles, `f` itself included. -/
def component (tp : List TFunction) (f : Nat) : List Nat :=
  (reached tp f).filter fun g => (reached tp g).contains f

/-- Every call chain from `f` passes through at most `n` components. -/
def condensed (tp : List TFunction) : Nat → Nat → Bool
  | 0, _ => false
  | n + 1, f =>
    let inside := component tp f
    (inside.flatMap (callees tp)).all fun g => inside.contains g || condensed tp n g

/-- The bound on call chains (`MAX_DEPTH`). A cycle counts once here; how deep it
runs is for `QCore.ScalarCallsAdmission`. -/
def chainOk (tp : List TFunction) (f : Nat) : Bool :=
  if recurs tp f then condensed tp ScalarCallRecursion.maxDepth f
  else depthOk tp ScalarCallRecursion.maxDepth f

/-- The most functions of one module (`MAX_FUNCTIONS`). -/
def maxFunctions : Nat := 256

/-- The checker, with or without the `dec` line of a float. -/
def checkWith (dec : Bool) (w : World) (p : List Function) : Option (List TFunction) :=
  if p.length = 0 ∨ maxFunctions < p.length ∨ recordsOk w = false then none
  else
    (elabFunctions dec w (p.map Function.sig) p).bind fun tp =>
      if (List.range tp.length).all (chainOk tp) = true ∧
          mutOk tp = true ∧ ioOk tp = true ∧ cmpOk tp = true ∧ printOk tp = true then some tp
      else none

/-- The checker of the fragment. `some` is acceptance, with the typed program. -/
def check : World → List Function → Option (List TFunction) := checkWith true

/-! ## The evaluator -/

/-- A value with its type; a record is its leaves. The Rust evaluator carries
the bare numbers. -/
inductive Value where
  | unit
  | scalar (s : Scalar) (n : Int)
  | record (r : Nat) (leaves : List Int)
  deriving DecidableEq, Repr

def fitsAll (t : Option Width) : List Int → List Scalar → Bool
  | [], [] => true
  | n :: ns, s :: ss => fits t s n && fitsAll t ns ss
  | _, _ => false

def Value.is (w : World) : Value → Ty → Bool
  | .unit, .unit => true
  | .scalar s n, .scalar s' => decide (s = s') && fits w.target s n
  | .record r ns, .record r' =>
    decide (r = r') &&
      match layout w (.record r) with
      | some l => fitsAll w.target ns l
      | none => false
  | _, _ => false

/-- The values are of the types, position by position, and as many. -/
def valuesAre (w : World) : List Value → List Ty → Bool
  | [], [] => true
  | v :: vs, ty :: tys => v.is w ty && valuesAre w vs tys
  | _, _ => false

/-- What is left of the run's step and call bounds, `none` being unbounded, the
functions the run has invoked, the latest first, and the lines it has written. -/
structure Fuel where
  steps : Option Nat
  calls : Option Nat
  invoked : List Nat := []
  output : List Event := []
  deriving DecidableEq, Repr

def Fuel.unlimited : Fuel := {steps := none, calls := none}

def Fuel.write (fuel : Fuel) (line : Event) : Fuel :=
  { fuel with output := fuel.output ++ [line] }

/-- No bound is set. -/
def Fuel.Free (fuel : Fuel) : Prop := fuel.steps = none ∧ fuel.calls = none

/-- Why a run ends without a value. `fault` is an operation's error in a
function that declares none: it ends the whole run. `raised` is an error on its
way to a caller. `stuck` is a state no rule covers: an operand of another type,
an unbound slot, an unknown callee, a wrong argument list, arithmetic at a type
that has none, an unhandled or undeclared error, a write, a line or a float comparison
no row permits. -/
inductive Stop where
  | fault (e : ArithError)
  | raised (e : ArithError) (rest : Fuel)
  | steps
  | calls
  | depth
  | stuck
  deriving DecidableEq, Repr

abbrev Run (α : Type) := Except Stop (α × Fuel)

def andThen {α β : Type} (r : Run α) (k : α → Fuel → Run β) : Run β :=
  match r with
  | .ok (a, fuel) => k a fuel
  | .error stop => .error stop

def Fuel.step (fuel : Fuel) : Run Unit :=
  match fuel.steps with
  | none => .ok ((), fuel)
  | some n => if n = 0 then .error .steps else .ok ((), { fuel with steps := some (n - 1) })

def Fuel.call (f : Nat) (fuel : Fuel) : Run Unit :=
  match fuel.calls with
  | none => .ok ((), { fuel with invoked := f :: fuel.invoked })
  | some n =>
    if n = 0 then .error .calls
    else .ok ((), { fuel with calls := some (n - 1), invoked := f :: fuel.invoked })

/-- The number of a value of type `s`, or `stuck`. -/
def number (s : Scalar) (v : Value) (fuel : Fuel) : Run Int :=
  match v with
  | .scalar s' n => if s' = s then .ok (n, fuel) else .error .stuck
  | _ => .error .stuck

/-- An operation's result. Its error is raised in a function that declares one,
and ends the run elsewhere. -/
def settle (mayThrow : Bool) (s : Scalar) (r : Except ArithError Int) (fuel : Fuel) : Run Value :=
  match r with
  | .ok n => .ok (.scalar s n, fuel)
  | .error e => if mayThrow then .error (.raised e fuel) else .error (.fault e)

/-- An error that leaves `r` where nothing may raise is `stuck`: a plain call
does not handle one, and a function that declares none lets none out. -/
def confined (mayThrow : Bool) (r : Run Value) : Run Value :=
  match r with
  | .error (.raised e rest) => if mayThrow then .error (.raised e rest) else .error .stuck
  | r => r

def Value.leaves : Value → Option (List Int)
  | .unit => none
  | .scalar _ n => some [n]
  | .record _ ns => some ns

/-- The part of a record's leaves that is a field of type `ty`. -/
def extract (w : World) (ns : List Int) (start : Nat) : Ty → Option Value
  | .unit => none
  | .scalar s => (ns[start]?).map (Value.scalar s)
  | .record r =>
    (layout w (.record r)).bind fun l =>
      if start + l.length ≤ ns.length then some (.record r ((ns.drop start).take l.length))
      else none

/-- The effects a function's row and its callers' rows all permit. -/
structure Permit where
  write : Bool
  io : Bool
  compare : Effect → Bool

/-- Where a body runs: its module, whether its row declares the error, the effects
permitted there, and the meaning of a direct call. -/
structure Host where
  world : World
  throws : Bool
  may : Permit
  call : Nat → List Value → Fuel → Run Value

mutual
  /-- Operands and arguments run left to right, a construction's in declared
  order, and every expression costs one step before its operands run. -/
  def eval (H : Host) (frame : List Value) : TExpr → Fuel → Run Value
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
        andThen (eval H frame e fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          if numeric H.world.target s then
            settle H.throws s (negate H.world.target s x) fuel
          else .error .stuck
    | .binary op s a b, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval H frame a fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          andThen (eval H frame b fuel) fun w fuel => andThen (number s w fuel) fun y fuel =>
            if hasOp H.world.target op s then
              settle H.throws s (arith H.world.target op s x y) fuel
            else .error .stuck
    | .compare c s a b, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval H frame a fuel) fun v fuel => andThen (number s v fuel) fun x fuel =>
          andThen (eval H frame b fuel) fun w fuel => andThen (number s w fuel) fun y fuel =>
            if (needs c s).all H.may.compare then
              match ScalarCallsFloats.compare c s x y with
              | some r => .ok (.scalar .bool (if r then 1 else 0), fuel)
              | none => .error .stuck
            else .error .stuck
    | .convert src dst e, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval H frame e fuel) fun v fuel => andThen (number src v fuel) fun x fuel =>
          if numeric H.world.target src && numeric H.world.target dst then
            settle H.throws dst (convert H.world.target src dst x) fuel
          else .error .stuck
    | .call f args, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (evalArgs H frame args fuel) fun vs fuel => confined false (H.call f vs fuel)
    | .propagate f args, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (evalArgs H frame args fuel) fun vs fuel => H.call f vs fuel
    | .construct r args, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (evalArgs H frame args fuel) fun vs fuel =>
          match H.world.records[r]?, joinAll (vs.map Value.leaves) with
          | some fs, some ns =>
            if valuesAre H.world vs (fs.map (·.2)) then .ok (.record r ns, fuel)
            else .error .stuck
          | _, _ => .error .stuck
    | .field r path e, fuel =>
      andThen fuel.step fun _ fuel =>
        andThen (eval H frame e fuel) fun v fuel =>
          match v, locate H.world (.record r) path with
          | .record r' ns, some (start, ty) =>
            if r' = r then
              match extract H.world ns start ty with
              | some v => .ok (v, fuel)
              | none => .error .stuck
            else .error .stuck
          | _, _ => .error .stuck
  def evalArgs (H : Host) (frame : List Value) : TArgs → Fuel → Run (List Value)
    | .nil, fuel => .ok ([], fuel)
    | .cons e rest, fuel =>
      andThen (eval H frame e fuel) fun v fuel =>
        andThen (evalArgs H frame rest fuel) fun vs fuel => .ok (v :: vs, fuel)
end

/-- The frame with the number `n` at the scalar field `path` of the record in
slot `i` (`QCore.ScalarCallsFieldWrite.writeLeaf`). -/
def writeField (w : World) (frame : List Value) (i : Nat) (path : List Nat) (v : Value) :
    Option (List Value) :=
  match frame[i]? with
  | some (.record r ns) =>
    match locate w (.record r) path, v with
    | some (start, .scalar s), .scalar s' n =>
      if s' = s ∧ start < ns.length then
        some (frame.set i (.record r (ScalarCallsFieldWrite.writeLeaf ns start n)))
      else none
    | _, _ => none
  | _ => none

/-- The line `l` writes for a value: none for a value without that rendering. -/
def lineOf (t : Option Width) (l : Line) : Value → Option Event
  | .scalar s n => (render t l.rendering s n).map (.text l.level)
  | _ => none

/-- One statement, and the frame after it. A `let` appends its value; a `unit`
value cannot be bound. -/
def runStmt (H : Host) (frame : List Value) : TStmt → Fuel → Run (List Value)
  | .bind e, fuel =>
    andThen (eval H frame e fuel) fun v fuel =>
      if v = .unit then .error .stuck else .ok (frame ++ [v], fuel)
  | .discard e, fuel => andThen (eval H frame e fuel) fun _ fuel => .ok (frame, fuel)
  | .write i path e, fuel =>
    andThen (eval H frame e fuel) fun v fuel =>
      if H.may.write then
        match writeField H.world frame i path v with
        | some frame => .ok (frame, fuel)
        | none => .error .stuck
      else .error .stuck
  | .print e, fuel =>
    andThen (eval H frame e fuel) fun v fuel => andThen (number .i32 v fuel) fun n fuel =>
      if H.may.io then .ok (frame, fuel.write (.number n)) else .error .stuck
  | .line l e, fuel =>
    andThen (eval H frame e fuel) fun v fuel =>
      if H.may.io then
        match lineOf H.world.target l v with
        | some line => .ok (frame, fuel.write line)
        | none => .error .stuck
      else .error .stuck
  | .flush, fuel => if H.may.io then .ok (frame, fuel) else .error .stuck

def runStmts (H : Host) : List Value → List TStmt → Fuel → Run (List Value)
  | frame, [], fuel => .ok (frame, fuel)
  | frame, s :: rest, fuel =>
    andThen (runStmt H frame s fuel) fun frame fuel => runStmts H frame rest fuel

/-- A block. A `match` runs the arm its call's outcome names, with the value or
the error bound; an error raised by an argument is not the call's. -/
def runBlock (H : Host) : TBlock → List Value → List ArithError → Fuel → Run Value
  | .ret body e, frame, _, fuel =>
    andThen (runStmts H frame body fuel) fun frame fuel =>
      match e with
      | none => .ok (.unit, fuel)
      | some e => eval H frame e fuel
  | .raise body r, frame, errors, fuel =>
    andThen (runStmts H frame body fuel) fun _ fuel =>
      match r with
      | .variant e => .error (.raised e fuel)
      | .bound i =>
        match errors[i]? with
        | some e => .error (.raised e fuel)
        | none => .error .stuck
  | .handle body f args ok err, frame, errors, fuel =>
    andThen (runStmts H frame body fuel) fun frame fuel =>
      andThen (evalArgs H frame args fuel) fun vs fuel =>
        match H.call f vs fuel with
        | .ok (.unit, _) => .error .stuck
        | .ok (v, fuel) => runBlock H ok (frame ++ [v]) errors fuel
        | .error (.raised e fuel) => runBlock H err frame (errors ++ [e]) fuel
        | .error stop => .error stop

/-- What is still permitted in a function with the row `r`. -/
def Permit.under (p : Permit) (r : Row) : Permit :=
  ⟨p.write && r.permitsMut, p.io && r.permitsIo, fun e => p.compare e && r.compares e⟩

def Permit.all : Permit := ⟨true, true, fun _ => true⟩

/-- One invocation, with at most `d` nested frames, this one counted. `may` is
what every caller's row permits. -/
def invoke (w : World) (tp : List TFunction) :
    Nat → Permit → Nat → List Value → Fuel → Run Value
  | 0, _, _, _, _ => .error .depth
  | d + 1, may, f, args, fuel =>
    andThen (fuel.call f) fun _ fuel =>
      match tp[f]? with
      | none => .error .stuck
      | some tf =>
        if valuesAre w args tf.sig.params then
          confined tf.sig.throws
            (runBlock ⟨w, tf.sig.throws, may.under tf.row, invoke w tp d (may.under tf.row)⟩
              tf.body args [] fuel)
        else .error .stuck

/-- The most expressions one run evaluates (`MAX_STEPS`). -/
def maxSteps : Nat := 100000

def Fuel.route : Fuel := ⟨some maxSteps, some ScalarCallRecursion.maxCalls, [], []⟩

/-- The frames the route's evaluator admits: it refuses an invocation nested
deeper than `maxDepth`, and the entry is at depth 0. -/
def frames : Nat := ScalarCallRecursion.maxDepth + 1

/-- A call from outside the module. -/
def run (w : World) (tp : List TFunction) (f : Nat) (args : List Value) (fuel : Fuel) : Run Value :=
  invoke w tp frames .all f args fuel

/-! ## Soundness of the operations -/

/-- What a run may be: a value satisfying `P`; a fault, or in a function that
declares it a raised error, that satisfies `E`; or a bound. `stuck` is excluded.
The nesting bound is dealt with apart, in `NoDepth`. -/
def Sound {α : Type} (E : ArithError → Prop) (mayThrow : Bool) (fuel : Fuel) (P : α → Prop) :
    Run α → Prop
  | .ok (a, rest) => P a ∧ (fuel.Free → rest.Free)
  | .error (.fault e) => E e
  | .error (.raised e rest) => mayThrow = true ∧ E e ∧ (fuel.Free → rest.Free)
  | .error .steps => ¬ fuel.Free
  | .error .calls => ¬ fuel.Free
  | .error .depth => True
  | .error .stuck => False

theorem Sound.andThen {α β : Type} {E : ArithError → Prop} {throws : Bool} {fuel : Fuel}
    {P : α → Prop} {Q : β → Prop} {r : Run α} {k : α → Fuel → Run β}
    (hr : Sound E throws fuel P r)
    (hk : ∀ a rest, P a → Sound E throws rest Q (k a rest)) :
    Sound E throws fuel Q (andThen r k) := by
  match r, hr with
  | .ok (a, rest), ⟨ha, hrest⟩ =>
    have h := hk a rest ha
    simp only [ScalarCallsTyping.andThen]
    revert h
    match k a rest with
    | .ok (b, last) => exact fun h => ⟨h.1, fun hf => h.2 (hrest hf)⟩
    | .error (.fault _) => exact fun h => h
    | .error (.raised _ _) => exact fun h => ⟨h.1, h.2.1, fun hf => h.2.2 (hrest hf)⟩
    | .error .steps => exact fun h hf => h (hrest hf)
    | .error .calls => exact fun h hf => h (hrest hf)
    | .error .depth => exact fun h => h
    | .error .stuck => exact fun h => h
  | .error (.fault _), h => exact h
  | .error (.raised _ _), h => exact h
  | .error .steps, h => exact h
  | .error .calls, h => exact h
  | .error .depth, _ => trivial

/-- A run that goes on after a part of the fuel was spent. -/
theorem Sound.after {α : Type} {E : ArithError → Prop} {throws : Bool} {fuel rest : Fuel}
    {P : α → Prop} {r : Run α} (hrest : fuel.Free → rest.Free) (h : Sound E throws rest P r) :
    Sound E throws fuel P r := by
  match r, h with
  | .ok _, h => exact ⟨h.1, fun hf => h.2 (hrest hf)⟩
  | .error (.fault _), h => exact h
  | .error (.raised _ _), h => exact ⟨h.1, h.2.1, fun hf => h.2.2 (hrest hf)⟩
  | .error .steps, h => exact fun hf => h (hrest hf)
  | .error .calls, h => exact fun hf => h (hrest hf)
  | .error .depth, _ => trivial

theorem sound_ok {α : Type} {E : ArithError → Prop} {throws : Bool} {fuel : Fuel} {P : α → Prop}
    {a : α} (h : P a) : Sound E throws fuel P (.ok (a, fuel)) := ⟨h, id⟩

theorem step_sound {E : ArithError → Prop} {throws : Bool} (fuel : Fuel) :
    Sound E throws fuel (fun _ => True) fuel.step := by
  unfold Fuel.step
  split
  · exact sound_ok trivial
  · rename_i n hn
    have hf : ¬ fuel.Free := by intro h; simp [h.1] at hn
    split
    · exact hf
    · exact ⟨trivial, fun h => absurd h hf⟩

theorem call_sound {E : ArithError → Prop} {throws : Bool} (f : Nat) (fuel : Fuel) :
    Sound E throws fuel (fun _ => True) (fuel.call f) := by
  unfold Fuel.call
  split
  · exact ⟨trivial, id⟩
  · rename_i n hn
    have hf : ¬ fuel.Free := by intro h; simp [h.2] at hn
    split
    · exact hf
    · exact ⟨trivial, fun h => absurd h hf⟩

theorem number_sound {E : ArithError → Prop} {throws : Bool} {w : World} {s : Scalar} {v : Value}
    (fuel : Fuel) (h : v.is w (.scalar s) = true) :
    Sound E throws fuel (fun n => fits w.target s n = true) (number s v fuel) := by
  cases v with
  | unit => simp [Value.is] at h
  | record _ _ => simp [Value.is] at h
  | scalar s' n =>
    simp only [Value.is, Bool.and_eq_true, decide_eq_true_eq] at h
    obtain ⟨rfl, hn⟩ := h
    simp only [number, ↓reduceIte]
    exact sound_ok hn

theorem settle_sound {E : ArithError → Prop} {throws : Bool} {w : World} {s : Scalar}
    {r : Except ArithError Int} (fuel : Fuel) (h : ∀ n, r = .ok n → fits w.target s n = true)
    (he : ∀ e, r = .error e → E e) :
    Sound E throws fuel (fun v => v.is w (.scalar s) = true) (settle throws s r fuel) := by
  cases r with
  | error e =>
    cases throws
    · exact he e rfl
    · exact ⟨rfl, he e rfl, id⟩
  | ok n => exact sound_ok (by simp [Value.is, h n rfl])

/-- A call whose callee declares no error raises none. -/
theorem confined_sound {E : ArithError → Prop} {throws inner : Bool} {fuel : Fuel}
    {P : Value → Prop} {r : Run Value} (h : Sound E inner fuel P r) (hi : inner = false) :
    Sound E throws fuel P (confined inner r) := by
  subst hi
  match r, h with
  | .ok _, h => exact h
  | .error (.fault _), h => exact h
  | .error (.raised _ _), h => exact absurd h.1 (by simp)
  | .error .steps, h => exact h
  | .error .calls, h => exact h
  | .error .depth, _ => trivial

/-- Nothing is lost where the error may leave. -/
theorem confined_self {E : ArithError → Prop} {throws : Bool} {fuel : Fuel} {P : Value → Prop}
    {r : Run Value} (h : Sound E throws fuel P r) : Sound E throws fuel P (confined throws r) := by
  cases throws with
  | false => exact confined_sound h rfl
  | true =>
    match r, h with
    | .ok _, h => exact h
    | .error (.fault _), h => exact h
    | .error (.raised _ _), h => exact h
    | .error .steps, h => exact h
    | .error .calls, h => exact h
    | .error .depth, _ => trivial

theorem bool_is_bool (w : World) (b : Bool) :
    (Value.scalar .bool (if b then 1 else 0)).is w (.scalar .bool) = true := by
  cases b <;>
    simp [Value.is, fits, ScalarCallsFloats.Scalar.kind, ScalarTypes.fits, ScalarTypes.Ty.range]

/-- **A fault names what happened.** For operands of an integer type, an
arithmetic error is a zero divisor, an exact result outside the type, or the one
signed remainder `MIN % -1`. -/
theorem arithmetic_fault_is_genuine {t : Option Width} {op : Op} {s : ScalarTypes.Ty}
    {a b : Int} {e : ArithError} (hs : s ≠ .bool ∧ (s.range t).isSome = true)
    (ha : ScalarTypes.fits t s a = true) (hb : ScalarTypes.fits t s b = true)
    (h : checkedE t op s a b = .error e) :
    (e = .divisionByZero ∧ (op = .div ∨ op = .rem) ∧ b = 0) ∨
      (e = .overflow ∧ (ScalarTypes.fits t s (ScalarTypes.exact op a b) = false ∨
        ((op = .div ∨ op = .rem) ∧ s.signed = true ∧ b = -1 ∧
          ∃ hi, s.range t = some (a, hi)))) := by
  have hc : ScalarTypes.checked t op s a b = none := ScalarTypedErrors.checkedE_raises_iff.mp ⟨e, h⟩
  have he := ScalarTypedErrors.checkedE_raises_classified h
  obtain ⟨hbool, hr⟩ := hs
  obtain ⟨⟨lo, hi⟩, hr⟩ := Option.isSome_iff_exists.mp hr
  simp only [ScalarTypes.checked, hbool, ↓reduceIte, hr, ha, hb, and_self] at hc
  have out : ∀ r, ScalarTypes.raw s.signed lo op a b = some r → ScalarTypes.fits t s r = false := by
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

/-! ## The layout of record values -/

theorem joinAll_mono {α β : Type} {g h : β → Option (List α)} :
    ∀ (fs : List β) (l : List α), (∀ f ∈ fs, ∀ l, g f = some l → h f = some l) →
      joinAll (fs.map g) = some l → joinAll (fs.map h) = some l
  | [], _, _, hl => hl
  | f :: fs, l, hgh, hl => by
    simp only [List.map_cons, joinAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hl ⊢
    obtain ⟨a, ha, b, hb, rfl⟩ := hl
    exact ⟨a, hgh f (by simp) a ha, b, joinAll_mono fs b (fun f hf => hgh f (by simp [hf])) hb, rfl⟩

theorem leavesAt_mono {records : List Record} :
    ∀ (n : Nat) (ty : Ty) (l : List Scalar), leavesAt records n ty = some l →
      leavesAt records (n + 1) ty = some l
  | _, .unit, _, h => by simp [leavesAt] at h
  | _, .scalar _, _, h => by simpa [leavesAt] using h
  | 0, .record _, _, h => by simp [leavesAt] at h
  | n + 1, .record r, l, h => by
    rw [leavesAt] at h ⊢
    simp only [Option.bind_eq_some_iff] at h ⊢
    obtain ⟨fs, hfs, h⟩ := h
    exact ⟨fs, hfs, joinAll_mono fs l (fun f _ l hl => leavesAt_mono n f.2 l hl) h⟩

/-- The leaves of a list of fields. -/
def fieldLeaves (w : World) (fs : Record) : Option (List Scalar) :=
  joinAll (fs.map fun f => layout w f.2)

/-- A record's leaves are its fields' leaves, one field after the other. -/
theorem record_layout {w : World} {r : Nat} {l : List Scalar}
    (h : layout w (.record r) = some l) :
    ∃ fs, w.records[r]? = some fs ∧ fieldLeaves w fs = some l := by
  simp only [layout, maxNesting, leavesAt, Option.bind_eq_some_iff] at h
  obtain ⟨fs, hfs, h⟩ := h
  exact ⟨fs, hfs, joinAll_mono fs l (fun f _ l hl => leavesAt_mono 7 f.2 l hl) h⟩

theorem fieldAt_spec {w : World} {name : Nat} : ∀ (fs : Record) (base start : Nat) (ty : Ty)
    (l : List Scalar), fieldAt w name base fs = some (start, ty) → fieldLeaves w fs = some l →
      ∃ before inner after, l = before ++ (inner ++ after) ∧ start = base + before.length ∧
        layout w ty = some inner
  | [], _, _, _, _, h, _ => by simp [fieldAt] at h
  | f :: fs, base, start, ty, l, h, hl => by
    simp only [fieldLeaves, List.map_cons, joinAll, Option.bind_eq_some_iff,
      Option.map_eq_some_iff] at hl
    obtain ⟨a, ha, b, hb, rfl⟩ := hl
    simp only [fieldAt] at h
    split at h
    · cases h
      exact ⟨[], a, b, by simp, by simp, ha⟩
    · simp only [ha, Option.bind_some] at h
      obtain ⟨before, inner, after, rfl, hs, hi⟩ := fieldAt_spec fs _ start ty b h hb
      exact ⟨a ++ before, inner, after, by simp, by simp [hs]; omega, hi⟩

/-- The leaves of the field at a path lie in the record's leaves at the offset
`locate` gives. -/
theorem locate_spec {w : World} : ∀ (path : List Nat) (whole ty : Ty) (start : Nat)
    (l : List Scalar), locate w whole path = some (start, ty) → layout w whole = some l →
      ∃ before inner after, l = before ++ (inner ++ after) ∧ start = before.length ∧
        layout w ty = some inner
  | [], whole, ty, start, l, h, hl => by
    simp only [locate, Option.some.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    exact ⟨[], l, [], by simp, rfl, hl⟩
  | _ :: _, .unit, _, _, _, h, _ => by simp [locate] at h
  | _ :: _, .scalar _, _, _, _, h, _ => by simp [locate] at h
  | name :: rest, .record r, ty, start, l, h, hl => by
    simp only [locate, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨fs, hfs, ⟨at1, ty1⟩, h1, ⟨at2, ty2⟩, h2, h⟩ := h
    simp only [Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    obtain ⟨fs', hfs', hleaves⟩ := record_layout hl
    rw [hfs] at hfs'
    cases hfs'
    obtain ⟨b1, i1, a1, rfl, hs1, hi1⟩ := fieldAt_spec fs 0 at1 ty1 l h1 hleaves
    obtain ⟨b2, i2, a2, rfl, hs2, hi2⟩ := locate_spec rest ty1 ty2 at2 i1 h2 hi1
    exact ⟨b1 ++ b2, i2, a2 ++ a1, by simp, by simp [hs1, hs2], hi2⟩

theorem fitsAll_length {t : Option Width} : ∀ {ns : List Int} {l : List Scalar},
    fitsAll t ns l = true → ns.length = l.length
  | [], [], _ => rfl
  | [], _ :: _, h => by simp [fitsAll] at h
  | _ :: _, [], h => by simp [fitsAll] at h
  | _ :: ns, _ :: l, h => by
    simp only [fitsAll, Bool.and_eq_true] at h
    simp [fitsAll_length h.2]

theorem fitsAll_append {t : Option Width} : ∀ {xs ys : List Int} {a b : List Scalar},
    fitsAll t xs a = true → fitsAll t ys b = true → fitsAll t (xs ++ ys) (a ++ b) = true
  | [], _, [], _, _, hb => hb
  | [], _, _ :: _, _, ha, _ => by simp [fitsAll] at ha
  | _ :: _, _, [], _, ha, _ => by simp [fitsAll] at ha
  | _ :: xs, _, _ :: a, _, ha, hb => by
    simp only [fitsAll, Bool.and_eq_true, List.cons_append] at ha ⊢
    exact ⟨ha.1, fitsAll_append ha.2 hb⟩

theorem fitsAll_split {t : Option Width} : ∀ (a : List Scalar) {ns : List Int} {b : List Scalar},
    fitsAll t ns (a ++ b) = true →
      fitsAll t (ns.take a.length) a = true ∧ fitsAll t (ns.drop a.length) b = true
  | [], ns, b, h => by simpa [fitsAll] using h
  | s :: a, [], b, h => by simp [fitsAll] at h
  | s :: a, n :: ns, b, h => by
    simp only [List.cons_append, fitsAll, Bool.and_eq_true] at h
    simpa [fitsAll, h.1] using fitsAll_split a h.2

theorem fitsAll_get {t : Option Width} : ∀ {ns : List Int} {l : List Scalar} {i : Nat} {s : Scalar},
    fitsAll t ns l = true → l[i]? = some s → ∃ n, ns[i]? = some n ∧ fits t s n = true
  | [], [], _, _, _, hi => by simp at hi
  | [], _ :: _, _, _, h, _ => by simp [fitsAll] at h
  | _ :: _, [], _, _, h, _ => by simp [fitsAll] at h
  | n :: _, _ :: _, 0, _, h, hi => by
    simp only [fitsAll, Bool.and_eq_true] at h
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
    exact ⟨n, by simp, hi ▸ h.1⟩
  | _ :: _, _ :: _, i + 1, _, h, hi => by
    simp only [fitsAll, Bool.and_eq_true] at h
    simpa using fitsAll_get h.2 (by simpa using hi)

theorem fitsAll_set {t : Option Width} : ∀ {ns : List Int} {l : List Scalar} {i : Nat} {s : Scalar}
    {n : Int}, fitsAll t ns l = true → l[i]? = some s → fits t s n = true →
      fitsAll t (ns.set i n) l = true
  | [], [], _, _, _, _, hi, _ => by simp at hi
  | [], _ :: _, _, _, _, h, _, _ => by simp [fitsAll] at h
  | _ :: _, [], _, _, _, h, _, _ => by simp [fitsAll] at h
  | _ :: _, _ :: _, 0, _, _, h, hi, hn => by
    simp only [fitsAll, Bool.and_eq_true] at h
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
    subst hi
    simp [fitsAll, hn, h.2]
  | _ :: _, _ :: _, i + 1, _, _, h, hi, hn => by
    simp only [fitsAll, Bool.and_eq_true] at h
    simp only [List.set_cons_succ, fitsAll, h.1, Bool.true_and]
    exact fitsAll_set h.2 (by simpa using hi) hn

theorem record_is {w : World} {v : Value} {r : Nat} (h : v.is w (.record r) = true) :
    ∃ ns l, v = .record r ns ∧ layout w (.record r) = some l ∧ fitsAll w.target ns l = true := by
  cases v with
  | unit => simp [Value.is] at h
  | scalar _ _ => simp [Value.is] at h
  | record r' ns =>
    simp only [Value.is, Bool.and_eq_true, decide_eq_true_eq] at h
    obtain ⟨rfl, h⟩ := h
    split at h
    · rename_i l hl
      exact ⟨ns, l, rfl, hl, h⟩
    · contradiction

theorem scalar_is {w : World} {v : Value} {s : Scalar} (h : v.is w (.scalar s) = true) :
    ∃ n, v = .scalar s n ∧ fits w.target s n = true := by
  cases v with
  | unit => simp [Value.is] at h
  | record _ _ => simp [Value.is] at h
  | scalar s' n =>
    simp only [Value.is, Bool.and_eq_true, decide_eq_true_eq] at h
    exact ⟨n, by rw [h.1], h.1 ▸ h.2⟩

/-- **A field read is typed**: the leaves at a field's offset are a value of the
field's type. -/
theorem extract_typed {w : World} {r : Nat} {path : List Nat} {start : Nat} {ty : Ty}
    {ns : List Int} {l : List Scalar} (hp : locate w (.record r) path = some (start, ty))
    (hl : layout w (.record r) = some l) (hn : fitsAll w.target ns l = true) :
    ∃ v, extract w ns start ty = some v ∧ v.is w ty = true := by
  obtain ⟨before, inner, after, rfl, hs, hi⟩ := locate_spec path _ ty start l hp hl
  have hlen := fitsAll_length hn
  simp only [List.length_append] at hlen
  cases ty with
  | unit => simp [layout, maxNesting, leavesAt] at hi
  | scalar s =>
    simp only [layout, maxNesting, leavesAt, Option.some.injEq] at hi
    subst hi
    obtain ⟨n, hget, hfit⟩ := fitsAll_get (i := start) (s := s) hn (by simp [hs])
    exact ⟨.scalar s n, by simp [extract, hget], by simp [Value.is, hfit]⟩
  | record r' =>
    have h := (fitsAll_split inner (fitsAll_split before hn).2).1
    refine ⟨.record r' ((ns.drop start).take inner.length), ?_, ?_⟩
    · simp only [extract, hi, Option.bind_some]
      rw [ite_eq_left (by omega)]
    · simp only [Value.is, hi, hs]
      simpa using h

/-- **A field write keeps the record's type.** -/
theorem write_typed {w : World} {r : Nat} {path : List Nat} {start : Nat} {s : Scalar}
    {ns : List Int} {n : Int} (hp : locate w (.record r) path = some (start, .scalar s))
    (hr : (Value.record r ns).is w (.record r) = true) (hn : fits w.target s n = true) :
    start < ns.length ∧
      (Value.record r (ScalarCallsFieldWrite.writeLeaf ns start n)).is w (.record r) = true := by
  obtain ⟨ns', l, he, hl, h⟩ := record_is hr
  cases he
  obtain ⟨before, inner, after, rfl, hs, hi⟩ := locate_spec path _ _ start l hp hl
  simp only [layout, maxNesting, leavesAt, Option.some.injEq] at hi
  subst hi
  have hlen := fitsAll_length h
  simp only [List.length_append, List.length_cons, List.length_nil] at hlen
  refine ⟨by omega, ?_⟩
  have hw := fitsAll_set (i := start) (s := s) h (by simp [hs]) hn
  simp only [Value.is, hl, ScalarCallsFieldWrite.writeLeaf, hw, decide_true, Bool.and_self]

/-- **A construction is typed**: the leaves of values of the fields' types are
the record's. -/
theorem construct_typed {w : World} : ∀ {vs : List Value} {fs : Record} {l : List Scalar},
    valuesAre w vs (fs.map (·.2)) = true → fieldLeaves w fs = some l →
      ∃ ns, joinAll (vs.map Value.leaves) = some ns ∧ fitsAll w.target ns l = true
  | [], [], l, _, hl => by
    simp only [fieldLeaves, List.map_nil, joinAll, Option.some.injEq] at hl
    subst hl
    exact ⟨[], rfl, rfl⟩
  | [], _ :: _, _, h, _ => by simp [valuesAre] at h
  | _ :: _, [], _, h, _ => by simp [valuesAre] at h
  | v :: vs, f :: fs, l, h, hl => by
    simp only [List.map_cons, valuesAre, Bool.and_eq_true] at h
    simp only [fieldLeaves, List.map_cons, joinAll, Option.bind_eq_some_iff,
      Option.map_eq_some_iff] at hl
    obtain ⟨a, ha, b, hb, rfl⟩ := hl
    obtain ⟨ns, hns, hfit⟩ := construct_typed h.2 hb
    have hv : ∃ m, v.leaves = some m ∧ fitsAll w.target m a = true := by
      cases hty : f.2 with
      | unit => rw [hty] at ha; simp [layout, maxNesting, leavesAt] at ha
      | scalar s =>
        rw [hty] at ha h
        simp only [layout, maxNesting, leavesAt, Option.some.injEq] at ha
        subst ha
        obtain ⟨n, rfl, hn⟩ := scalar_is h.1
        exact ⟨[n], rfl, by simp [fitsAll, hn]⟩
      | record r =>
        rw [hty] at ha h
        obtain ⟨m, l', rfl, hl', hm⟩ := record_is h.1
        rw [ha] at hl'
        cases hl'
        exact ⟨m, rfl, hm⟩
    obtain ⟨m, hm, hma⟩ := hv
    exact ⟨m ++ ns, by simp [joinAll, hm, hns], fitsAll_append hma hfit⟩

/-! ## Soundness of the evaluator on typed terms -/

theorem slot_typed {w : World} : ∀ {frame : List Value} {locals : List Ty} {i : Nat} {ty : Ty},
    valuesAre w frame locals = true → locals[i]? = some ty →
      ∃ v, frame[i]? = some v ∧ v.is w ty = true
  | [], [], _, _, _, hi => by simp at hi
  | [], _ :: _, _, _, h, _ => by simp [valuesAre] at h
  | _ :: _, [], _, _, h, _ => by simp [valuesAre] at h
  | v :: _, _ :: _, 0, _, h, hi => by
    simp only [valuesAre, Bool.and_eq_true] at h
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
    exact ⟨v, by simp, hi ▸ h.1⟩
  | _ :: _, _ :: _, i + 1, _, h, hi => by
    simp only [valuesAre, Bool.and_eq_true] at h
    simpa using slot_typed h.2 (by simpa using hi)

theorem frame_push {w : World} {v : Value} {ty : Ty} (hv : v.is w ty = true) :
    ∀ {frame : List Value} {locals : List Ty}, valuesAre w frame locals = true →
      valuesAre w (frame ++ [v]) (locals ++ [ty]) = true
  | [], [], _ => by simp [valuesAre, hv]
  | [], _ :: _, h => by simp [valuesAre] at h
  | _ :: _, [], h => by simp [valuesAre] at h
  | _ :: _, _ :: _, h => by
    simp only [valuesAre, Bool.and_eq_true, List.cons_append] at h ⊢
    exact ⟨h.1, frame_push hv h.2⟩

theorem frame_set {w : World} {v : Value} {ty : Ty} (hv : v.is w ty = true) :
    ∀ {frame : List Value} {locals : List Ty} {i : Nat}, valuesAre w frame locals = true →
      locals[i]? = some ty → valuesAre w (frame.set i v) locals = true
  | [], [], _, _, hi => by simp at hi
  | [], _ :: _, _, h, _ => by simp [valuesAre] at h
  | _ :: _, [], _, h, _ => by simp [valuesAre] at h
  | _ :: _, _ :: _, 0, h, hi => by
    simp only [valuesAre, Bool.and_eq_true] at h
    simp only [List.getElem?_cons_zero, Option.some.injEq] at hi
    subst hi
    simp [valuesAre, hv, h.2]
  | _ :: _, _ :: _, i + 1, h, hi => by
    simp only [valuesAre, Bool.and_eq_true, List.set_cons_succ] at h ⊢
    exact ⟨h.1, frame_set hv h.2 (by simpa using hi)⟩

/-- Every declared record has a layout. -/
def RecordsLaid (w : World) : Prop :=
  ∀ r fs, w.records[r]? = some fs → ∃ l, layout w (.record r) = some l

/-- The meaning of a call is sound for every callee `ok` admits: it raises only
when the callee's signature declares the error. -/
def CallSound (E : ArithError → Prop) (w : World) (sigs : List Sig) (ok : Nat → Prop)
    (call : Nat → List Value → Fuel → Run Value) : Prop :=
  ∀ f sig args fuel, ok f → sigs[f]? = some sig → valuesAre w args sig.params = true →
    Sound E sig.throws fuel (fun v => v.is w sig.result = true) (call f args fuel)

/-- A host that runs the scope's bodies. -/
structure HostSound (E : ArithError → Prop) (S : Scope) (ok : Nat → Prop) (H : Host) : Prop where
  world : H.world = S.world
  throws : H.throws = S.throws
  laid : RecordsLaid S.world
  call : CallSound E S.world S.sigs ok H.call

mutual
  theorem eval_sound {E : ArithError → Prop} {S : Scope} {locals : List Ty} {ok : Nat → Prop}
      {H : Host} {frame : List Value} (hh : HostSound E S ok H)
      (hf : valuesAre S.world frame locals = true) :
      ∀ (e : TExpr) (ty : Ty) (fuel : Fuel), HasTy S locals e ty → (∀ f ∈ e.calls, ok f) →
        (∀ x ∈ e.errors, E x) → (∀ x ∈ e.compares, H.may.compare x = true) →
        Sound E S.throws fuel (fun v => v.is S.world ty = true) (eval H frame e fuel)
    | .int s n, ty, fuel, h, _, _, _ => by
      cases h with
      | int hs hn =>
        exact (step_sound fuel).andThen fun _ _ _ => sound_ok (by simp [Value.is, hn])
    | .bool b, ty, fuel, h, _, _, _ => by
      cases h
      exact (step_sound fuel).andThen fun _ _ _ => sound_ok (bool_is_bool S.world b)
    | .slot i, ty, fuel, h, _, _, _ => by
      cases h with
      | slot hi =>
        obtain ⟨v, hv, hty⟩ := slot_typed hf hi
        refine (step_sound fuel).andThen fun _ _ _ => ?_
        simp only [hv]
        exact sound_ok hty
    | .neg s e, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.errors, List.mem_append, or_imp, forall_and] at hx
      cases h with
      | neg hs he =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hh hf e _ fuel he ho hx.2 hq).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel hn => ?_
        simp only [hh.world, hh.throws, hs, ↓reduceIte]
        exact settle_sound fuel (fun n => ScalarCallsFloats.negate_fits hn)
          fun e he => hx.1 e (ScalarCallsFloats.negate_fault he)
    | .binary op s a b, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.calls, TExpr.errors, TExpr.compares, List.mem_append, or_imp, forall_and]
        at ho hx hq
      cases h with
      | binary hs ha hb =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hh hf a _ fuel ha ho.1 hx.2.1 hq.1).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        refine (eval_sound hh hf b _ fuel hb ho.2 hx.2.2 hq.2).andThen fun w fuel hw => ?_
        refine (number_sound fuel hw).andThen fun y fuel _ => ?_
        simp only [hh.world, hh.throws, hs, ↓reduceIte]
        exact settle_sound fuel (fun n => ScalarCallsFloats.arith_fits)
          fun e he => hx.1 e (ScalarCallsFloats.arith_fault hs he)
    | .compare c s a b, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.calls, TExpr.errors, TExpr.compares, List.mem_append, or_imp, forall_and]
        at ho hx hq
      cases h with
      | compare hs ha hb =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hh hf a _ fuel ha ho.1 hx.1 hq.2.1).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        refine (eval_sound hh hf b _ fuel hb ho.2 hx.2 hq.2.2).andThen fun w fuel hw => ?_
        refine (number_sound fuel hw).andThen fun y fuel _ => ?_
        obtain ⟨r, hr⟩ := ScalarCallsFloats.compare_total hs x y
        have hn : (needs c s).all H.may.compare = true := by
          cases hn : needs c s with
          | none => rfl
          | some x => exact hq.1 x (by simp [hn])
        simp only [hn, hr, ↓reduceIte]
        exact sound_ok (bool_is_bool S.world r)
    | .convert src dst e, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.errors, List.mem_append, or_imp, forall_and] at hx
      cases h with
      | convert hs hd he =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hh hf e _ fuel he ho hx.2 hq).andThen fun v fuel hv => ?_
        refine (number_sound fuel hv).andThen fun x fuel _ => ?_
        simp only [hh.world, hh.throws, hs, hd, Bool.and_self, ↓reduceIte]
        exact settle_sound fuel (fun n => ScalarCallsFloats.convert_fits hd)
          fun e he => hx.1 e (ScalarCallsFloats.convert_fault he)
    | .call f args, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.calls, List.mem_cons, forall_eq_or_imp] at ho
      cases h with
      | call hsig hn ha =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (evalArgs_sound hh hf args _ fuel ha ho.2 hx hq).andThen fun vs fuel hvs => ?_
        have hr := hh.call f _ vs fuel ho.1 hsig hvs
        rw [hn] at hr
        exact confined_sound hr rfl
    | .propagate f args, ty, fuel, h, ho, hx, hq => by
      simp only [TExpr.calls, List.mem_cons, forall_eq_or_imp] at ho
      cases h with
      | propagate hsig hc hs ha =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (evalArgs_sound hh hf args _ fuel ha ho.2 hx hq).andThen fun vs fuel hvs => ?_
        have hr := hh.call f _ vs fuel ho.1 hsig hvs
        rw [hc] at hr
        rw [hs]
        exact hr
    | .construct r args, ty, fuel, h, ho, hx, hq => by
      cases h with
      | construct hr ha =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (evalArgs_sound hh hf args _ fuel ha ho hx hq).andThen fun vs fuel hvs => ?_
        obtain ⟨l, hl⟩ := hh.laid r _ hr
        obtain ⟨fs, hfs, hleaves⟩ := record_layout hl
        rw [hr] at hfs
        cases hfs
        obtain ⟨ns, hns, hfit⟩ := construct_typed hvs hleaves
        simp only [hh.world, hr, hns, hvs, ↓reduceIte]
        exact sound_ok (by simp [Value.is, hl, hfit])
    | .field r path e, ty, fuel, h, ho, hx, hq => by
      cases h with
      | field hp he =>
        refine (step_sound fuel).andThen fun _ fuel _ => ?_
        refine (eval_sound hh hf e _ fuel he ho hx hq).andThen fun v fuel hv => ?_
        obtain ⟨ns, l, rfl, hl, hfit⟩ := record_is hv
        obtain ⟨v, hx, hty⟩ := extract_typed hp hl hfit
        simp only [hh.world, hp, ↓reduceIte, hx]
        exact sound_ok hty
  theorem evalArgs_sound {E : ArithError → Prop} {S : Scope} {locals : List Ty} {ok : Nat → Prop}
      {H : Host} {frame : List Value} (hh : HostSound E S ok H)
      (hf : valuesAre S.world frame locals = true) :
      ∀ (args : TArgs) (tys : List Ty) (fuel : Fuel), HasTys S locals args tys →
        (∀ f ∈ args.calls, ok f) → (∀ x ∈ args.errors, E x) →
        (∀ x ∈ args.compares, H.may.compare x = true) →
        Sound E S.throws fuel (fun vs => valuesAre S.world vs tys = true)
          (evalArgs H frame args fuel)
    | .nil, tys, fuel, h, _, _, _ => by
      cases h
      exact sound_ok (by simp [valuesAre])
    | .cons e rest, tys, fuel, h, ho, hx, hq => by
      simp only [TArgs.calls, TArgs.errors, TArgs.compares, List.mem_append, or_imp, forall_and]
        at ho hx hq
      cases h with
      | cons he hr =>
        refine (eval_sound hh hf e _ fuel he ho.1 hx.1 hq.1).andThen fun v fuel hv => ?_
        refine (evalArgs_sound hh hf rest _ fuel hr ho.2 hx.2 hq.2).andThen fun vs fuel hvs => ?_
        exact sound_ok (by simp [valuesAre, hv, hvs])
end

/-- A scalar has the line of a statement that may render its type. -/
theorem lineOf_total {w : World} {l : Line} {s : Scalar} {v : Value}
    (hl : printable true l.rendering s = true) (hv : v.is w (.scalar s) = true) :
    ∃ line, lineOf w.target l v = some line := by
  obtain ⟨n, rfl, hn⟩ := scalar_is hv
  obtain ⟨text, ht⟩ := render_total hl hn
  exact ⟨.text l.level text, by simp only [lineOf, ht, Option.map_some]⟩

/-- The effects a body has are permitted where it runs. -/
structure Permitted (H : Host) (writes prints : Bool) (compares : List Effect) : Prop where
  write : writes = true → H.may.write = true
  io : prints = true → H.may.io = true
  compare : ∀ e ∈ compares, H.may.compare e = true

theorem Permitted.compares {H : Host} {a b : Bool} {s : TStmt} {rest : List TStmt}
    (h : Permitted H a b (stmtCompares (s :: rest))) :
    (∀ x ∈ s.expr.compares, H.may.compare x = true) ∧
      ∀ x ∈ stmtCompares rest, H.may.compare x = true := by
  have h := h.compare
  simpa only [stmtCompares, List.flatMap_cons, List.mem_append, or_imp, forall_and] using h

theorem runStmts_sound {E : ArithError → Prop} {S : Scope} {ok : Nat → Prop} {H : Host}
    (hh : HostSound E S ok H) {locals after : List Ty} {body : List TStmt}
    (h : StmtsTyped S locals body after) :
    ∀ (frame : List Value) (fuel : Fuel), valuesAre S.world frame locals = true →
      (∀ f ∈ stmtCalls body, ok f) → (∀ x ∈ stmtErrors body, E x) →
      Permitted H (body.any (·.writes)) (body.any (·.prints)) (stmtCompares body) →
      Sound E S.throws fuel (fun frame => valuesAre S.world frame after = true)
        (runStmts H frame body fuel) := by
  induction h with
  | nil => intro frame fuel hf _ _ _; exact sound_ok hf
  | bind hu he _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and,
      TStmt.expr] at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.false_or] at hw
    have hq := hw.compares
    refine Sound.andThen (P := fun frame => valuesAre S.world frame _ = true)
      ((eval_sound hh hf _ _ fuel he ho.1 hx.1 hq.1).andThen fun v fuel hv => ?_)
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨hw.write, hw.io, hq.2⟩
    have hn : v ≠ .unit := by
      rintro rfl
      revert hv hu
      cases ‹Ty› <;> simp [Value.is]
    simp only [hn, ↓reduceIte]
    exact sound_ok (frame_push hv hf)
  | discard he _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and,
      TStmt.expr] at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.false_or] at hw
    have hq := hw.compares
    exact Sound.andThen (P := fun frame => valuesAre S.world frame _ = true)
      ((eval_sound hh hf _ _ fuel he ho.1 hx.1 hq.1).andThen fun _ fuel _ => sound_ok hf)
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨hw.write, hw.io, hq.2⟩
  | write hi hp he _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and,
      TStmt.expr] at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.true_or, Bool.false_or] at hw
    have hq := hw.compares
    refine Sound.andThen (P := fun frame => valuesAre S.world frame _ = true)
      ((eval_sound hh hf _ _ fuel he ho.1 hx.1 hq.1).andThen fun v fuel hv => ?_)
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨fun _ => hw.write rfl, hw.io, hq.2⟩
    obtain ⟨n, rfl, hn⟩ := scalar_is hv
    obtain ⟨v, hslot, hv⟩ := slot_typed hf hi
    obtain ⟨ns, _, rfl, _, _⟩ := record_is hv
    obtain ⟨hlt, hv⟩ := write_typed hp hv hn
    simp only [hw.write rfl, ↓reduceIte, writeField, hslot, hh.world, hp, hlt, and_self]
    exact sound_ok (frame_set hv hf hi)
  | print he _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and,
      TStmt.expr] at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.true_or, Bool.false_or] at hw
    have hq := hw.compares
    refine Sound.andThen (P := fun frame => valuesAre S.world frame _ = true)
      ((eval_sound hh hf _ _ fuel he ho.1 hx.1 hq.1).andThen fun v fuel hv =>
        (number_sound fuel hv).andThen fun n fuel _ => ?_)
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨hw.write, fun _ => hw.io rfl, hq.2⟩
    simp only [hw.io rfl, ↓reduceIte]
    exact ⟨hf, id⟩
  | line hl he _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and,
      TStmt.expr] at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.true_or, Bool.false_or] at hw
    have hq := hw.compares
    refine Sound.andThen (P := fun frame => valuesAre S.world frame _ = true)
      ((eval_sound hh hf _ _ fuel he ho.1 hx.1 hq.1).andThen fun v fuel hv => ?_)
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨hw.write, fun _ => hw.io rfl, hq.2⟩
    obtain ⟨line, hline⟩ := lineOf_total hl hv
    simp only [hw.io rfl, ↓reduceIte, hh.world, hline]
    exact ⟨hf, id⟩
  | flush _ ih =>
    intro frame fuel hf ho hx hw
    simp only [stmtCalls, stmtErrors, List.flatMap_cons, List.mem_append, or_imp, forall_and]
      at ho hx
    simp only [List.any_cons, TStmt.writes, TStmt.prints, Bool.true_or, Bool.false_or] at hw
    have hq := hw.compares
    refine Sound.andThen (P := fun frame => valuesAre S.world frame _ = true) ?_
      fun frame fuel hf => ih frame fuel hf ho.2 hx.2 ⟨hw.write, fun _ => hw.io rfl, hq.2⟩
    simp only [runStmt, hw.io rfl, ↓reduceIte]
    exact sound_ok hf

theorem Permitted.split {H : Host} {a b c d e f : Bool} {k l m n : List Effect}
    (h : Permitted H (a || (b || c)) (d || (e || f)) (k ++ (l ++ (m ++ n)))) :
    Permitted H a d k ∧ (∀ x ∈ l, H.may.compare x = true) ∧ Permitted H b e m ∧
      Permitted H c f n := by
  refine ⟨⟨fun x => h.write ?_, fun x => h.io ?_, fun x hx => h.compare x ?_⟩,
    fun x hx => h.compare x ?_,
    ⟨fun x => h.write ?_, fun x => h.io ?_, fun x hx => h.compare x ?_⟩,
    ⟨fun x => h.write ?_, fun x => h.io ?_, fun x hx => h.compare x ?_⟩⟩ <;> simp [*]

theorem runBlock_sound {E : ArithError → Prop} {S : Scope} {ok : Nat → Prop} {H : Host}
    (hh : HostSound E S ok H) {result : Ty} {locals : List Ty} {errors : Nat} {b : TBlock}
    (h : BlockTyped S result locals errors b) :
    ∀ (frame : List Value) (bound : List ArithError) (fuel : Fuel),
      valuesAre S.world frame locals = true → bound.length = errors → (∀ e ∈ bound, E e) →
      (∀ f ∈ b.calls, ok f) → (∀ x ∈ b.errors, E x) → Permitted H b.writes b.prints b.compares →
      Sound E S.throws fuel (fun v => v.is S.world result = true)
        (runBlock H b frame bound fuel) := by
  induction h with
  | unit hb hr =>
    intro frame bound fuel hf _ _ ho hx hw
    subst hr
    exact (runStmts_sound hh hb frame fuel hf ho hx hw).andThen fun _ _ _ =>
      sound_ok (by simp [Value.is])
  | value hb he =>
    intro frame bound fuel hf _ _ ho hx hw
    simp only [TBlock.calls, TBlock.errors, List.mem_append, or_imp, forall_and] at ho hx
    have hq := hw.compare
    simp only [TBlock.compares, List.mem_append, or_imp, forall_and] at hq
    exact (runStmts_sound hh hb frame fuel hf ho.1 hx.1 ⟨hw.write, hw.io, hq.1⟩).andThen
      fun _ fuel hf => eval_sound hh hf _ _ fuel he ho.2 hx.2 hq.2
  | variant hb ht =>
    intro frame bound fuel hf _ _ ho hx hw
    simp only [TBlock.errors, List.mem_cons, forall_eq_or_imp] at hx
    exact (runStmts_sound hh hb frame fuel hf ho hx.2 hw).andThen fun _ _ _ => ⟨ht, hx.1, id⟩
  | @bound _ _ _ _ i hb ht hi =>
    intro frame bound fuel hf hl hbound ho hx hw
    refine (runStmts_sound hh hb frame fuel hf ho hx hw).andThen fun _ _ _ => ?_
    have hlt : i < bound.length := by omega
    simp only [List.getElem?_eq_getElem hlt]
    exact ⟨ht, hbound _ (List.getElem_mem hlt), id⟩
  | @handle _ _ _ _ f _ _ _ sig hb hsig hc hs ha _ _ ihok iherr =>
    intro frame bound fuel hf hl hbound ho hx hw
    simp only [TBlock.calls, TBlock.errors, List.mem_append, List.mem_cons, or_imp, forall_and,
      forall_eq] at ho hx
    have hw := hw.split
    refine (runStmts_sound hh hb frame fuel hf ho.1 hx.1 hw.1).andThen fun frame fuel hf => ?_
    refine (evalArgs_sound hh hf _ _ fuel ha ho.2.1.2 hx.2.1 hw.2.1).andThen fun vs fuel hvs => ?_
    have hr := hh.call f sig vs fuel ho.2.1.1 hsig hvs
    revert hr
    match H.call f vs fuel with
    | .ok (v, rest) =>
      rintro ⟨hv, hrest⟩
      have hv' : v ≠ .unit := by
        rintro rfl
        revert hv hs
        cases sig.result <;> simp [Value.is]
      cases v with
      | unit => exact absurd rfl hv'
      | _ =>
        exact (ihok (frame ++ [_]) bound rest (frame_push hv hf) hl hbound ho.2.2.1 hx.2.2.1
        hw.2.2.1).after hrest
    | .error (.raised e rest) =>
      rintro ⟨_, he, hrest⟩
      refine (iherr frame (bound ++ [e]) rest hf (by simp [hl]) ?_ ho.2.2.2 hx.2.2.2
        hw.2.2.2).after hrest
      intro x hx
      rcases List.mem_append.mp hx with hx | hx
      · exact hbound x hx
      · exact List.mem_singleton.mp hx ▸ he
    | .error (.fault _) => exact fun h => h
    | .error .steps => exact fun h => h
    | .error .calls => exact fun h => h
    | .error .depth => exact fun h => h
    | .error .stuck => exact fun h => h

/-- What a derived row guarantees, for some set `D` of functions: a function whose
own body has the effect is in it, a caller of a member is, and a function whose row
does not permit the effect is not. -/
def RowDerived (own : TBlock → Bool) (permits : Row → Bool) (tp : List TFunction)
    (D : Nat → Bool) : Prop :=
  ∀ f tf, tp[f]? = some tf → (own tf.body = true → D f = true) ∧
    (∀ g ∈ tf.body.calls, D g = true → D f = true) ∧
      (D f = true → permits tf.row = true)

def MutDerived : List TFunction → (Nat → Bool) → Prop := RowDerived TBlock.writes Row.permitsMut
def IoDerived : List TFunction → (Nat → Bool) → Prop := RowDerived TBlock.prints Row.permitsIo
def CmpDerived (tp : List TFunction) (C : Effect → Nat → Bool) : Prop :=
  ∀ e, RowDerived (TBlock.uses e) (·.compares e) tp (C e)

theorem rowsOk_sound {own : TBlock → Bool} {permits : Row → Bool} {tp : List TFunction}
    (h : rowsOk own permits tp = true) : ∃ D, RowDerived own permits tp D := by
  simp only [rowsOk, Bool.or_eq_true, Bool.not_eq_true'] at h
  rcases h with h | h
  · refine ⟨fun _ => false, fun f tf hf => ⟨fun hw => ?_, by simp, by simp⟩⟩
    have := List.any_eq_false.mp h tf (List.mem_of_getElem? hf)
    exact absurd hw this
  · refine ⟨derives tp own, fun f tf hf => ?_⟩
    have hlt := (List.getElem?_eq_some_iff.mp hf).1
    have h := List.all_eq_true.mp h f (List.mem_range.mpr hlt)
    simp only [hf, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at h
    obtain ⟨hw, hc, hr⟩ := h
    refine ⟨fun h => by simpa [h] using hw, fun g hg hd => ?_, fun hd => ?_⟩
    · exact ScalarCallRecursion.closedCheck_sound _ _ hc (f, g) (List.mem_map.mpr ⟨g, hg, rfl⟩) hd
    · simpa [hd] using hr

theorem cmpOk_sound {tp : List TFunction} (h : cmpOk tp = true) : ∃ C, CmpDerived tp C := by
  simp only [cmpOk, List.all_cons, List.all_nil, Bool.and_true, Bool.and_eq_true] at h
  obtain ⟨D, hD⟩ := rowsOk_sound h.1
  obtain ⟨I, hI⟩ := rowsOk_sound h.2
  exact ⟨fun | .partialEq => D | .partialOrd => I, fun | .partialEq => hD | .partialOrd => hI⟩

/-- Under callers that permit the effect in `b`, or for a function without it, the
function's row keeps a body with the effect permitted and passes that on. -/
theorem RowDerived.enter {own : TBlock → Bool} {permits : Row → Bool} {tp : List TFunction}
    {D : Nat → Bool} (hd : RowDerived own permits tp D) {f : Nat} {tf : TFunction}
    (hf : tp[f]? = some tf) {b : Bool} (h : b = true ∨ D f = false) :
    (own tf.body = true → (b && permits tf.row) = true) ∧
      ∀ g ∈ tf.body.calls, (b && permits tf.row) = true ∨ D g = false := by
  obtain ⟨hw, hcalls, hrow⟩ := hd f tf hf
  have inside : D f = true → (b && permits tf.row) = true := by
    intro hD
    rcases h with rfl | h
    · simpa using hrow hD
    · rw [hD] at h; contradiction
  refine ⟨fun h => inside (hw h), fun g hg => ?_⟩
  cases hD : D g with
  | false => exact .inr rfl
  | true => exact .inl (inside (hcalls g hg hD))

/-- An invocation of a typed program is sound at every nesting. Where a caller
forbids an effect, only a function that does not derive it is called. -/
theorem invoke_sound {w : World} {tp : List TFunction} {D I : Nat → Bool} {C : Effect → Nat → Bool}
    (hp : ProgramTyped w tp) (hl : RecordsLaid w) (hd : MutDerived tp D) (hi : IoDerived tp I)
    (hc : CmpDerived tp C) :
    ∀ d may, CallSound (· ∈ programErrors tp) w (tp.map (·.sig))
      (fun f => (may.write = true ∨ D f = false) ∧ (may.io = true ∨ I f = false) ∧
        ∀ e, may.compare e = true ∨ C e f = false)
      (invoke w tp d may) := by
  intro d
  induction d with
  | zero => intro may f sig args fuel _ _ _; exact trivial
  | succ d ih =>
    intro may f sig args fuel ho hsig hargs
    refine (call_sound f fuel).andThen fun _ fuel _ => ?_
    simp only [List.getElem?_map, Option.map_eq_some_iff] at hsig
    obtain ⟨tf, htf, rfl⟩ := hsig
    obtain ⟨hw, hwc⟩ := hd.enter htf ho.1
    obtain ⟨hp', hpc⟩ := hi.enter htf ho.2.1
    have hq := fun e => (hc e).enter htf (ho.2.2 e)
    simp only [htf, hargs, ↓reduceIte]
    exact confined_self (runBlock_sound ⟨rfl, rfl, hl, ih _⟩ (hp f tf htf) args [] fuel hargs rfl
      (by simp) (fun g hg => ⟨hwc g hg, hpc g hg, fun e => (hq e).2 g hg⟩)
      (fun e he => List.mem_flatMap.mpr ⟨tf, List.mem_of_getElem? htf, he⟩)
      ⟨hw, hp', fun e he => (hq e).1 (List.contains_iff_mem.mpr he)⟩)

/-! ## The output -/

/-- The run kept the lines written before it and added only lines that `P` admits.
A raised error keeps them; a run that a fault or a bound ends has no output. -/
def Adds {α : Type} (P : Event → Prop) (fuel : Fuel) : Run α → Prop
  | .ok (_, rest) => ∃ more, rest.output = fuel.output ++ more ∧ ∀ line ∈ more, P line
  | .error (.raised _ rest) => ∃ more, rest.output = fuel.output ++ more ∧ ∀ line ∈ more, P line
  | _ => True

theorem Adds.after {α : Type} {P : Event → Prop} {fuel mid : Fuel} {r : Run α}
    (hm : ∃ more, mid.output = fuel.output ++ more ∧ ∀ line ∈ more, P line) (h : Adds P mid r) :
    Adds P fuel r := by
  obtain ⟨m₁, h₁, p₁⟩ := hm
  have join : ∀ {rest : Fuel}, (∃ more, rest.output = mid.output ++ more ∧ ∀ line ∈ more, P line) →
      ∃ more, rest.output = fuel.output ++ more ∧ ∀ line ∈ more, P line := by
    rintro rest ⟨m₂, h₂, p₂⟩
    refine ⟨m₁ ++ m₂, by rw [h₂, h₁, List.append_assoc], fun line hl => ?_⟩
    exact (List.mem_append.mp hl).elim (p₁ line) (p₂ line)
  match r, h with
  | .ok _, h => exact join h
  | .error (.raised _ _), h => exact join h
  | .error (.fault _), _ | .error .steps, _ | .error .calls, _ | .error .depth, _
  | .error .stuck, _ => trivial

theorem Adds.andThen {α β : Type} {P : Event → Prop} {fuel : Fuel} {r : Run α}
    {k : α → Fuel → Run β} (hr : Adds P fuel r) (hk : ∀ a rest, Adds P rest (k a rest)) :
    Adds P fuel (andThen r k) := by
  match r, hr with
  | .ok (a, rest), hr => exact (hk a rest).after hr
  | .error (.raised _ _), hr => exact hr
  | .error (.fault _), _ | .error .steps, _ | .error .calls, _ | .error .depth, _
  | .error .stuck, _ => trivial

theorem adds_none {P : Event → Prop} {fuel rest : Fuel} (h : rest.output = fuel.output) :
    ∃ more, rest.output = fuel.output ++ more ∧ ∀ line ∈ more, P line :=
  ⟨[], by simp [h], by simp⟩

theorem adds_line {α : Type} {P : Event → Prop} (a : α) (fuel : Fuel) {line : Event} (h : P line) :
    Adds P fuel (.ok (a, fuel.write line) : Run α) := ⟨[line], rfl, by simpa using h⟩

theorem adds_ok {α : Type} {P : Event → Prop} (a : α) (fuel : Fuel) : Adds P fuel (.ok (a, fuel) : Run α) := adds_none rfl

theorem adds_step {P : Event → Prop} (fuel : Fuel) : Adds P fuel fuel.step := by
  unfold Fuel.step; split <;> (try split) <;> first | exact adds_none rfl | trivial

theorem adds_call {P : Event → Prop} (f : Nat) (fuel : Fuel) : Adds P fuel (fuel.call f) := by
  unfold Fuel.call; split <;> (try split) <;> first | exact adds_none rfl | trivial

theorem adds_number {P : Event → Prop} (s : Scalar) (v : Value) (fuel : Fuel) : Adds P fuel (number s v fuel) := by
  unfold number; split <;> (try split) <;> first | exact adds_none rfl | trivial

theorem adds_settle {P : Event → Prop} (mayThrow : Bool) (s : Scalar) (r : Except ArithError Int) (fuel : Fuel) :
    Adds P fuel (settle mayThrow s r fuel) := by
  unfold settle; split <;> (try split) <;> first | exact adds_none rfl | trivial

theorem adds_confined {P : Event → Prop} {throws : Bool} {fuel : Fuel} {r : Run Value} (h : Adds P fuel r) :
    Adds P fuel (confined throws r) := by
  unfold confined
  split
  · split
    · exact h
    · trivial
  · exact h

/-- The calls of `H` write only lines that `P` admits. -/
def CallAdds (P : Event → Prop) (H : Host) : Prop := ∀ f vs fuel, Adds P fuel (H.call f vs fuel)

mutual
  /-- Only a statement prints. -/
  theorem eval_adds {P : Event → Prop} {H : Host} {frame : List Value} (hc : CallAdds P H) :
      ∀ (e : TExpr) (fuel : Fuel), Adds P fuel (eval H frame e fuel)
    | .int _ _, fuel => (adds_step fuel).andThen fun _ _ => adds_ok _ _
    | .bool _, fuel => (adds_step fuel).andThen fun _ _ => adds_ok _ _
    | .slot _, fuel => (adds_step fuel).andThen fun _ _ => by
      split
      · exact adds_ok _ _
      · trivial
    | .neg _ e, fuel => (adds_step fuel).andThen fun _ fuel =>
      (eval_adds hc e fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ _ => by
        split
        · exact adds_settle _ _ _ _
        · trivial
    | .binary _ _ a b, fuel => (adds_step fuel).andThen fun _ fuel =>
      (eval_adds hc a fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ fuel =>
        (eval_adds hc b fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ _ => by
          split
          · exact adds_settle _ _ _ _
          · trivial
    | .compare _ _ a b, fuel => (adds_step fuel).andThen fun _ fuel =>
      (eval_adds hc a fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ fuel =>
        (eval_adds hc b fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ _ => by
          split
          · split
            · exact adds_ok _ _
            · trivial
          · trivial
    | .convert _ _ e, fuel => (adds_step fuel).andThen fun _ fuel =>
      (eval_adds hc e fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ _ => by
        split
        · exact adds_settle _ _ _ _
        · trivial
    | .call _ args, fuel => (adds_step fuel).andThen fun _ fuel =>
      (evalArgs_adds hc args fuel).andThen fun _ _ => adds_confined (hc _ _ _)
    | .propagate _ args, fuel => (adds_step fuel).andThen fun _ fuel =>
      (evalArgs_adds hc args fuel).andThen fun _ _ => hc _ _ _
    | .construct _ args, fuel => (adds_step fuel).andThen fun _ fuel =>
      (evalArgs_adds hc args fuel).andThen fun _ _ => by
        split
        · split
          · exact adds_ok _ _
          · trivial
        · trivial
    | .field _ _ e, fuel => (adds_step fuel).andThen fun _ fuel =>
      (eval_adds hc e fuel).andThen fun _ _ => by
        split
        · split
          · split
            · exact adds_ok _ _
            · trivial
          · trivial
        · trivial
  theorem evalArgs_adds {P : Event → Prop} {H : Host} {frame : List Value} (hc : CallAdds P H) :
      ∀ (args : TArgs) (fuel : Fuel), Adds P fuel (evalArgs H frame args fuel)
    | .nil, _ => adds_ok _ _
    | .cons e rest, fuel => (eval_adds hc e fuel).andThen fun _ fuel =>
      (evalArgs_adds hc rest fuel).andThen fun _ _ => adds_ok _ _
end

/-- `P` admits what a line statement in the world `w` can write: any number, and the
text of a value. -/
def Admits (w : World) (P : Event → Prop) : Prop :=
  (∀ n, P (.number n)) ∧ ∀ l v line, lineOf w.target l v = some line → P line

theorem runStmt_adds {P : Event → Prop} {H : Host} {frame : List Value} (hc : CallAdds P H) (hi : H.may.io = true → Admits H.world P)
    (s : TStmt) (fuel : Fuel) : Adds P fuel (runStmt H frame s fuel) := by
  cases s with
  | bind e =>
    refine (eval_adds hc e fuel).andThen fun _ _ => ?_
    split
    · trivial
    · exact adds_ok _ _
  | discard e => exact (eval_adds hc e fuel).andThen fun _ _ => adds_ok _ _
  | write i path e =>
    refine (eval_adds hc e fuel).andThen fun _ _ => ?_
    split
    · split
      · exact adds_ok _ _
      · trivial
    · trivial
  | print e =>
    refine (eval_adds hc e fuel).andThen fun _ _ => (adds_number _ _ _).andThen fun _ _ => ?_
    split
    · exact adds_line _ _ ((hi ‹_›).1 _)
    · trivial
  | line l e =>
    refine (eval_adds hc e fuel).andThen fun _ _ => ?_
    split
    · split
      · exact adds_line _ _ ((hi ‹_›).2 _ _ _ ‹_›)
      · trivial
    · trivial
  | flush =>
    simp only [runStmt]
    split
    · exact adds_ok _ _
    · trivial

theorem runStmts_adds {P : Event → Prop} {H : Host} (hc : CallAdds P H) (hi : H.may.io = true → Admits H.world P) :
    ∀ (body : List TStmt) (frame : List Value) (fuel : Fuel),
      Adds P fuel (runStmts H frame body fuel)
  | [], _, _ => adds_ok _ _
  | s :: rest, _, fuel => (runStmt_adds hc hi s fuel).andThen fun frame fuel =>
    runStmts_adds hc hi rest frame fuel

/-- What follows a call. -/
theorem adds_handle {P : Event → Prop} {fuel : Fuel} {r : Run Value}
    {onOk : Value → Fuel → Run Value} {onErr : ArithError → Fuel → Run Value}
    (hr : Adds P fuel r) (hok : ∀ v rest, Adds P rest (onOk v rest))
    (herr : ∀ e rest, Adds P rest (onErr e rest)) :
    Adds P fuel (match (motive := Run Value → Run Value) r with
      | .ok (.unit, _) => .error .stuck
      | .ok (v, fuel) => onOk v fuel
      | .error (.raised e fuel) => onErr e fuel
      | .error stop => .error stop) := by
  split
  · trivial
  · exact (hok _ _).after hr
  · exact (herr _ _).after hr
  · rename_i stop hne
    cases stop <;> first | trivial | exact absurd rfl (hne _ _)

theorem runBlock_adds {P : Event → Prop} {H : Host} (hc : CallAdds P H) (hi : H.may.io = true → Admits H.world P) :
    ∀ (b : TBlock) (frame : List Value) (errors : List ArithError) (fuel : Fuel),
      Adds P fuel (runBlock H b frame errors fuel)
  | .ret body e, frame, _, fuel => (runStmts_adds hc hi body frame fuel).andThen fun _ _ => by
    split
    · exact adds_ok _ _
    · exact eval_adds hc _ _
  | .raise body r, frame, _, fuel => (runStmts_adds hc hi body frame fuel).andThen fun _ _ => by
    split
    · exact adds_none rfl
    · split
      · exact adds_none rfl
      · trivial
  | .handle body f args ok err, frame, errors, fuel =>
    (runStmts_adds hc hi body frame fuel).andThen fun _ fuel =>
      (evalArgs_adds hc args fuel).andThen fun vs fuel =>
        adds_handle (hc f vs fuel) (fun _ _ => runBlock_adds hc hi ok _ _ _)
          (fun _ _ => runBlock_adds hc hi err _ _ _)

/-- An invocation adds only lines that `P` admits, and none where a caller forbids it. -/
theorem invoke_adds {P : Event → Prop} {w : World} {tp : List TFunction} :
    ∀ d (may : Permit) f args fuel, (may.io = true → Admits w P) →
      Adds P fuel (invoke w tp d may f args fuel) := by
  intro d
  induction d with
  | zero => intro _ _ _ _ _; trivial
  | succ d ih =>
    intro may f args fuel hi
    refine (adds_call f fuel).andThen fun _ fuel => ?_
    split
    · trivial
    · rename_i tf _
      have hi : (may.under tf.row).io = true → Admits w P := fun h => by
        simp only [Permit.under, Bool.and_eq_true] at h
        exact hi h.1
      split
      · exact adds_confined (runBlock_adds (fun g vs fuel => ih _ g vs fuel hi) hi _ _ _ _)
      · trivial

/-- A line of output: a number, or the text of a value of some type. -/
def Printed (w : World) : Event → Prop
  | .number _ => True
  | .text _ body => ∃ r s n, fits w.target s n = true ∧ render w.target r s n = some body

theorem printed_admits (w : World) : Admits w (Printed w) := by
  refine ⟨fun _ => trivial, fun l v line h => ?_⟩
  cases v with
  | scalar s n =>
    obtain ⟨body, hb, rfl⟩ := Option.map_eq_some_iff.mp h
    exact ⟨_, s, n, ScalarCallsFloats.render_fits hb, hb⟩
  | unit | record _ _ => contradiction

/-- **Output is only appended to**, in the order the statements ran, and every line of
text is a value's rendering. What was written before an error was raised is kept. -/
theorem run_output {w : World} {tp : List TFunction} (f : Nat) (args : List Value) (fuel : Fuel) :
    Adds (Printed w) fuel (run w tp f args fuel) :=
  invoke_adds _ _ f args fuel fun _ => printed_admits w

/-- The run wrote no line. -/
def Quiet {α : Type} (fuel : Fuel) : Run α → Prop
  | .ok (_, rest) => rest.output = fuel.output
  | .error (.raised _ rest) => rest.output = fuel.output
  | _ => True

theorem Adds.quiet {α : Type} {fuel : Fuel} {r : Run α} (h : Adds (fun _ => False) fuel r) :
    Quiet fuel r := by
  have none : ∀ {rest : Fuel}, (∃ more, rest.output = fuel.output ++ more ∧ ∀ line ∈ more, False) →
      rest.output = fuel.output := by
    rintro rest ⟨more, h, no⟩
    cases more with
    | nil => simpa using h
    | cons line _ => exact (no line (by simp)).elim
  match r, h with
  | .ok _, h => exact none h
  | .error (.raised _ _), h => exact none h
  | .error (.fault _), _ | .error .steps, _ | .error .calls, _ | .error .depth, _
  | .error .stuck, _ => trivial

/-- **A function prints only under a row that lists `io`**, or under none. Whatever it
calls is under that row too. -/
theorem run_quiet {w : World} {tp : List TFunction} {f : Nat} {tf : TFunction}
    (hf : tp[f]? = some tf) (undeclared : tf.row.permitsIo = false) (args : List Value)
    (fuel : Fuel) : Quiet fuel (run w tp f args fuel) := by
  refine Adds.quiet ((adds_call f fuel).andThen fun _ fuel => ?_)
  have hi : (Permit.all.under tf.row).io = true → Admits w (fun _ => False) := by
    simp [Permit.under, undeclared]
  simp only [hf]
  split
  · exact adds_confined (runBlock_adds (fun g vs fuel => invoke_adds _ _ g vs fuel hi) hi _ _ _ _)
  · trivial

/-! ## The nesting bound -/

/-- The run did not end at the nesting bound. -/
def NoDepth {α : Type} (r : Run α) : Prop := r ≠ .error .depth

theorem NoDepth.andThen {α β : Type} {r : Run α} {k : α → Fuel → Run β} (hr : NoDepth r)
    (hk : ∀ a rest, r = .ok (a, rest) → NoDepth (k a rest)) : NoDepth (andThen r k) := by
  match r, hr with
  | .ok (a, rest), _ => exact hk a rest rfl
  | .error stop, h => intro he; exact h (by cases he; rfl)

theorem noDepth_ok {α : Type} (x : α × Fuel) : NoDepth (.ok x : Run α) := by simp [NoDepth]

theorem noDepth_step (fuel : Fuel) : NoDepth fuel.step := by
  unfold Fuel.step NoDepth; split <;> (try split) <;> simp

theorem noDepth_call (f : Nat) (fuel : Fuel) : NoDepth (fuel.call f) := by
  unfold Fuel.call NoDepth; split <;> (try split) <;> simp

theorem noDepth_number (s : Scalar) (v : Value) (fuel : Fuel) : NoDepth (number s v fuel) := by
  unfold number NoDepth; split <;> (try split) <;> simp

theorem noDepth_settle (mayThrow : Bool) (s : Scalar) (r : Except ArithError Int) (fuel : Fuel) :
    NoDepth (settle mayThrow s r fuel) := by
  unfold settle NoDepth; split <;> (try split) <;> simp

theorem noDepth_confined {throws : Bool} {r : Run Value} (h : NoDepth r) :
    NoDepth (confined throws r) := by
  unfold confined
  split
  · unfold NoDepth; split <;> simp
  · exact h

mutual
  /-- Every call `e` makes in this frame is one `ok` admits, for whatever values
  its arguments have. -/
  def TExpr.Safe (H : Host) (frame : List Value) (ok : Nat → List Value → Prop) : TExpr → Prop
    | .int _ _ => True
    | .bool _ => True
    | .slot _ => True
    | .neg _ e => e.Safe H frame ok
    | .binary _ _ a b => a.Safe H frame ok ∧ b.Safe H frame ok
    | .compare _ _ a b => a.Safe H frame ok ∧ b.Safe H frame ok
    | .convert _ _ e => e.Safe H frame ok
    | .call f args => args.Safe H frame ok ∧
        ∀ vs fuel rest, evalArgs H frame args fuel = .ok (vs, rest) → ok f vs
    | .propagate f args => args.Safe H frame ok ∧
        ∀ vs fuel rest, evalArgs H frame args fuel = .ok (vs, rest) → ok f vs
    | .construct _ args => args.Safe H frame ok
    | .field _ _ e => e.Safe H frame ok
  def TArgs.Safe (H : Host) (frame : List Value) (ok : Nat → List Value → Prop) : TArgs → Prop
    | .nil => True
    | .cons e rest => e.Safe H frame ok ∧ rest.Safe H frame ok
end

mutual
  theorem safe_of_calls {H : Host} {frame : List Value} {ok : Nat → List Value → Prop} :
      ∀ (e : TExpr), (∀ f ∈ e.calls, ∀ vs, ok f vs) → e.Safe H frame ok
    | .int _ _, _ => trivial
    | .bool _, _ => trivial
    | .slot _, _ => trivial
    | .neg _ e, h => safe_of_calls e h
    | .binary _ _ a b, h => by
      simp only [TExpr.calls, List.mem_append, or_imp, forall_and] at h
      exact ⟨safe_of_calls a h.1, safe_of_calls b h.2⟩
    | .compare _ _ a b, h => by
      simp only [TExpr.calls, List.mem_append, or_imp, forall_and] at h
      exact ⟨safe_of_calls a h.1, safe_of_calls b h.2⟩
    | .convert _ _ e, h => safe_of_calls e h
    | .call f args, h => by
      simp only [TExpr.calls, List.mem_cons, forall_eq_or_imp] at h
      exact ⟨safe_args_of_calls args h.2, fun vs _ _ _ => h.1 vs⟩
    | .propagate f args, h => by
      simp only [TExpr.calls, List.mem_cons, forall_eq_or_imp] at h
      exact ⟨safe_args_of_calls args h.2, fun vs _ _ _ => h.1 vs⟩
    | .construct _ args, h => safe_args_of_calls args h
    | .field _ _ e, h => safe_of_calls e h
  theorem safe_args_of_calls {H : Host} {frame : List Value} {ok : Nat → List Value → Prop} :
      ∀ (args : TArgs), (∀ f ∈ args.calls, ∀ vs, ok f vs) → args.Safe H frame ok
    | .nil, _ => trivial
    | .cons e rest, h => by
      simp only [TArgs.calls, List.mem_append, or_imp, forall_and] at h
      exact ⟨safe_of_calls e h.1, safe_args_of_calls rest h.2⟩
end

/-- The calls `ok` admits end above the nesting bound. -/
def CallNoDepth (H : Host) (ok : Nat → List Value → Prop) : Prop :=
  ∀ f vs fuel, ok f vs → NoDepth (H.call f vs fuel)

mutual
  theorem eval_noDepth {H : Host} {frame : List Value} {ok : Nat → List Value → Prop}
      (hc : CallNoDepth H ok) :
      ∀ (e : TExpr) (fuel : Fuel), e.Safe H frame ok → NoDepth (eval H frame e fuel)
    | .int _ _, fuel, _ => (noDepth_step fuel).andThen fun _ _ _ => noDepth_ok _
    | .bool _, fuel, _ => (noDepth_step fuel).andThen fun _ _ _ => noDepth_ok _
    | .slot _, fuel, _ => (noDepth_step fuel).andThen fun _ _ _ => by
      split
      · exact noDepth_ok _
      · simp [NoDepth]
    | .neg _ e, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (eval_noDepth hc e fuel h).andThen fun _ _ _ => (noDepth_number _ _ _).andThen fun _ _ _ => by
        split
        · exact noDepth_settle _ _ _ _
        · simp [NoDepth]
    | .binary _ _ a b, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (eval_noDepth hc a fuel h.1).andThen fun _ _ _ => (noDepth_number _ _ _).andThen fun _ fuel _ =>
        (eval_noDepth hc b fuel h.2).andThen fun _ _ _ =>
          (noDepth_number _ _ _).andThen fun _ _ _ => by
            split
            · exact noDepth_settle _ _ _ _
            · simp [NoDepth]
    | .compare _ _ a b, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (eval_noDepth hc a fuel h.1).andThen fun _ _ _ => (noDepth_number _ _ _).andThen fun _ fuel _ =>
        (eval_noDepth hc b fuel h.2).andThen fun _ _ _ =>
          (noDepth_number _ _ _).andThen fun _ _ _ => by
            split
            · split
              · exact noDepth_ok _
              · simp [NoDepth]
            · simp [NoDepth]
    | .convert _ _ e, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (eval_noDepth hc e fuel h).andThen fun _ _ _ => (noDepth_number _ _ _).andThen fun _ _ _ => by
        split
        · exact noDepth_settle _ _ _ _
        · simp [NoDepth]
    | .call _ args, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (evalArgs_noDepth hc args fuel h.1).andThen fun vs _ hr =>
        noDepth_confined (hc _ vs _ (h.2 vs _ _ hr))
    | .propagate _ args, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (evalArgs_noDepth hc args fuel h.1).andThen fun vs _ hr => hc _ vs _ (h.2 vs _ _ hr)
    | .construct _ args, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (evalArgs_noDepth hc args fuel h).andThen fun _ _ _ => by
        split
        · split
          · exact noDepth_ok _
          · simp [NoDepth]
        · simp [NoDepth]
    | .field _ _ e, fuel, h => (noDepth_step fuel).andThen fun _ fuel _ =>
      (eval_noDepth hc e fuel h).andThen fun _ _ _ => by
        split
        · split
          · split
            · exact noDepth_ok _
            · simp [NoDepth]
          · simp [NoDepth]
        · simp [NoDepth]
  theorem evalArgs_noDepth {H : Host} {frame : List Value} {ok : Nat → List Value → Prop}
      (hc : CallNoDepth H ok) :
      ∀ (args : TArgs) (fuel : Fuel), args.Safe H frame ok → NoDepth (evalArgs H frame args fuel)
    | .nil, _, _ => noDepth_ok _
    | .cons e rest, fuel, h => (eval_noDepth hc e fuel h.1).andThen fun _ fuel _ =>
      (evalArgs_noDepth hc rest fuel h.2).andThen fun _ _ _ => noDepth_ok _
end

theorem runStmt_noDepth {H : Host} {frame : List Value} {ok : Nat → List Value → Prop}
    (hc : CallNoDepth H ok) (s : TStmt) (fuel : Fuel) (h : s.expr.Safe H frame ok) :
    NoDepth (runStmt H frame s fuel) := by
  cases s with
  | bind e =>
    refine (eval_noDepth hc e fuel h).andThen fun _ _ _ => ?_
    split
    · simp [NoDepth]
    · exact noDepth_ok _
  | discard e => exact (eval_noDepth hc e fuel h).andThen fun _ _ _ => noDepth_ok _
  | write i path e =>
    refine (eval_noDepth hc e fuel h).andThen fun _ _ _ => ?_
    split
    · split
      · exact noDepth_ok _
      · simp [NoDepth]
    · simp [NoDepth]
  | print e =>
    refine (eval_noDepth hc e fuel h).andThen fun _ _ _ =>
      (noDepth_number _ _ _).andThen fun _ _ _ => ?_
    split
    · exact noDepth_ok _
    · simp [NoDepth]
  | line l e =>
    refine (eval_noDepth hc e fuel h).andThen fun _ _ _ => ?_
    split
    · split
      · exact noDepth_ok _
      · simp [NoDepth]
    · simp [NoDepth]
  | flush =>
    simp only [runStmt]
    split
    · exact noDepth_ok _
    · simp [NoDepth]

theorem runStmts_noDepth {H : Host} {ok : Nat → List Value → Prop} (hc : CallNoDepth H ok) :
    ∀ (body : List TStmt) (frame : List Value) (fuel : Fuel),
      (∀ f ∈ stmtCalls body, ∀ vs, ok f vs) → NoDepth (runStmts H frame body fuel)
  | [], _, _, _ => noDepth_ok _
  | s :: rest, frame, fuel, h => by
    simp only [stmtCalls, List.flatMap_cons, List.mem_append, or_imp, forall_and] at h
    exact (runStmt_noDepth hc s fuel (safe_of_calls _ h.1)).andThen fun frame fuel _ =>
      runStmts_noDepth hc rest frame fuel h.2

/-- The branch a `match` takes keeps clear of the bound when both arms do. -/
theorem noDepth_handle {r : Run Value} {onOk : Value → Fuel → Run Value}
    {onErr : ArithError → Fuel → Run Value} (hr : NoDepth r)
    (hok : ∀ v fuel, r = .ok (v, fuel) → NoDepth (onOk v fuel))
    (herr : ∀ e fuel, r = .error (.raised e fuel) → NoDepth (onErr e fuel)) :
    NoDepth (match (motive := Run Value → Run Value) r with
      | .ok (.unit, _) => .error .stuck
      | .ok (v, fuel) => onOk v fuel
      | .error (.raised e fuel) => onErr e fuel
      | .error stop => .error stop) := by
  split
  · simp [NoDepth]
  · exact hok _ _ rfl
  · exact herr _ _ rfl
  · intro he; cases he; exact hr rfl

theorem runBlock_noDepth {H : Host} {ok : Nat → List Value → Prop} (hc : CallNoDepth H ok) :
    ∀ (b : TBlock) (frame : List Value) (errors : List ArithError) (fuel : Fuel),
      (∀ f ∈ b.calls, ∀ vs, ok f vs) → NoDepth (runBlock H b frame errors fuel)
  | .ret body none, frame, _, fuel, h =>
    (runStmts_noDepth hc body frame fuel h).andThen fun _ _ _ => noDepth_ok _
  | .ret body (some e), frame, _, fuel, h => by
    simp only [TBlock.calls, List.mem_append, or_imp, forall_and] at h
    exact (runStmts_noDepth hc body frame fuel h.1).andThen fun _ fuel _ =>
      eval_noDepth hc e fuel (safe_of_calls e h.2)
  | .raise body r, frame, _, fuel, h => by
    refine (runStmts_noDepth hc body frame fuel h).andThen fun _ _ _ => ?_
    split
    · simp [NoDepth]
    · split <;> simp [NoDepth]
  | .handle body f args ok' err, frame, errors, fuel, h => by
    simp only [TBlock.calls, List.mem_append, List.mem_cons, or_imp, forall_and, forall_eq] at h
    refine (runStmts_noDepth hc body frame fuel h.1).andThen fun frame fuel _ => ?_
    refine (evalArgs_noDepth hc args fuel (safe_args_of_calls args h.2.1.2)).andThen
      fun vs fuel _ => ?_
    exact noDepth_handle (hc f vs fuel (h.2.1.1 vs))
      (fun _ _ _ => runBlock_noDepth hc ok' _ _ _ h.2.2.1)
      (fun _ _ _ => runBlock_noDepth hc err _ _ _ h.2.2.2)

/-- A function whose call chains are short enough never reaches the bound. -/
theorem invoke_noDepth {w : World} {tp : List TFunction} :
    ∀ d n (may : Permit) f args fuel, n ≤ d → depthOk tp n f = true →
      NoDepth (invoke w tp d may f args fuel) := by
  intro d
  induction d with
  | zero =>
    intro n _ f _ _ hn ho
    obtain rfl : n = 0 := by omega
    simp [depthOk] at ho
  | succ d ih =>
    intro n may f args fuel hn ho
    cases n with
    | zero => simp [depthOk] at ho
    | succ m =>
      refine (noDepth_call f fuel).andThen fun _ fuel _ => ?_
      simp only [depthOk] at ho
      split at ho
      · contradiction
      · rename_i tf htf
        split
        · refine noDepth_confined (runBlock_noDepth (ok := fun g _ => depthOk tp m g = true)
            (fun g vs fuel hg => ih m _ g vs fuel (by omega) hg) tf.body args [] fuel ?_)
          exact fun g hg _ => List.all_eq_true.mp ho g hg
        · simp [NoDepth]

/-! ## Soundness of the checker -/

theorem numericAt_some {t : Option Width} {ty : Ty} {s : Scalar} (h : numericAt t ty = some s) :
    ty = .scalar s ∧ numeric t s = true := by
  cases ty with
  | unit => simp [numericAt] at h
  | record _ => simp [numericAt] at h
  | scalar s' =>
    simp only [numericAt] at h
    split at h
    · rename_i hi
      cases h
      exact ⟨rfl, hi⟩
    · contradiction

theorem comparedAt_some {c : Cmp} {x y : Option Ty} {dx dy : Ty} {s : Scalar}
    (h : comparedAt c x y dx dy = some s) : s = .bool → ordering c = false := by
  simp only [comparedAt, Option.bind_eq_some_iff] at h
  obtain ⟨ty, _, h⟩ := h
  split at h
  · split at h
    · contradiction
    · rename_i hn
      cases h
      intro hs
      simpa [hs] using hn
  · contradiction

/-- **A float literal's value**: at a float type, it is the pattern `literalBits` gives
the number the spelling denotes, and a value of the type. -/
theorem floatAt_some {t : Option Width} {text : List Nat} {ty : Ty} {x : Scalar × Nat}
    (h : floatAt text ty = some x) : ty = .scalar x.1 ∧ x.1 ≠ .bool ∧ fits t x.1 x.2 = true ∧
      ∃ f l, x.1.kind = .float f ∧ FloatText.readLiteral text = some l ∧
        FloatText.literalBits f l = .ok x.2 := by
  cases ty with
  | unit => simp [floatAt] at h
  | record _ => simp [floatAt] at h
  | scalar s =>
    simp only [floatAt] at h
    split at h
    · contradiction
    · rename_i f hk
      simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
      obtain ⟨l, hl, b, hb, rfl⟩ := h
      have hb : FloatText.literalBits f l = .ok b := by
        cases hr : FloatText.literalBits f l with
        | ok n => rw [hr] at hb; cases hb; rfl
        | error e => rw [hr] at hb; contradiction
      have hv := (ScalarCallsFloats.kind_float hk).2.1
      refine ⟨rfl, ?_, ScalarCallsFloats.fits_pattern hk (FloatText.literalBits_nearest hv hb).1,
        f, l, hk, hl, hb⟩
      rintro rfl
      simp [ScalarCallsFloats.Scalar.kind] at hk

theorem fieldPath_some {w : World} {r : Nat} {path : List Nat} {x : Nat × Ty}
    (h : fieldPath w r path = some x) : locate w (.record r) path = some x := by
  unfold fieldPath at h
  split at h
  · contradiction
  · exact h

/-- The values put in declared order have the declared types. -/
theorem inOrder_typed {S : Scope} {locals : List Ty} {values : List (Nat × Ty × TExpr)}
    (hv : ∀ x ∈ values, HasTy S locals x.2.2 x.2.1) :
    ∀ (fs : Record) (args : TArgs), inOrder values fs = some args →
      HasTys S locals args (fs.map (·.2))
  | [], args, h => by
    simp only [inOrder, Option.some.injEq] at h
    subst h
    exact .nil
  | f :: fs, args, h => by
    simp only [inOrder, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨x, hx, rest, hrest, rfl⟩ := h
    have hp := List.find?_some hx
    simp only [decide_eq_true_eq] at hp
    have hx := hv x (List.mem_of_find?_eq_some hx)
    rw [hp.2] at hx
    exact .cons hx (inOrder_typed hv fs rest hrest)

mutual
  theorem elabExpr_sound {S : Scope} {locals : List Ty} :
      ∀ (e : Expr) (want : Ty) (x : TExpr × Option Int), elabExpr S locals e want = some x →
        HasTy S locals x.1 want
    | .int n, want, x, h => by
      simp only [elabExpr, Option.bind_eq_some_iff] at h
      obtain ⟨s, hs, h⟩ := h
      obtain ⟨rfl, hi⟩ := numericAt_some hs
      split at h
      · rename_i hn
        cases h
        refine .int ?_ hn.2
        rintro rfl
        simp [numeric] at hi
      · contradiction
    | .float text, want, x, h => by
      simp only [elabExpr, Option.map_eq_some_iff] at h
      obtain ⟨y, hy, rfl⟩ := h
      obtain ⟨rfl, hs, hn, _⟩ := floatAt_some (t := S.world.target) hy
      exact .int hs hn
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
      obtain ⟨rfl, hi⟩ := numericAt_some hs
      exact .neg hi (elabExpr_sound e _ y hy)
    | .binary op a b, want, x, h => by
      simp only [elabExpr, Option.bind_eq_some_iff] at h
      obtain ⟨s, hs, h⟩ := h
      obtain ⟨rfl, _⟩ := numericAt_some hs
      split at h
      · rename_i ho
        simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
        obtain ⟨_, _, y, hy, z, hz, c, _, rfl⟩ := h
        exact .binary ho (elabExpr_sound a _ y hy) (elabExpr_sound b _ z hz)
      · contradiction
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
        obtain ⟨hd, hdi⟩ := numericAt_some hdst
        cases hd
        exact .convert (numericAt_some hsrc).2 hdi (elabExpr_sound e _ y hy)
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
          obtain ⟨rfl, hn⟩ := hr
          exact .call hsig hn (elabArgs_sound args _ xs hxs)
        · contradiction
    | .propagate f args, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · contradiction
      · rename_i sig hsig
        split at h
        · rename_i hr
          simp only [Option.map_eq_some_iff] at h
          obtain ⟨xs, hxs, rfl⟩ := h
          obtain ⟨rfl, hc, ho⟩ := hr
          exact .propagate hsig hc ho (elabArgs_sound args _ xs hxs)
        · contradiction
    | .construct r fields, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · rename_i hw
        subst hw
        simp only [Option.bind_eq_some_iff] at h
        obtain ⟨fs, hfs, values, hv, h⟩ := h
        split at h
        · simp only [Option.map_eq_some_iff] at h
          obtain ⟨xs, hxs, rfl⟩ := h
          exact .construct hfs (inOrder_typed (elabFields_sound fs fields values hv) fs xs hxs)
        · contradiction
      · contradiction
    | .field e path, want, x, h => by
      simp only [elabExpr] at h
      split at h
      · simp only [Option.bind_eq_some_iff] at h
        obtain ⟨⟨start, ty⟩, hp, h⟩ := h
        split at h
        · rename_i ht
          simp only [Option.map_eq_some_iff] at h
          obtain ⟨y, hy, rfl⟩ := h
          subst ht
          exact .field (fieldPath_some hp) (elabExpr_sound e _ y hy)
        · contradiction
      · contradiction
  theorem elabArgs_sound {S : Scope} {locals : List Ty} :
      ∀ (args : Args) (tys : List Ty) (xs : TArgs), elabArgs S locals args tys = some xs →
        HasTys S locals xs tys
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
  theorem elabFields_sound {S : Scope} {locals : List Ty} (fs : Record) :
      ∀ (fields : Fields) (values : List (Nat × Ty × TExpr)),
        elabFields S locals fs fields = some values →
        ∀ x ∈ values, HasTy S locals x.2.2 x.2.1
    | .nil, values, h => by
      simp only [elabFields, Option.some.injEq] at h
      subst h
      simp
    | .cons name e rest, values, h => by
      simp only [elabFields, Option.bind_eq_some_iff] at h
      obtain ⟨f, _, _, _, h⟩ := h
      split at h
      · simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
        obtain ⟨y, hy, ys, hys, rfl⟩ := h
        intro x hx
        rcases List.mem_cons.mp hx with rfl | hx
        · exact elabExpr_sound e _ y hy
        · exact elabFields_sound fs rest ys hys x hx
      · contradiction
end

theorem elabStmts_sound {S : Scope} : ∀ (body : List Stmt) (locals : List Ty)
    (r : List TStmt × List Ty), elabStmts S true locals body = some r → StmtsTyped S locals r.1 r.2
  | [], locals, r, h => by
    simp only [elabStmts, Option.some.injEq] at h
    subst h
    exact .nil
  | s :: rest, locals, r, h => by
    simp only [elabStmts, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨x, hx, y, hy, rfl⟩ := h
    have ih := elabStmts_sound rest x.2 y hy
    cases s with
    | bind annotation e =>
      simp only [elabStmt, Option.bind_eq_some_iff] at hx
      obtain ⟨_, _, hx⟩ := hx
      split at hx
      · rename_i hc
        simp only [Option.map_eq_some_iff] at hx
        obtain ⟨z, hz, rfl⟩ := hx
        exact .bind hc.1 (elabExpr_sound e _ z hz) ih
      · contradiction
    | discard e =>
      simp only [elabStmt, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hx
      obtain ⟨_, _, z, hz, rfl⟩ := hx
      exact .discard (elabExpr_sound e _ z hz) ih
    | write i path e =>
      simp only [elabStmt] at hx
      split at hx
      · rename_i r hr
        split at hx
        · rename_i start s hp
          simp only [Option.bind_eq_some_iff] at hx
          obtain ⟨_, _, hx⟩ := hx
          split at hx
          · simp only [Option.map_eq_some_iff] at hx
            obtain ⟨z, hz, rfl⟩ := hx
            exact .write hr (fieldPath_some hp) (elabExpr_sound e _ z hz) ih
          · contradiction
        · contradiction
      · contradiction
    | print e =>
      simp only [elabStmt, Option.bind_eq_some_iff] at hx
      obtain ⟨_, _, hx⟩ := hx
      split at hx
      · simp only [Option.map_eq_some_iff] at hx
        obtain ⟨z, hz, rfl⟩ := hx
        exact .print (elabExpr_sound e _ z hz) ih
      · contradiction
    | line l e =>
      simp only [elabStmt, Option.bind_eq_some_iff] at hx
      obtain ⟨_, _, hx⟩ := hx
      split at hx
      · split at hx
        · rename_i hl
          simp only [Option.map_eq_some_iff] at hx
          obtain ⟨z, hz, rfl⟩ := hx
          exact .line hl (elabExpr_sound e _ z hz) ih
        · contradiction
      · contradiction
    | flush =>
      simp only [elabStmt, Option.some.injEq] at hx
      subst hx
      exact .flush ih

theorem elabBlock_sound {S : Scope} {result : Ty} : ∀ (b : Block) (locals : List Ty) (errors : Nat)
    (x : TBlock), elabBlock S true result b locals errors = some x →
      BlockTyped S result locals errors x
  | .ret body returned, locals, errors, x, h => by
    simp only [elabBlock, Option.bind_eq_some_iff] at h
    obtain ⟨b, hb, h⟩ := h
    have hb := elabStmts_sound body locals b hb
    split at h
    · split at h
      · rename_i hr
        cases h
        exact .unit hb hr
      · contradiction
    · simp only [Option.bind_eq_some_iff] at h
      obtain ⟨_, _, h⟩ := h
      split at h
      · simp only [Option.map_eq_some_iff] at h
        obtain ⟨y, hy, rfl⟩ := h
        exact .value hb (elabExpr_sound _ _ y hy)
      · contradiction
  | .raise body r, locals, errors, x, h => by
    simp only [elabBlock, Option.bind_eq_some_iff] at h
    obtain ⟨b, hb, h⟩ := h
    have hb := elabStmts_sound body locals b hb
    split at h
    · rename_i ht
      split at h
      · cases h
        exact .variant hb ht
      · split at h
        · rename_i hi
          cases h
          exact .bound hb ht hi
        · contradiction
    · contradiction
  | .handle body f args _ ok err, locals, errors, x, h => by
    simp only [elabBlock, Option.bind_eq_some_iff] at h
    obtain ⟨b, hb, h⟩ := h
    have hb := elabStmts_sound body locals b hb
    split at h
    · contradiction
    · rename_i sig hsig
      split at h
      · rename_i hc
        simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
        obtain ⟨xs, hxs, y, hy, z, hz, rfl⟩ := h
        exact .handle hb hsig hc.1 hc.2 (elabArgs_sound args _ xs hxs)
          (elabBlock_sound ok _ _ y hy) (elabBlock_sound err _ _ z hz)
      · contradiction

theorem elabFunction_sound {w : World} {sigs : List Sig} {f : Function} {x : TFunction}
    (h : elabFunction true w sigs f = some x) : FunctionTyped w sigs x ∧ x.sig = f.sig := by
  simp only [elabFunction] at h
  split at h
  · simp only [Option.map_eq_some_iff] at h
    obtain ⟨b, hb, rfl⟩ := h
    exact ⟨elabBlock_sound f.body f.params 0 b hb, rfl⟩
  · contradiction

theorem elabFunctions_sound {w : World} {sigs : List Sig} :
    ∀ (p : List Function) (tp : List TFunction), elabFunctions true w sigs p = some tp →
      tp.map (·.sig) = p.map Function.sig ∧
        ∀ (f : Nat) (tf : TFunction), tp[f]? = some tf → FunctionTyped w sigs tf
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

theorem recordsOk_sound {w : World} (h : recordsOk w = true) : RecordsLaid w := by
  intro r fs hr
  have hlt := (List.getElem?_eq_some_iff.mp hr).1
  have h := List.all_eq_true.mp h r (List.mem_range.mpr hlt)
  simp only [hr] at h
  cases hl : layout w (.record r) with
  | some l => exact ⟨l, rfl⟩
  | none => simp [hl] at h

/-- **An accepted program is typed**, its functions keep their declared
signatures, its records have a layout, its `mut`, `io` and comparison rows are derived, and no
function reaches a call cycle: every chain of calls has at most `maxDepth`
functions. -/
theorem check_sound {w : World} {p : List Function} {tp : List TFunction}
    (h : check w p = some tp) :
    ProgramTyped w tp ∧ tp.map (·.sig) = p.map Function.sig ∧ RecordsLaid w ∧
      (∃ D, MutDerived tp D) ∧ (∃ D, IoDerived tp D) ∧ (∃ C, CmpDerived tp C) ∧
      ∀ f, f < tp.length → recurs tp f = false →
        depthOk tp ScalarCallRecursion.maxDepth f = true := by
  simp only [check, checkWith] at h
  split at h
  · contradiction
  · rename_i hsize
    simp only [Option.bind_eq_some_iff] at h
    obtain ⟨tp', helab, h⟩ := h
    split at h
    · rename_i hd
      cases h
      obtain ⟨hsigs, hty⟩ := elabFunctions_sound p tp helab
      have hrec : recordsOk w = true := by
        cases hr : recordsOk w with
        | true => rfl
        | false => exact absurd (.inr (.inr hr)) hsize
      refine ⟨fun f tf hf => hsigs ▸ hty f tf hf, hsigs, recordsOk_sound hrec, rowsOk_sound hd.2.1,
        rowsOk_sound hd.2.2.1, cmpOk_sound hd.2.2.2.1, fun f hf hr => ?_⟩
      simpa [chainOk, hr] using List.all_eq_true.mp hd.1 f (List.mem_range.mpr hf)
    · contradiction

/-! ## Type soundness -/

theorem checked_run_is_sound {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre w args fn.params = true) (fuel : Fuel) :
    Sound (· ∈ programErrors tp) fn.row.throws fuel (fun v => v.is w fn.result = true)
        (run w tp f args fuel) ∧ (recurs tp f = false → NoDepth (run w tp f args fuel)) := by
  obtain ⟨hty, hsigs, hl, ⟨D, hd⟩, ⟨I, hi⟩, ⟨C, hc⟩, hdepth⟩ := check_sound accepted
  have hsig : (tp.map (·.sig))[f]? = some fn.sig := by rw [hsigs]; simp [hf]
  have hlt : f < tp.length := by
    have := (List.getElem?_eq_some_iff.mp hsig).1
    simpa using this
  exact ⟨invoke_sound hty hl hd hi hc frames .all f fn.sig args fuel
      ⟨.inl rfl, .inl rfl, fun _ => .inl rfl⟩ hsig typed,
    fun hr => invoke_noDepth frames ScalarCallRecursion.maxDepth .all f args fuel
      (by simp [frames]) (hdepth f hlt hr)⟩

/-- **Type soundness of the fragment.** Call any function of an accepted program
with arguments of its parameter types, under any step and call bounds. The run

* returns a value of the declared result type, or
* stops at an arithmetic fault, in a function whose row declares no error, or
* raises an `ArithmeticError`, and then the called function's own row declares
  `throws<ArithmeticError>`: an undeclared error cannot leave it, or
* reaches one of the bounds that were set, or
* reaches the nesting bound, and then the called function reaches a call cycle.

The error of either kind is one that an operation of the program can fault with
or that a `raise ArithmeticError::…` of it names. No other outcome exists: the
run is never stuck, so no error is left unhandled, no field is written and no line
printed under a row that forbids it, no floats are compared under a row that omits the
effect, and every printed value has its rendering. -/
theorem checked_program_is_sound {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre w args fn.params = true) (fuel : Fuel) :
    (∃ v rest, run w tp f args fuel = .ok (v, rest) ∧ v.is w fn.result = true) ∨
      (∃ e, run w tp f args fuel = .error (.fault e) ∧ e ∈ programErrors tp) ∨
      (∃ e rest, run w tp f args fuel = .error (.raised e rest) ∧ fn.row.throws = true ∧
        e ∈ programErrors tp) ∨
      (¬ fuel.Free ∧
        (run w tp f args fuel = .error .steps ∨ run w tp f args fuel = .error .calls)) ∨
      (recurs tp f = true ∧ run w tp f args fuel = .error .depth) := by
  obtain ⟨h, hd⟩ := checked_run_is_sound accepted hf typed fuel
  revert h hd
  match run w tp f args fuel with
  | .ok (v, rest) => exact fun h _ => .inl ⟨v, rest, rfl, h.1⟩
  | .error (.fault e) => exact fun h _ => .inr (.inl ⟨e, rfl, h⟩)
  | .error (.raised e rest) => exact fun h _ => .inr (.inr (.inl ⟨e, rest, rfl, h.1, h.2.1⟩))
  | .error .steps => exact fun h _ => .inr (.inr (.inr (.inl ⟨h, .inl rfl⟩)))
  | .error .calls => exact fun h _ => .inr (.inr (.inr (.inl ⟨h, .inr rfl⟩)))
  | .error .depth =>
    refine fun _ h => .inr (.inr (.inr (.inr ⟨?_, rfl⟩)))
    cases hr : recurs tp f with
    | true => rfl
    | false => exact absurd rfl (h hr)
  | .error .stuck => exact fun h _ => h.elim

/-- **Without the resource bounds** every call of a function that reaches no call
cycle ends: in a value of the declared result type, at a fault, or in a declared
error. -/
theorem checked_program_is_total {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    {args : List Value} (typed : valuesAre w args fn.params = true)
    (acyclic : recurs tp f = false) :
    (∃ v rest, run w tp f args .unlimited = .ok (v, rest) ∧ v.is w fn.result = true) ∨
      (∃ e, run w tp f args .unlimited = .error (.fault e) ∧ e ∈ programErrors tp) ∨
      (∃ e rest, run w tp f args .unlimited = .error (.raised e rest) ∧ fn.row.throws = true ∧
        e ∈ programErrors tp) := by
  rcases checked_program_is_sound accepted hf typed .unlimited with
    h | h | h | ⟨h, _⟩ | ⟨h, _⟩
  · exact .inl h
  · exact .inr (.inl h)
  · exact .inr (.inr h)
  · exact absurd ⟨rfl, rfl⟩ h
  · simp [acyclic] at h

/-- **An undeclared error cannot escape.** No run of a function whose row does
not declare `throws<ArithmeticError>` ends in a raised error. -/
theorem undeclared_error_cannot_escape {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    (undeclared : fn.row.throws = false) {args : List Value}
    (typed : valuesAre w args fn.params = true) (fuel : Fuel) (e : ArithError) (rest : Fuel) :
    run w tp f args fuel ≠ .error (.raised e rest) := by
  intro h
  have hs := (checked_run_is_sound accepted hf typed fuel).1
  rw [h] at hs
  exact absurd hs.1 (by simp [undeclared])

theorem elabFunctions_rows {w : World} {sigs : List Sig} :
    ∀ (p : List Function) (tp : List TFunction), elabFunctions true w sigs p = some tp →
      tp.map (·.row) = p.map (·.row)
  | [], tp, h => by simp only [elabFunctions, Option.some.injEq] at h; subst h; rfl
  | f :: rest, tp, h => by
    simp only [elabFunctions, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨x, hx, xs, hxs, rfl⟩ := h
    simp only [elabFunction] at hx
    split at hx
    · obtain ⟨_, _, rfl⟩ := Option.map_eq_some_iff.mp hx
      simp [elabFunctions_rows rest xs hxs]
    · contradiction

/-- An accepted program's typed functions have the rows it declares. -/
theorem check_rows {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) : tp.map (·.row) = p.map (·.row) := by
  simp only [check, checkWith] at accepted
  split at accepted
  · contradiction
  · obtain ⟨_, helab, h⟩ := Option.bind_eq_some_iff.mp accepted
    split at h
    · cases h; exact elabFunctions_rows p _ helab
    · contradiction

/-- **Undeclared output cannot happen.** A run of a function whose row is there and
does not list `io` writes no line, whatever it calls. The run is not stuck either
(`checked_program_is_sound`): the checker refused every function that would print. -/
theorem undeclared_output_cannot_happen {w : World} {p : List Function} {tp : List TFunction}
    (accepted : check w p = some tp) {f : Nat} {fn : Function} (hf : p[f]? = some fn)
    (undeclared : fn.row.permitsIo = false) (args : List Value) (fuel : Fuel) :
    Quiet fuel (run w tp f args fuel) := by
  have hrows := check_rows accepted
  have h : (tp.map (·.row))[f]? = some fn.row := by rw [hrows]; simp [hf]
  simp only [List.getElem?_map, Option.map_eq_some_iff] at h
  obtain ⟨tf, htf, hr⟩ := h
  exact run_quiet htf (hr ▸ undeclared) args fuel

/-- `g` is called by `f`, directly or through others, or is `f`. -/
inductive Reaches (tp : List TFunction) (f : Nat) : Nat → Prop where
  | self : Reaches tp f f
  | call {g h tg} (hg : Reaches tp f g) (htg : tp[g]? = some tg) (hc : h ∈ tg.body.calls) :
      Reaches tp f h

/-- **An undeclared comparison cannot happen.** Nothing that a function of an accepted
program reaches, itself included, compares floats with an effect its row omits. An
absent row omits both. -/
theorem undeclared_comparison_cannot_happen {w : World} {p : List Function}
    {tp : List TFunction} (accepted : check w p = some tp) {f : Nat} {fn : Function}
    (hf : p[f]? = some fn) {e : Effect} (undeclared : fn.row.compares e = false) {g : Nat}
    {tg : TFunction} (reached : Reaches tp f g) (hg : tp[g]? = some tg) :
    e ∉ tg.body.compares := by
  obtain ⟨_, _, _, _, _, ⟨C, hc⟩, _⟩ := check_sound accepted
  have h : (tp.map (·.row))[f]? = some fn.row := by rw [check_rows accepted]; simp [hf]
  simp only [List.getElem?_map, Option.map_eq_some_iff] at h
  obtain ⟨tf, htf, hr⟩ := h
  have hD : ∀ {g}, Reaches tp f g → C e g = false := by
    intro g hg
    induction hg with
    | self =>
      cases hC : C e f with
      | false => rfl
      | true =>
        have := (hc e f tf htf).2.2 hC
        simp [hr, undeclared] at this
    | @call g h tg _ htg hcall ih =>
      cases hC : C e h with
      | false => rfl
      | true => rw [(hc e g tg htg).2.1 h hcall hC] at ih; exact ih
  intro he
  have := (hc e g tg hg).1 (List.contains_iff_mem.mpr he)
  rw [hD reached] at this
  contradiction

/-! ## The decision the vectors compare -/

/-- The checker's decision, then the outcome of one run under the route's
bounds. The arguments are bare numbers, as the Rust `invoke` takes them. -/
inductive Outcome where
  | refused
  /-- Refused only for a `dec` line of a float, which the compiler accepts. -/
  | outside
  | noEntry
  | badArguments
  | unit
  | value (n : Int)
  | record (leaves : List Int)
  | fault (e : ArithError)
  | raised (e : ArithError)
  | steps
  | calls
  | depth
  | stuck
  deriving DecidableEq, Repr

/-- Bare numbers as values of the parameter types. A record has no bare number. -/
def supply : List Int → List Ty → List Value
  | n :: ns, .scalar s :: tys => .scalar s n :: supply ns tys
  | _ :: ns, _ :: tys => .unit :: supply ns tys
  | _, _ => []

def outcome : Run Value → Outcome
  | .ok (.unit, _) => .unit
  | .ok (.scalar _ n, _) => .value n
  | .ok (.record _ ns, _) => .record ns
  | .error (.fault e) => .fault e
  | .error (.raised e _) => .raised e
  | .error .steps => .steps
  | .error .calls => .calls
  | .error .depth => .depth
  | .error .stuck => .stuck

/-- The program checked in the world `w`, and one run of `entry`. -/
def decideIn (w : World) (program : List Function) (entry : Nat) (arguments : List Int) :
    Outcome :=
  match check w program with
  | none => if (checkWith true w program).isSome then .outside else .refused
  | some tp =>
    match tp[entry]? with
    | none => .noEntry
    | some tf =>
      let args := supply arguments tf.sig.params
      if arguments.length = tf.sig.params.length ∧ valuesAre w args tf.sig.params = true then
        outcome (run w tp entry args .route)
      else .badArguments

/-- **No program is decided `stuck`**, and one is decided `depth` only for an entry
that reaches a call cycle. -/
theorem decideIn_never_stuck (w : World) (program : List Function) (entry : Nat)
    (arguments : List Int) :
    decideIn w program entry arguments ≠ .stuck ∧
      (decideIn w program entry arguments = .depth →
        ∃ tp, check w program = some tp ∧ recurs tp entry = true) := by
  unfold decideIn
  split
  · split <;> simp
  · rename_i tp hc
    split
    · simp
    · rename_i tf htf
      simp only
      split
      · rename_i ha
        obtain ⟨_, hsigs, _⟩ := check_sound hc
        have hsig : (program.map Function.sig)[entry]? = some tf.sig := by
          rw [← hsigs]; simp [htf]
        simp only [List.getElem?_map, Option.map_eq_some_iff] at hsig
        obtain ⟨fn, hfn, hsig⟩ := hsig
        have h := checked_program_is_sound hc hfn (args := supply arguments tf.sig.params)
          (by have := ha.2; rw [← hsig] at this ⊢; exact this) .route
        rcases h with ⟨v, rest, h, _⟩ | ⟨e, h, _⟩ | ⟨e, rest, h, _⟩ | ⟨_, h | h⟩ | ⟨hr, h⟩ <;>
          rw [h]
        · cases v <;> simp [outcome]
        all_goals simp [outcome]
        exact ⟨tp, hc, hr⟩
      · simp

/-- A program without records. -/
structure Case where
  target : Option Width
  program : List Function
  entry : Nat
  arguments : List Int

def decideCase (c : Case) : Outcome := decideIn ⟨c.target, []⟩ c.program c.entry c.arguments

theorem decideCase_never_stuck (c : Case) : decideCase c ≠ .stuck ∧
    (decideCase c = .depth →
      ∃ tp, check ⟨c.target, []⟩ c.program = some tp ∧ recurs tp c.entry = true) :=
  decideIn_never_stuck _ _ _ _

/-! ## The hypotheses are needed, and the statement is not vacuous -/

def i32 : Ty := .scalar .i32
def boolTy : Ty := .scalar .bool

/-- A world without a recorded width or a record. -/
def bare : World := ⟨none, []⟩

/-- `fn inc(x: i32) -> i32 { let y = x + 1; return y; }`, `fn main() -> i32 { return inc(41); }`. -/
def incProgram : List Function :=
  [.fn [i32] i32 [.bind none (.binary .add (.slot 0) (.int 1))] (some (.slot 1)),
   .fn [] i32 [] (some (.call 0 (.cons (.int 41) .nil)))]

theorem inc_is_accepted_and_returns_42 : decideCase ⟨none, incProgram, 1, []⟩ = .value 42 := by
  decide

/-- The same accepted program faults when the argument is the type's maximum. -/
theorem inc_of_the_maximum_faults :
    decideCase ⟨none, incProgram, 0, [2147483647]⟩ = .fault .overflow := by decide

def throwing : Row := .listed true false

/-- `div` raises, `twice` propagates with `?`, and `main` handles both outcomes
with `match` and declares nothing. -/
def raisingProgram : List Function :=
  [⟨throwing, [i32, i32], i32, .ret [] (some (.binary .div (.slot 0) (.slot 1)))⟩,
   ⟨throwing, [i32], i32,
    .ret [.bind none (.propagate 0 (.cons (.int 84) (.cons (.slot 0) .nil)))] (some (.slot 1))⟩,
   ⟨.absent, [i32], i32, .handle [] 1 (.cons (.slot 0) .nil) true
      (.ret [] (some (.slot 1))) (.ret [] (some (.neg (.int 1))))⟩,
   ⟨throwing, [i32], i32, .handle [] 1 (.cons (.slot 0) .nil) false
      (.raise [] (.variant .overflow)) (.raise [] (.bound 0))⟩]

/-- A raised error is propagated, handled, raised again and replaced. -/
theorem raised_errors_travel :
    decideCase ⟨none, raisingProgram, 1, [2]⟩ = .value 42 ∧
      decideCase ⟨none, raisingProgram, 1, [0]⟩ = .raised .divisionByZero ∧
      decideCase ⟨none, raisingProgram, 2, [2]⟩ = .value 42 ∧
      decideCase ⟨none, raisingProgram, 2, [0]⟩ = .value (-1) ∧
      decideCase ⟨none, raisingProgram, 3, [0]⟩ = .raised .divisionByZero ∧
      decideCase ⟨none, raisingProgram, 3, [2]⟩ = .raised .overflow := by decide

/-- `type P { a: i32, b: u8 }`, `type Q { p: P, c: bool }`. -/
def pairs : List Record := [[(0, i32), (1, .scalar .u8)], [(2, .record 0), (3, boolTy)]]

/-- `make` builds a `Q` with its fields in another order, `set` writes a field of
its own copy, and `main` reads the caller's record after the call. -/
def recordProgram : List Function :=
  [.fn [i32] (.record 1) [] (some (.construct 1 (.cons 3 (.bool true) (.cons 2
     (.construct 0 (.cons 1 (.int 7) (.cons 0 (.slot 0) .nil))) .nil)))),
   .fn [.record 1] (.record 1) [.write 0 [2, 0] (.int 9)] (some (.slot 0)),
   .fn [i32] i32 [.bind none (.call 0 (.cons (.slot 0) .nil)),
     .bind none (.call 1 (.cons (.slot 1) .nil))]
     (some (.binary .sub (.field (.slot 1) [2, 0]) (.field (.field (.slot 2) [2]) [0])))]

theorem records_are_values :
    decideIn ⟨none, pairs⟩ recordProgram 0 [5] = .record [5, 7, 1] ∧
      decideIn ⟨none, pairs⟩ recordProgram 2 [5] = .value (-4) := by decide

/-- `make` divides into a field of the record it returns, `pass` propagates it
with `?`, and `main` matches it: the arm reads a field, or the raised error. -/
def throwingRecordProgram : List Function :=
  [⟨throwing, [i32], .record 0, .ret [] (some (.construct 0
     (.cons 0 (.binary .div (.int 84) (.slot 0)) (.cons 1 (.int 7) .nil))))⟩,
   ⟨throwing, [i32], .record 0, .ret [] (some (.propagate 0 (.cons (.slot 0) .nil)))⟩,
   ⟨.absent, [i32], i32, .handle [] 1 (.cons (.slot 0) .nil) true
      (.ret [] (some (.field (.slot 1) [0]))) (.ret [] (some (.neg (.int 1))))⟩]

/-- **A throwing function returns a record** (`W48-QR-RECORD-THROWS-RESULT`), and a
`match` still refuses a `unit` callee, which has no value to bind. -/
theorem throwing_records_travel :
    decideIn ⟨none, pairs⟩ throwingRecordProgram 1 [2] = .record [42, 7] ∧
      decideIn ⟨none, pairs⟩ throwingRecordProgram 1 [0] = .raised .divisionByZero ∧
      decideIn ⟨none, pairs⟩ throwingRecordProgram 2 [2] = .value 42 ∧
      decideIn ⟨none, pairs⟩ throwingRecordProgram 2 [0] = .value (-1) ∧
      decideIn ⟨none, pairs⟩ [⟨throwing, [], .unit, .ret [] none⟩,
        ⟨.absent, [], i32, .handle [] 0 .nil true (.ret [] (some (.int 1)))
          (.ret [] (some (.int 2)))⟩] 1 [] = .refused := by decide

/-- The evaluator does get stuck on terms the checker does not produce: a `bool`
operand of an `i32` addition, an unbound slot, an unknown callee, a wrong
argument count, a `unit` operand, an error a plain call lets through, one a
function without the row raises, one no arm bound, a construction of a value of
another type, a field of another record, a write to a scalar. -/
theorem untyped_terms_get_stuck :
    let run := fun (body : TBlock) =>
      outcome (run ⟨none, pairs⟩ [⟨⟨[], i32, false⟩, .absent, body⟩,
        ⟨⟨[], .unit, false⟩, .absent, .ret [] none⟩,
        ⟨⟨[], i32, true⟩, throwing, .raise [] (.variant .overflow)⟩] 0 [] .unlimited)
    let value := fun (e : TExpr) => run (.ret [] (some e))
    let p : TExpr := .construct 0 (.cons (.int .i32 1) (.cons (.int .u8 1) .nil))
    value (.binary .add .i32 (.bool true) (.int .i32 1)) = .stuck ∧ value (.slot 0) = .stuck ∧
      value (.call 7 .nil) = .stuck ∧ value (.call 1 (.cons (.int .i32 1) .nil)) = .stuck ∧
      value (.neg .i32 (.call 1 .nil)) = .stuck ∧
      value (.call 2 .nil) = .stuck ∧ value (.propagate 2 .nil) = .stuck ∧
      run (.raise [] (.bound 0)) = .stuck ∧
      value (.construct 0 (.cons (.int .i32 1) (.cons (.int .i32 1) .nil))) = .stuck ∧
      value (.field 1 [3] p) = .stuck ∧ value (.field 0 [0] p) = .value 1 ∧
      run (.ret [.bind (.int .i32 1), .write 0 [0] (.int .i32 1)] none) = .stuck := by decide

/-- A write under a row that forbids `mut` is `stuck`, in the function itself or
in a callee, and the same write without the row runs. -/
theorem a_forbidden_write_gets_stuck :
    let p : TExpr := .construct 0 (.cons (.int .i32 1) (.cons (.int .u8 1) .nil))
    let write : TBlock := .ret [.bind p, .write 0 [1] (.int .u8 3)] (some (.field 0 [1] (.slot 0)))
    let u8 : Ty := .scalar .u8
    let run := fun (tp : List TFunction) => outcome (run ⟨none, pairs⟩ tp 0 [] .unlimited)
    let quiet : Row := .listed false false
    run [⟨⟨[], u8, false⟩, .absent, write⟩] = .value 3 ∧
      run [⟨⟨[], u8, false⟩, quiet, write⟩] = .stuck ∧
      run [⟨⟨[], u8, false⟩, quiet, .ret [] (some (.call 1 .nil))⟩,
        ⟨⟨[], u8, false⟩, .absent, write⟩] = .stuck := by decide

/-- A self-call and a mutual call. -/
def selfCall : List Function := [.fn [] i32 [] (some (.call 0 .nil))]
def mutualCall : List Function :=
  [.fn [] i32 [] (some (.call 1 .nil)), .fn [] i32 [] (some (.call 0 .nil))]

set_option maxRecDepth 4000 in
/-- Both are typed programs, and a run of either reaches the nesting bound, so the
soundness statement needs that outcome. -/
theorem recursion_reaches_the_nesting_bound :
    decideCase ⟨none, selfCall, 0, []⟩ = .depth ∧ decideCase ⟨none, mutualCall, 1, []⟩ = .depth := by
  decide

/-- A chain of calls: function `i` calls function `i + 1`, and the last returns 7. -/
def chain (n : Nat) : List Function :=
  (List.range n).map fun i => .fn [] i32 [] (some (if i + 1 = n then .int 7 else .call (i + 1) .nil))

set_option maxRecDepth 20000 in
/-- The longest admitted chain has 64 functions. `scalar_calls_typing_vectors.rs`
checks the same two chains against the compiler. -/
theorem chain_bound :
    decideCase ⟨none, chain 64, 0, []⟩ = .value 7 ∧ decideCase ⟨none, chain 65, 0, []⟩ = .refused := by
  decide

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
      (fun p => (check bare p).isNone) = true := by decide

/-- The step bound is charged before the call bound, and each stops the run. -/
theorem bounds_stop_the_run :
    ((check bare incProgram).map fun tp =>
      [outcome (run bare tp 1 [] ⟨some 5, some 2, [], []⟩),
       outcome (run bare tp 1 [] ⟨some 6, some 2, [], []⟩),
       outcome (run bare tp 1 [] ⟨some 6, some 1, [], []⟩),
       outcome (run bare tp 1 [] ⟨some 0, some 1, [], []⟩)]) =
      some [.steps, .value 42, .calls, .steps] := by decide

end QCore.ScalarCallsTyping

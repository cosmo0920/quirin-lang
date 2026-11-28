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
FB-LEDGER-LOG-ARGUMENT-ORDER (gateway rule 92, route T). C does not sequence a
call's arguments. Route T's base refusal rejects an argument list holding a
call beside another read or call; rule 92's ordered import admits one whose
every operand is read-only: side-effect-free reads, and calls to a getter
whose body is proved read-only (`typed_source::ordering`). This module states:

* the decision over operand kinds (`OperandKind`, `base_admits`,
  `ordered_admits`), its vectors (`kind_vectors`), that it extends the base
  (`ordered_extends_base`) and admits nothing new with an unproved call
  (`ordered_new_only_read_only`);
* order independence: evaluating read-only operands in **any** order leaves
  memory unchanged and gives each operand the value it has in the initial
  memory (`readOnly_any_order`), while one writing operand makes the order
  observable (`writer_breaks_order`);
* the body reading: a getter body built only from parameter references,
  literals, member reads, operators and conditionals leaves memory unchanged
  (`readOnlyBody_preserves`), an assignment, an increment or a call is outside
  it (`readOnlyBody_refuses`), and an assignment or increment does change
  memory (`assign_writes`, `incr_writes`); a getter call whose arguments are
  read-only is itself read-only (`call_operand_readOnly`).

The enclosing call stays an opaque call: nothing here is a claim about its
effect. The Rust/model correspondence and faithful Clang extraction (trust
boundary 28) are premises; exclusive access while the function runs is the
route's existing boundary.
-/
namespace QCore.LogArgumentOrder

/-! ## The decision over operand kinds -/

/-- `typed_source::ordering::OperandKind`. -/
inductive Kind where
  | inert
  | read
  | getter
  | opaque
  deriving DecidableEq, Repr

def isCall : Kind → Bool
  | .getter => true
  | .opaque => true
  | _ => false

def effectful : Kind → Bool
  | .inert => false
  | _ => true

/-- `base_admits`: route T's base refusal (`reject_unsequenced`). -/
def baseAdmits (ks : List Kind) : Bool :=
  !(ks.any isCall) || decide ((ks.filter effectful).length ≤ 1)

/-- `ordered_admits`: the base answer, or every operand read-only. -/
def orderedAdmits (ks : List Kind) : Bool :=
  baseAdmits ks || ks.all (fun k => k != .opaque)

theorem ordered_extends_base (ks : List Kind) (h : baseAdmits ks = true) :
    orderedAdmits ks = true := by
  simp [orderedAdmits, h]

theorem ordered_new_only_read_only (ks : List Kind) (h : orderedAdmits ks = true)
    (hb : baseAdmits ks = false) : ∀ k ∈ ks, k ≠ .opaque := by
  simp only [orderedAdmits, hb, Bool.false_or, List.all_eq_true] at h
  intro k hk
  simpa using h k hk

def kinds : List Kind := [.inert, .read, .getter, .opaque]

/-- The pairs `(a, b)` with the given base and ordered answers, in the Rust
test's enumeration order. -/
def select (base ordered : Bool) : List (Kind × Kind) :=
  (kinds.flatMap fun a => kinds.map fun b => (a, b)).filter fun p =>
    baseAdmits [p.1, p.2] == base && orderedAdmits [p.1, p.2] == ordered

/-- `operand_kind_vectors` in `ledger_log_order.rs`, row for row. -/
theorem kind_vectors :
    select false true = [(.read, .getter), (.getter, .read), (.getter, .getter)] ∧
    select false false =
      [(.read, .opaque), (.getter, .opaque), (.opaque, .read), (.opaque, .getter),
       (.opaque, .opaque)] ∧
    select true false = [] ∧
    (baseAdmits [.inert, .inert, .inert, .inert, .getter, .read, .read] = false ∧
      orderedAdmits [.inert, .inert, .inert, .inert, .getter, .read, .read] = true) ∧
    orderedAdmits [.inert, .inert, .inert, .inert, .getter, .read, .opaque] = false := by
  decide

/-! ## Order independence -/

/-- An operand: from a memory, the memory after it and its value. -/
abbrev Operand (σ α : Type) := σ → σ × α

def ReadOnly {σ α : Type} (o : Operand σ α) : Prop := ∀ m, (o m).1 = m

/-- Evaluate `os` in the order `order` (indices into `os`), threading memory;
each value is tagged with its operand's index. -/
def evalOrder {σ α : Type} (os : List (Operand σ α)) :
    List (Fin os.length) → σ → σ × List (Fin os.length × α)
  | [], m => (m, [])
  | i :: rest, m =>
    let r := os.get i m
    let s := evalOrder os rest r.1
    (s.1, (i, r.2) :: s.2)

/-- Read-only operands in any order: memory is unchanged and operand `i`'s
value is its value in the initial memory, whatever its position. -/
theorem readOnly_any_order {σ α : Type} (os : List (Operand σ α))
    (h : ∀ o ∈ os, ReadOnly o) (order : List (Fin os.length)) (m : σ) :
    evalOrder os order m = (m, order.map fun i => (i, (os.get i m).2)) := by
  induction order with
  | nil => rfl
  | cons i rest ih =>
    have hi : (os.get i m).1 = m := h _ (List.get_mem os i) m
    simp only [evalOrder, hi, ih, List.map_cons]

/-- One writing operand makes the order observable: a counter increment and a
read of it give the read different values in the two orders. -/
def bump : Operand Nat Nat := fun m => (m + 1, 0)
def peek : Operand Nat Nat := fun m => (m, m)

theorem writer_breaks_order :
    (evalOrder [bump, peek] [⟨0, by decide⟩, ⟨1, by decide⟩] 0).2 ≠
      ((evalOrder [bump, peek] [⟨1, by decide⟩, ⟨0, by decide⟩] 0).2.reverse) := by
  decide

theorem peek_readOnly : ReadOnly peek := fun _ => rfl

theorem bump_not_readOnly : ¬ ReadOnly bump := fun h => by
  have := h 0
  simp [bump] at this

/-! ## The getter body reading -/

/-- Memory: object address and field to value. -/
abbrev Mem := Nat → Nat → Nat

def write (m : Mem) (a f v : Nat) : Mem :=
  fun a' f' => if a' = a ∧ f' = f then v else m a' f'

/-- The getter expression forms the reading distinguishes. -/
inductive GExpr where
  | param : Nat → GExpr
  | lit : Nat → GExpr
  | field : GExpr → Nat → GExpr
  | binop : GExpr → GExpr → GExpr
  | cond : GExpr → GExpr → GExpr → GExpr
  | assign : GExpr → Nat → GExpr → GExpr
  | incr : GExpr → Nat → GExpr
  | call : GExpr → GExpr

/-- Evaluation, left to right, with an arbitrary callee for `call`. -/
def eval (ps : List Nat) (callee : Mem → Nat → Mem × Nat) : GExpr → Mem → Mem × Nat
  | .param i, m => (m, ps.getD i 0)
  | .lit n, m => (m, n)
  | .field e f, m =>
    let r := eval ps callee e m
    (r.1, r.1 r.2 f)
  | .binop x y, m =>
    let r := eval ps callee x m
    let s := eval ps callee y r.1
    (s.1, r.2 + s.2)
  | .cond c t e, m =>
    let r := eval ps callee c m
    if r.2 ≠ 0 then eval ps callee t r.1 else eval ps callee e r.1
  | .assign e f v, m =>
    let r := eval ps callee e m
    let s := eval ps callee v r.1
    (write s.1 r.2 f s.2, s.2)
  | .incr e f, m =>
    let r := eval ps callee e m
    (write r.1 r.2 f (r.1 r.2 f + 1), r.1 r.2 f)
  | .call e, m =>
    let r := eval ps callee e m
    callee r.1 r.2

/-- `prove_read_only`'s expression reading. -/
def readOnlyBody : GExpr → Bool
  | .param _ => true
  | .lit _ => true
  | .field e _ => readOnlyBody e
  | .binop x y => readOnlyBody x && readOnlyBody y
  | .cond c t e => readOnlyBody c && readOnlyBody t && readOnlyBody e
  | .assign .. => false
  | .incr .. => false
  | .call _ => false

theorem readOnlyBody_preserves (ps : List Nat) (callee : Mem → Nat → Mem × Nat)
    (e : GExpr) (h : readOnlyBody e = true) (m : Mem) : (eval ps callee e m).1 = m := by
  induction e generalizing m with
  | param _ => rfl
  | lit _ => rfl
  | field e _ ih =>
    simp only [readOnlyBody] at h
    simp only [eval, ih h]
  | binop x y ihx ihy =>
    simp only [readOnlyBody, Bool.and_eq_true] at h
    simp only [eval, ihy h.2, ihx h.1]
  | cond c t e ihc iht ihe =>
    simp only [readOnlyBody, Bool.and_eq_true] at h
    simp only [eval]
    split
    · rw [iht h.1.2, ihc h.1.1]
    · rw [ihe h.2, ihc h.1.1]
  | assign => simp [readOnlyBody] at h
  | incr => simp [readOnlyBody] at h
  | call => simp [readOnlyBody] at h

theorem getter_readOnly (ps : List Nat) (callee : Mem → Nat → Mem × Nat) (e : GExpr)
    (h : readOnlyBody e = true) : ReadOnly (eval ps callee e) :=
  readOnlyBody_preserves ps callee e h

theorem readOnlyBody_refuses (e v : GExpr) (f : Nat) :
    readOnlyBody (.assign e f v) = false ∧ readOnlyBody (.incr e f) = false ∧
      readOnlyBody (.call e) = false :=
  ⟨rfl, rfl, rfl⟩

/-- `ins->f = 1` on a zero memory changes it. -/
theorem assign_writes :
    (eval [0] (fun m _ => (m, 0)) (.assign (.param 0) 0 (.lit 1)) (fun _ _ => 0)).1 0 0 = 1 := by
  decide

/-- `ins->f++` on a zero memory changes it. -/
theorem incr_writes :
    (eval [0] (fun m _ => (m, 0)) (.incr (.param 0) 0) (fun _ _ => 0)).1 0 0 = 1 := by
  decide

/-- A getter call operand: its argument, then its body on the argument's
value. Read-only argument and read-only body make a read-only operand. -/
def callOperand {σ α : Type} (arg : Operand σ Nat) (body : Nat → Operand σ α) : Operand σ α :=
  fun m => body (arg m).2 (arg m).1

theorem call_operand_readOnly {σ α : Type} (arg : Operand σ Nat) (body : Nat → Operand σ α)
    (ha : ReadOnly arg) (hb : ∀ a, ReadOnly (body a)) : ReadOnly (callOperand arg body) := by
  intro m
  simp only [callOperand, hb _ _, ha m]

end QCore.LogArgumentOrder

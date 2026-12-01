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
import QCore.BitCountBuiltins

/-!
# Rule 94's path readings (the K2-BUILTIN-BIT-COUNTS remainder)

The three readings `crates/qcore-c-gateway/src/bit_count_paths.rs` adds to
rule 94's guards; the abstract decision they feed is
`QCore.BitCountBuiltins.decide` (its `Cond.const`, `Cond.unequal` and
`refutes`).

## Constant edges

`Ice` is the integer constant expressions the reader evaluates; `eval` is the
Rust `value` under a target's widths: exact integers, every node's value
representable in its type (`exact`), else no value. `cEval` is C's value of
the same tree (C17 6.3.1.3, 6.5): an unsigned result wraps modulo `2^w`, a
signed result outside its type has none (undefined, or an
implementation-defined conversion no premise fixes). Wherever the reader
gives a value, it is C's (`the_reader_computes_c_s_value`), so the edge it
reads is the edge every execution takes, and the other arm never runs
(`QCore.BitCountBuiltins.refutes_sound`). The target is a parameter:
`sizeof(unsigned long) == 8` is true at `lp64` and false at `llp64`
(`ice_vectors_hold`).

## Xor after inequality

`a ^^^ b = 0` exactly when `a = b` (`xor_eq_zero_iff`): a guard proving
`a ≠ b` for the two operands of `x = a ^ b` proves `x ≠ 0`
(`unequal_is_the_xor_test`: `Cond.unequal`'s value is that of `x ≠ 0`).
That the two operands the guard compared hold the values the xor read (a
stable object, or a load with no store between) is the reader's premise
(trust boundary 28).

## Early exits

`Stmt` is a statement skeleton with C's completions (`Runs`): `return`,
`continue` and `break` complete abruptly, a loop absorbs its body's
`continue` and `break`, a block runs its next statement only after a normal
completion. A statement the reader calls an exit (`alwaysExits`: a jump, or a
block ending in one) never completes normally (`an_exit_never_completes`), so
in a block `S; rest` with `S` an exit, `rest` never runs
(`an_exit_skips_the_rest`): the call after `if (C) S` is reached on `C`'s
false edge only.
-/

namespace QCore.BitCountPaths

/-! ## Constant edges -/

structure Target where
  intW : Nat
  longW : Nat
  llW : Nat
  ptrW : Nat
  deriving Repr

def lp64 : Target := ⟨32, 64, 64, 64⟩
def llp64 : Target := ⟨32, 32, 64, 64⟩

inductive IntTy where
  | int | uint | long | ulong | llong | ullong
  deriving DecidableEq, Repr

def IntTy.width (t : Target) : IntTy → Nat
  | .int | .uint => t.intW
  | .long | .ulong => t.longW
  | .llong | .ullong => t.llW

def IntTy.signed : IntTy → Bool
  | .int | .long | .llong => true
  | _ => false

def IntTy.fits (t : Target) (ty : IntTy) (v : Int) : Bool :=
  if ty.signed then decide (-(2 ^ (ty.width t - 1) : Int) ≤ v ∧ v < 2 ^ (ty.width t - 1))
  else decide (0 ≤ v ∧ v < 2 ^ ty.width t)

/-- The type a `sizeof` reads: a standard integer type, an object pointer,
or any other type (record, array, `_Bool`, …), which the reader refuses. -/
inductive SizeTy where
  | int (ty : IntTy)
  | pointer
  | other
  deriving Repr

def sizeOf (t : Target) : SizeTy → Option Int
  | .int ty => some ((ty.width t / 8 : Nat) : Int)
  | .pointer => some ((t.ptrW / 8 : Nat) : Int)
  | .other => none

inductive Bin where
  | eq | ne | lt | gt | le | ge | land | lor | add | sub | mul
  deriving Repr

def Bin.apply : Bin → Int → Int → Int
  | .eq, a, b => if a = b then 1 else 0
  | .ne, a, b => if a = b then 0 else 1
  | .lt, a, b => if a < b then 1 else 0
  | .gt, a, b => if a > b then 1 else 0
  | .le, a, b => if a ≤ b then 1 else 0
  | .ge, a, b => if a ≥ b then 1 else 0
  | .land, a, b => if a ≠ 0 ∧ b ≠ 0 then 1 else 0
  | .lor, a, b => if a ≠ 0 ∨ b ≠ 0 then 1 else 0
  | .add, a, b => a + b
  | .sub, a, b => a - b
  | .mul, a, b => a * b

/-- An expression tree, each node with the type Clang gave it. -/
inductive Ice where
  | lit (n : Int) (ty : IntTy)
  | sizeof (s : SizeTy) (ty : IntTy)
  | cast (e : Ice) (ty : IntTy)
  | lnot (e : Ice) (ty : IntTy)
  | neg (e : Ice) (ty : IntTy)
  | bin (op : Bin) (l r : Ice) (ty : IntTy)
  /-- An object read, a call or any other node: no constant. -/
  | other
  deriving Repr

/-- The reader keeps a value only when its node's type holds it. -/
def exact (t : Target) (ty : IntTy) (v : Int) : Option Int :=
  if ty.fits t v then some v else none

/-- C converts a value into a node's type: modulo `2^w` into an unsigned
type; into a signed type only when it fits (otherwise undefined or
implementation-defined, which no premise fixes). -/
def conv (t : Target) (ty : IntTy) (v : Int) : Option Int :=
  if ty.signed then (if ty.fits t v then some v else none) else some (v % 2 ^ ty.width t)

/-- The tree's value under a node normalisation. -/
def evalWith (norm : IntTy → Int → Option Int) (t : Target) : Ice → Option Int
  | .lit n ty => norm ty n
  | .sizeof s ty => (sizeOf t s).bind (norm ty)
  | .cast e ty => (evalWith norm t e).bind (norm ty)
  | .lnot e ty => (evalWith norm t e).bind fun v => norm ty (if v = 0 then 1 else 0)
  | .neg e ty => (evalWith norm t e).bind fun v => norm ty (-v)
  | .bin op l r ty =>
      (evalWith norm t l).bind fun a => (evalWith norm t r).bind fun b => norm ty (op.apply a b)
  | .other => none

/-- The Rust `value`. -/
def eval (t : Target) : Ice → Option Int := evalWith (exact t) t

/-- C's value. -/
def cEval (t : Target) : Ice → Option Int := evalWith (conv t) t

theorem exact_is_conv (t : Target) (ty : IntTy) (v w : Int) (h : exact t ty v = some w) :
    conv t ty v = some w := by
  unfold exact at h
  split at h
  · rename_i hf
    simp at h
    subst h
    unfold conv
    cases hs : ty.signed
    · simp only [IntTy.fits, hs, Bool.false_eq_true, ite_false, decide_eq_true_eq] at hf
      simp [Int.emod_eq_of_lt hf.1 hf.2]
    · simp [hf]
  · simp at h

theorem the_reader_computes_c_s_value (t : Target) (e : Ice) :
    ∀ v, eval t e = some v → cEval t e = some v := by
  unfold eval cEval
  induction e with
  | lit n ty => exact fun v h => exact_is_conv t ty n v h
  | sizeof s ty =>
      intro v h
      simp only [evalWith, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨a, ha, hv⟩ := h
      exact ⟨a, ha, exact_is_conv t ty a v hv⟩
  | cast e ty ih =>
      intro v h
      simp only [evalWith, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨a, ha, hv⟩ := h
      exact ⟨a, ih a ha, exact_is_conv t ty a v hv⟩
  | lnot e ty ih =>
      intro v h
      simp only [evalWith, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨a, ha, hv⟩ := h
      exact ⟨a, ih a ha, exact_is_conv t ty _ v hv⟩
  | neg e ty ih =>
      intro v h
      simp only [evalWith, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨a, ha, hv⟩ := h
      exact ⟨a, ih a ha, exact_is_conv t ty _ v hv⟩
  | bin op l r ty ihl ihr =>
      intro v h
      simp only [evalWith, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨a, ha, b, hb, hv⟩ := h
      exact ⟨a, ihl a ha, b, ihr b hb, exact_is_conv t ty _ v hv⟩
  | other => intro v h; simp [evalWith] at h

/-- The edge the reader reads: `none` when it reads no constant. -/
def answer (t : Target) (e : Ice) : String :=
  match eval t e with
  | some v => if v ≠ 0 then "true" else "false"
  | none => "none"

def targetOf : String → Target
  | "LLP64" => llp64
  | _ => lp64

def vectorIce : String → Ice
  | "sizeof(unsigned long long) == 8" =>
      .bin .eq (.sizeof (.int .ullong) .ullong) (.cast (.lit 8 .int) .ullong) .int
  | "sizeof(unsigned long) == 8" =>
      .bin .eq (.sizeof (.int .ulong) .ullong) (.cast (.lit 8 .int) .ullong) .int
  | "sizeof(void *) == 8" =>
      .bin .eq (.sizeof .pointer .ullong) (.cast (.lit 8 .int) .ullong) .int
  | "sizeof(unsigned) == 8" =>
      .bin .eq (.sizeof (.int .uint) .ullong) (.cast (.lit 8 .int) .ullong) .int
  | "0" => .lit 0 .int
  | "!0 && 2 * 4 == 8" =>
      .bin .land (.lnot (.lit 0 .int) .int)
        (.bin .eq (.bin .mul (.lit 2 .int) (.lit 4 .int) .int) (.lit 8 .int) .int) .int
  | "-1 < sizeof(int)" =>
      .bin .lt (.cast (.neg (.lit 1 .int) .int) .ullong) (.sizeof (.int .int) .ullong) .int
  | "sizeof(struct s) == 8" =>
      .bin .eq (.sizeof .other .ullong) (.cast (.lit 8 .int) .ullong) .int
  | "x == 8" => .bin .eq .other (.lit 8 .int) .int
  | "sizeof(_Bool) == 1" =>
      .bin .eq (.sizeof .other .ullong) (.cast (.lit 1 .int) .ullong) .int
  | _ => .other

def iceVectors : List (String × String × String) := [("sizeof(unsigned long long) == 8", "LP64", "true"), ("sizeof(unsigned long long) == 8", "LLP64", "true"), ("sizeof(unsigned long) == 8", "LP64", "true"), ("sizeof(unsigned long) == 8", "LLP64", "false"), ("sizeof(void *) == 8", "LLP64", "true"), ("sizeof(unsigned) == 8", "LP64", "false"), ("0", "LP64", "false"), ("!0 && 2 * 4 == 8", "LP64", "true"), ("-1 < sizeof(int)", "LP64", "none"), ("sizeof(struct s) == 8", "LP64", "none"), ("x == 8", "LP64", "none"), ("sizeof(_Bool) == 1", "LP64", "none")]

theorem ice_vectors_hold :
    iceVectors.all (fun (s, t, a) => answer (targetOf t) (vectorIce s) == a) = true := by
  decide

/-- A constant the reader reads becomes `Cond.const`, whose value is fixed
whatever the object holds: its other edge is refuted. -/
theorem a_read_constant_refutes_its_other_edge (b : Bool) (v : Int) :
    BitCountBuiltins.refutes (.const b) (!b) = true ∧
      BitCountBuiltins.edge v (.const b) = b := by
  cases b <;> simp [BitCountBuiltins.refutes, BitCountBuiltins.edge, BitCountBuiltins.val,
    BitCountBuiltins.bit]

/-! ## Xor after inequality -/

theorem xor_eq_zero_iff (a b : Nat) : a ^^^ b = 0 ↔ a = b := by
  constructor
  · intro h
    have : a ^^^ (a ^^^ b) = a ^^^ 0 := by rw [h]
    rw [← Nat.xor_assoc, Nat.xor_self, Nat.zero_xor, Nat.xor_zero] at this
    exact this.symm
  · intro h
    subst h
    exact Nat.xor_self a

theorem an_unequal_pair_has_a_nonzero_xor (a b : Nat) (h : a ≠ b) : a ^^^ b ≠ 0 :=
  fun hz => h ((xor_eq_zero_iff a b).1 hz)

/-- `Cond.unequal` read at `x = a ^ b`: its value is `a != b`'s. -/
theorem unequal_is_the_xor_test (a b : Nat) :
    BitCountBuiltins.val ((a ^^^ b : Nat) : Int) .unequal = BitCountBuiltins.bit (a != b) := by
  by_cases h : a = b
  · subst h
    simp [BitCountBuiltins.val, Nat.xor_self]
  · have := an_unequal_pair_has_a_nonzero_xor a b h
    have hz : ((a ^^^ b : Nat) : Int) ≠ 0 := by exact_mod_cast this
    have l : (((a ^^^ b : Nat) : Int) != 0) = true := by simpa using hz
    have r : (a != b) = true := by simpa using h
    simp only [BitCountBuiltins.val, l, r]

/-! ## Early exits -/

inductive Stmt where
  | ret | cont | brk | expr | skip
  | seq (s rest : Stmt)
  | loop (body : Stmt)
  | ite (t e : Stmt)
  deriving Repr

inductive Outcome where
  | normal | ret | cont | brk
  deriving DecidableEq, Repr

/-- C's completions of a statement (C17 6.8.6): the possible outcomes. -/
inductive Runs : Stmt → Outcome → Prop where
  | ret : Runs .ret .ret
  | cont : Runs .cont .cont
  | brk : Runs .brk .brk
  | expr : Runs .expr .normal
  | skip : Runs .skip .normal
  | seqNormal {s rest o} : Runs s .normal → Runs rest o → Runs (.seq s rest) o
  | seqAbrupt {s rest o} : Runs s o → o ≠ .normal → Runs (.seq s rest) o
  | loopDone {b} : Runs (.loop b) .normal
  | loopRet {b} : Runs b .ret → Runs (.loop b) .ret
  | iteThen {t e o} : Runs t o → Runs (.ite t e) o
  | iteElse {t e o} : Runs e o → Runs (.ite t e) o

/-- The Rust `always_exits`: a jump, or a block whose last statement is
one; a loop or `if` is not descended. -/
def alwaysExits : Stmt → Bool
  | .ret | .cont | .brk => true
  | .seq _ rest => alwaysExits rest
  | _ => false

theorem an_exit_never_completes {s : Stmt} {o : Outcome} (h : Runs s o) :
    alwaysExits s = true → o ≠ .normal := by
  induction h with
  | ret => intro _; simp
  | cont => intro _; simp
  | brk => intro _; simp
  | expr => intro hx; simp [alwaysExits] at hx
  | skip => intro hx; simp [alwaysExits] at hx
  | seqNormal _ _ _ ihr => intro hx; exact ihr (by simpa [alwaysExits] using hx)
  | seqAbrupt _ hne _ => intro _; exact hne
  | loopDone => intro hx; simp [alwaysExits] at hx
  | loopRet _ _ => intro hx; simp [alwaysExits] at hx
  | iteThen _ _ => intro hx; simp [alwaysExits] at hx
  | iteElse _ _ => intro hx; simp [alwaysExits] at hx

/-- In a block `S; rest` whose `S` is an exit, `rest` never runs: every
completion of the block is one of `S`, and abrupt. -/
theorem an_exit_skips_the_rest {s rest : Stmt} {o : Outcome} (hx : alwaysExits s = true)
    (h : Runs (.seq s rest) o) : Runs s o ∧ o ≠ .normal := by
  cases h with
  | seqNormal hs _ => exact absurd rfl (an_exit_never_completes hs hx)
  | seqAbrupt hs hne => exact ⟨hs, hne⟩

def vectorStmt : String → Stmt
  | "return" => .ret
  | "continue" => .cont
  | "break" => .brk
  | "block_ending_continue" => .seq .expr .cont
  | "block_ending_inner_loop" => .seq .expr (.loop .cont)
  | "block_ending_if" => .seq .expr (.ite .ret .skip)
  | "empty_block" => .skip
  | _ => .expr

def exitVectors : List (String × Bool) := [("return", true), ("continue", true), ("break", true), ("block_ending_continue", true), ("block_ending_inner_loop", false), ("block_ending_if", false), ("empty_block", false), ("expression", false)]

theorem exit_vectors_hold :
    exitVectors.all (fun (s, x) => alwaysExits (vectorStmt s) == x) = true := by
  decide

theorem the_path_tables_are_counted :
    iceVectors.length = 12 ∧ exitVectors.length = 8 := by
  decide

end QCore.BitCountPaths

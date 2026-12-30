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

namespace QCore.CountedLoopFirstIteration

/-! Card `COUNTED-LOOP-CONSTANT-FIRST-ITERATION`: suppressing the impossible
zero-iteration entry exit of a `for` loop whose constant initialization and
constant bound statically satisfy its controlling expression.

For `for (INIT; COND; INC) BODY`, C11 §6.8.5.3 evaluates `INIT` once and then
evaluates `COND` before executing `BODY`. Previously `legacy_cfg_builder.rs`
connected `INIT` to the shared loop header `[body_entry, continuation]`, so
even `for (i = 0; i < 2; i++)` carried a zero-iteration exit edge to
`continuation`. On FQ-27 (`LOOP-NULL-STORE-AFTER-RELEASE`), that impossible
zero-iteration path reported a provisional `Unsafe` leak on a nullable owned
pointer released inside the loop.

This module mirrors `crates/qcore-c-gateway/src/counted_loop_first_iteration.rs`
and the `Statement::For` arm of `legacy_cfg_builder.rs`:
1. The integer-type, range, and signedness predicate `firstIterationHolds`
   (refusing unknown types, rank < 3, out-of-range constants, and any
   negative-with-unsigned combination where C11 usual arithmetic conversions
   wrap modulo `2^W`).
2. Soundness of C11 integer conversion and comparison for any LP64/LLP64
   width `≥ 32` when `comparisonSafe` holds.
3. Conservativity, exactness, and non-vacuity of the CFG transformation:
   the entry edge skips only the unreachable zero-iteration exit (`n = 0`),
   keeps every positive-iteration trace (`n ≥ 1`), and leaves every unproven
   loop byte-for-byte unchanged.
-/

/-- Declared integer type class (`typed_field_access::IntegerClass`).
`rank`: 1 = `signed/unsigned char`, 2 = `short`, 3 = `int`, 4 = `long`,
5 = `long long`. -/
structure IntegerClass where
  signed : Bool
  rank : Nat
  deriving DecidableEq, Repr

/-- A parsed decimal integer literal (`counted_loop_first_iteration::IntLiteral`). -/
structure IntLiteral where
  value : Int
  unsignedSuffix : Bool
  deriving DecidableEq, Repr

/-- Relational or equality comparison operator (`counted_loop_first_iteration::RelOp`). -/
inductive RelOp where
  | lt
  | le
  | gt
  | ge
  | eq
  | ne
  deriving DecidableEq, Repr

/-- Flip operands: `a <op> b` iff `b <op.flip> a`. -/
def RelOp.flip : RelOp → RelOp
  | .lt => .gt
  | .le => .ge
  | .gt => .lt
  | .ge => .le
  | .eq => .eq
  | .ne => .ne

/-- Exact mathematical integer comparison. -/
def RelOp.eval (op : RelOp) (lhs rhs : Int) : Bool :=
  match op with
  | .lt => decide (lhs < rhs)
  | .le => decide (lhs ≤ rhs)
  | .gt => decide (rhs < lhs)
  | .ge => decide (rhs ≤ lhs)
  | .eq => decide (lhs = rhs)
  | .ne => decide (lhs ≠ rhs)

/-- Operand flip preserves comparison truth for all integers. -/
theorem relOp_flip_eval (op : RelOp) (a b : Int) :
    op.flip.eval a b = op.eval b a := by
  cases op with
  | lt => rfl
  | le => rfl
  | gt => rfl
  | ge => rfl
  | eq => simp [RelOp.flip, RelOp.eval, eq_comm]
  | ne => simp [RelOp.flip, RelOp.eval, ne_comm]

/-- Maximum admitted constant magnitude (`i32::MAX = 2_147_483_647`). -/
def maxSafe : Int := 2147483647

/-- Whether an integer lies in `[-maxSafe, maxSafe]`. -/
def inSafeRange (v : Int) : Bool :=
  decide (-maxSafe ≤ v) && decide (v ≤ maxSafe)

/-- Whether converting `start` into `cls` and comparing against `bound` under
C11 §6.3.1.8 usual arithmetic conversions is free of truncation and modulo
wraparound on every LP64/LLP64 target (where rank ≥ 3 has width ≥ 32). -/
def comparisonSafe (cls : IntegerClass) (start bound : IntLiteral) : Bool :=
  decide (3 ≤ cls.rank) &&
  inSafeRange start.value &&
  inSafeRange bound.value &&
  ((decide (0 ≤ start.value) && decide (0 ≤ bound.value)) ||
   (cls.signed && !start.unsignedSuffix && !bound.unsignedSuffix))

/-- The core decision predicate (`counted_loop_first_iteration::first_iteration_holds`). -/
def firstIterationHolds
    (cls : Option IntegerClass) (start : IntLiteral) (op : RelOp) (bound : IntLiteral) : Bool :=
  match cls with
  | none => false
  | some c => comparisonSafe c start bound && op.eval start.value bound.value

/-! ### Fail-closed refusal boundaries -/

/-- Unknown or rejected index type (e.g. `volatile`, `_Atomic`, pointer,
float, plain `char`, undeclared global) is always refused. -/
theorem none_type_refused (start : IntLiteral) (op : RelOp) (bound : IntLiteral) :
    firstIterationHolds none start op bound = false := rfl

/-- Narrow integer ranks (`signed/unsigned char`, `short`) are refused. -/
theorem narrow_rank_refused
    (cls : IntegerClass) (h : cls.rank < 3)
    (start : IntLiteral) (op : RelOp) (bound : IntLiteral) :
    firstIterationHolds (some cls) start op bound = false := by
  have hle : ¬ (3 ≤ cls.rank) := by omega
  simp [firstIterationHolds, comparisonSafe, hle]

/-- A negative constant with an unsigned index type is refused (modulo wrap). -/
theorem negative_unsigned_index_refused
    (cls : IntegerClass) (hUnsigned : cls.signed = false)
    (start : IntLiteral) (op : RelOp) (bound : IntLiteral)
    (hNeg : start.value < 0 ∨ bound.value < 0) :
    firstIterationHolds (some cls) start op bound = false := by
  rcases hNeg with hs | hb
  · have hns : ¬ (0 ≤ start.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hUnsigned, hns]
  · have hnb : ¬ (0 ≤ bound.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hUnsigned, hnb]

/-- A negative constant when either literal carries an unsigned suffix is refused. -/
theorem negative_unsigned_literal_refused
    (cls : IntegerClass) (start : IntLiteral) (op : RelOp) (bound : IntLiteral)
    (hSuf : start.unsignedSuffix = true ∨ bound.unsignedSuffix = true)
    (hNeg : start.value < 0 ∨ bound.value < 0) :
    firstIterationHolds (some cls) start op bound = false := by
  rcases hNeg with hs | hb <;> rcases hSuf with hsu | hbu
  · have hns : ¬ (0 ≤ start.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hns, hsu]
  · have hns : ¬ (0 ≤ start.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hns, hbu]
  · have hnb : ¬ (0 ≤ bound.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hnb, hsu]
  · have hnb : ¬ (0 ≤ bound.value) := by omega
    simp [firstIterationHolds, comparisonSafe, hnb, hbu]

/-- A false entry condition (e.g. `i = 2; i < 2`) is always refused. -/
theorem false_entry_condition_refused
    (cls : Option IntegerClass) (start : IntLiteral) (op : RelOp) (bound : IntLiteral)
    (hFalse : op.eval start.value bound.value = false) :
    firstIterationHolds cls start op bound = false := by
  cases cls with
  | none => rfl
  | some c => simp [firstIterationHolds, hFalse]

/-! ### C11 representation soundness (32-bit+ rank `int` and above) -/

/-- A value fits in a 32-bit signed `int` (`[-2^31, 2^31 - 1]`). -/
def fitsSigned32 (v : Int) : Prop := -2147483648 ≤ v ∧ v ≤ 2147483647

/-- A value fits in a 32-bit unsigned `unsigned int` (`[0, 2^32 - 1]`). -/
def fitsUnsigned32 (v : Int) : Prop := 0 ≤ v ∧ v ≤ 4294967295

/-- When `comparisonSafe` holds, both `start.value` and `bound.value` fit in
`cls`'s 32-bit+ C11 representation without truncation or wraparound, and if
either operand is negative then both operands and the common type are signed. -/
theorem comparisonSafe_preserves_values
    (cls : IntegerClass) (start bound : IntLiteral)
    (h : comparisonSafe cls start bound = true) :
    (fitsSigned32 start.value ∧ fitsSigned32 bound.value) ∧
    (cls.signed = false → fitsUnsigned32 start.value ∧ fitsUnsigned32 bound.value) := by
  unfold comparisonSafe inSafeRange maxSafe at h
  simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq, Bool.not_eq_true',
    and_assoc] at h
  rcases h with ⟨_, hsLo, hsHi, hbLo, hbHi, hSign⟩
  refine ⟨⟨⟨by omega, by omega⟩, ⟨by omega, by omega⟩⟩, ?_⟩
  intro hUnsigned
  rcases hSign with ⟨hs0, hb0⟩ | ⟨hSigned, _, _⟩
  · exact ⟨⟨by omega, by omega⟩, ⟨by omega, by omega⟩⟩
  · rw [hUnsigned] at hSigned
    cases hSigned

/-! ### CFG trace model (mirroring `ConstantDoWhile`) -/

/-- A trace: the sequence of resource-relevant atoms an execution performs. -/
abbrev Trace := List Nat

/-- `repeatTrace body n` is `n` back-to-back executions of the body. -/
def repeatTrace (body : Trace) : Nat → Trace
  | 0 => []
  | n + 1 => body ++ repeatTrace body n

@[simp] theorem repeatTrace_zero (body : Trace) : repeatTrace body 0 = [] := rfl

@[simp] theorem repeatTrace_one (body : Trace) : repeatTrace body 1 = body := by
  simp [repeatTrace]

/-- The old `for` CFG: `init` jumps to the shared `header` with successors
`[body_entry, continuation]`, admitting `n ≥ 0` iterations (`n = 0` is the
zero-iteration exit). -/
def OldForAdmits (body t : Trace) : Prop :=
  ∃ n, t = repeatTrace body n

/-- The new `for` CFG: when `guaranteed = true`, `init` jumps to an entry
header whose only successor is `body_entry`, admitting `n ≥ 1` iterations;
when `guaranteed = false`, the CFG is unchanged (`n ≥ 0`). -/
def NewForAdmits (guaranteed : Bool) (body t : Trace) : Prop :=
  match guaranteed with
  | true => ∃ n, 0 < n ∧ t = repeatTrace body n
  | false => OldForAdmits body t

/-- Conservativity (Hard Invariant #1): every path the new CFG admits was
already admitted by the old CFG. Suppressing the zero-iteration exit can only
withdraw impossible-path diagnostics and can never manufacture one. -/
theorem suppressing_zero_iteration_only_removes_paths
    (guaranteed : Bool) (body t : Trace) (h : NewForAdmits guaranteed body t) :
    OldForAdmits body t := by
  cases guaranteed with
  | true =>
    rcases h with ⟨n, _, ht⟩
    exact ⟨n, ht⟩
  | false => exact h

/-- Every unproven loop keeps precisely the CFG it had. -/
theorem unproven_loop_is_unchanged (body t : Trace) :
    NewForAdmits false body t ↔ OldForAdmits body t := Iff.rfl

/-- Every positive-iteration trace (`n ≥ 1`) is preserved for every `guaranteed`. -/
theorem every_positive_iteration_kept
    (guaranteed : Bool) (body : Trace) (n : Nat) (hn : 0 < n) :
    NewForAdmits guaranteed body (repeatTrace body n) := by
  cases guaranteed with
  | true => exact ⟨n, hn, rfl⟩
  | false => exact ⟨n, rfl⟩

/-- The old CFG always admits the zero-iteration empty trace `[]`. -/
theorem old_for_admits_zero_iterations (body : Trace) :
    OldForAdmits body [] := ⟨0, rfl⟩

/-- When `guaranteed = true` and the body is non-empty, the zero-iteration
trace `[]` is excluded. -/
theorem zero_iteration_excluded_when_guaranteed
    {body : Trace} (h : body ≠ []) :
    ¬ NewForAdmits true body [] := by
  rintro ⟨n, hn, hEq⟩
  cases n with
  | zero => omega
  | succ k =>
    simp [repeatTrace] at hEq
    exact h hEq.1

/-- Non-vacuity: the removed zero-iteration path is real. -/
theorem removed_zero_iteration_path_is_real {body : Trace} (h : body ≠ []) :
    ∃ t, OldForAdmits body t ∧ ¬ NewForAdmits true body t :=
  ⟨[], old_for_admits_zero_iterations body, zero_iteration_excluded_when_guaranteed h⟩

/-! ### CFG entry and back-edge successor lists (`legacy_cfg_builder.rs`) -/

/-- Entry successors after `init`: `[bodyEntry]` when guaranteed,
`[bodyEntry, continuation]` otherwise. -/
def entrySuccessors (guaranteed : Bool) (bodyEntry continuation : Nat) : List Nat :=
  match guaranteed with
  | true => [bodyEntry]
  | false => [bodyEntry, continuation]

/-- Back-edge header successors after `increment`: always `[bodyEntry, continuation]`. -/
def backEdgeSuccessors (bodyEntry continuation : Nat) : List Nat :=
  [bodyEntry, continuation]

/-- A guaranteed first iteration has no zero-iteration exit edge on entry. -/
theorem guaranteed_entry_has_no_exit_edge
    {bodyEntry continuation : Nat} (h : bodyEntry ≠ continuation) :
    continuation ∉ entrySuccessors true bodyEntry continuation := by
  simp [entrySuccessors, Ne.symm h]

/-- An unproven loop keeps both entry successors in order. -/
theorem unproven_entry_keeps_both_successors (bodyEntry continuation : Nat) :
    entrySuccessors false bodyEntry continuation = [bodyEntry, continuation] := rfl

/-- The back-edge header always retains the loop exit to `continuation`. -/
theorem back_edge_always_keeps_exit (bodyEntry continuation : Nat) :
    continuation ∈ backEdgeSuccessors bodyEntry continuation := by
  simp [backEdgeSuccessors]

/-- Entry successors never grow: edge-level conservativity. -/
theorem entry_successors_never_grow
    (guaranteed : Bool) (bodyEntry continuation node : Nat)
    (h : node ∈ entrySuccessors guaranteed bodyEntry continuation) :
    node ∈ entrySuccessors false bodyEntry continuation := by
  cases guaranteed <;> simp_all [entrySuccessors]

/-! ### Concrete FQ-27 witnesses -/

/-- `int i; for (i = 0; i < 2; i++)` is guaranteed to enter. -/
theorem fq27_for_lt_two_guaranteed :
    firstIterationHolds (some ⟨true, 3⟩) ⟨0, false⟩ .lt ⟨2, false⟩ = true := by decide

/-- `int i; for (i = 0; i <= 1; i++)` is guaranteed to enter. -/
theorem fq27_for_le_one_guaranteed :
    firstIterationHolds (some ⟨true, 3⟩) ⟨0, false⟩ .le ⟨1, false⟩ = true := by decide

/-- `int i; for (i = 2; i < 2; i++)` is refused (zero iterations). -/
theorem fq27_for_false_entry_refused :
    firstIterationHolds (some ⟨true, 3⟩) ⟨2, false⟩ .lt ⟨2, false⟩ = false := by decide

/-- `unsigned int i; for (i = -1; i < 2; i++)` is refused (wraps to `UINT_MAX`). -/
theorem fq27_for_unsigned_neg_refused :
    firstIterationHolds (some ⟨false, 3⟩) ⟨-1, false⟩ .lt ⟨2, false⟩ = false := by decide

end QCore.CountedLoopFirstIteration

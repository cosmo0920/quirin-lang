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
import QCore.BitCountEntryPremise
import QCore.BitCountPaths

/-!
# Bit-count builtin fail-closed conformance (card `K2-BUILTIN-BIT-COUNTS`, rule 94)

Formalizes the end-to-end conformance surface for card `K2-BUILTIN-BIT-COUNTS`
beside `QCore.BitCountBuiltins`, `QCore.BitCountEntryPremise`, and
`QCore.BitCountPaths` (`crates/qcore-c-gateway/src/bit_count_builtins.rs` and
`crates/qcore-c-gateway/src/bit_count_paths.rs`).

## Scope

GCC and Clang define `__builtin_clz`, `__builtin_ctz`, `__builtin_clzl`,
`__builtin_ctzl`, `__builtin_clzll`, and `__builtin_ctzll` with **undefined
behavior when their operand is zero**. Under the obligation-bearing user
decision (option (a), gateway rule 94):

1. **Four-value verdict lattice (`§L21.2`)**: `Safe < Pending < Unknown < Unsafe`
   and monotone join (`joinVerdict`). `Unknown` never joins to `Safe`; `Unsafe`
   dominates.
2. **Builtin zero-UB semantics vs. total pure bitwise loop**:
   Every `BitCountBuiltin` (`clz`, `ctz`, `clzl`, `ctzl`, `clzll`, `ctzll`) is
   undefined (`none`) at `x = 0` and defined for `x ≠ 0`. By contrast, a pure C
   loop/bitwise bit-count (`pureBitwiseClz`, `pureBitwiseCtz`, `pureLog2Floor`)
   is total and defined at every `x : Nat`, including `x = 0`.
3. **Fail-closed refusal of undischarged builtin sites**:
   Unguarded calls, `assert(val != 0)` under `NDEBUG` (`((void)0)`), zero
   literals, wrong-edge guards, mutated/unstable operands, narrowed operands
   (such as `(U32)val` on 64-bit `val` in `LZ4_NbCommonBytes`), `x == K`
   (`K ≠ 0`) guards, unstripped `__builtin_expect` / call-backed xor operands
   (as in `find_match_length`), and unguarded callers of closed entry-premise
   helpers all stay `Unknown` (never `Safe`).
4. **Whole-body refusal for mixed bodies**:
   Joining every site in a function (`evalK2Function`) ensures that a body
   mixing a guarded builtin site with an unguarded builtin site stays `Unknown`
   (never `Safe`), while preserving custody leak detection (`Unsafe`).
5. **Positive controls & runtime soundness**:
   - A rule-94 guarded builtin site (e.g., `log2_floor`'s ternary
     `n == 0 ? -1 : 31 ^ __builtin_clz(n)`) certifies `Safe`, and any matching
     runtime value is guaranteed defined (`guardedBuiltin_safe_implies_defined`).
   - A pure C bitwise loop with clean custody certifies `Safe` without any
     builtin UB obligation, while omitting resource release still produces
     `Unsafe`.
-/

namespace QCore.K2BuiltinBitCounts

open QCore.BitCountBuiltins
open QCore.BitCountEntryPremise

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Four-value verdict lattice `Safe < Pending < Unknown < Unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_never_safe (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinVerdict_left_unknown_never_safe (b : Verdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinVerdict_unsafe_dominates_left (b : Verdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

theorem joinVerdict_unsafe_dominates_right (a : Verdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

/-! ## 2. Bit-count builtins (UB at 0) vs. pure C bitwise loops (total) -/

/-- The six GCC/Clang bit-count compiler builtins in `bit_count_builtins::BUILTINS`. -/
inductive BitCountBuiltin where
  | clz
  | ctz
  | clzl
  | ctzl
  | clzll
  | ctzll
  deriving DecidableEq, Repr

/-- Direction (leading vs. trailing) of a bit-count builtin. -/
def BitCountBuiltin.kind : BitCountBuiltin → BitCountBuiltins.Kind
  | .clz | .clzl | .clzll => .clz
  | .ctz | .ctzl | .ctzll => .ctz

/-- Runtime semantics of a bit-count builtin: undefined (`none`) at `x = 0`. -/
def evalBuiltin (op : BitCountBuiltin) (w x : Nat) : Option Nat :=
  BitCountBuiltins.eval op.kind w x

theorem builtin_undefined_at_zero (op : BitCountBuiltin) (w : Nat) :
    evalBuiltin op w 0 = none := by
  cases op <;> simp [evalBuiltin, BitCountBuiltin.kind, BitCountBuiltins.undefined_at_zero]

theorem builtin_defined_off_zero (op : BitCountBuiltin) (w x : Nat) (hx : x ≠ 0) :
    (evalBuiltin op w x).isSome = true := by
  cases op <;> simp [evalBuiltin, BitCountBuiltin.kind, BitCountBuiltins.defined_off_zero _ _ _ hx]

/-- Pure C bitwise leading-zero count for width `w`: total on all `x : Nat`,
returning `w` when `x = 0` (no UB at zero). -/
def pureBitwiseClz (w x : Nat) : Nat :=
  if x = 0 then w else w - 1 - Nat.log2 x

/-- Pure C bitwise trailing-zero count for width `w`: total on all `x : Nat`,
returning `w` when `x = 0` (no UB at zero). -/
def pureBitwiseCtz (w x : Nat) : Nat :=
  if x = 0 then w else BitCountBuiltins.trailing w x

/-- Pure C bitwise `log2_floor`: total on all `x : Nat`, returning `-1` when
`x = 0` and `Int.ofNat (Nat.log2 x)` otherwise. -/
def pureLog2Floor (x : Nat) : Int :=
  if x = 0 then -1 else Int.ofNat (Nat.log2 x)

theorem pureBitwiseClz_zero (w : Nat) : pureBitwiseClz w 0 = w := by
  simp [pureBitwiseClz]

theorem pureBitwiseCtz_zero (w : Nat) : pureBitwiseCtz w 0 = w := by
  simp [pureBitwiseCtz]

theorem pureLog2Floor_zero : pureLog2Floor 0 = -1 := by
  simp [pureLog2Floor]

/-- Pure bitwise `clz` agrees with `evalBuiltin` on every nonzero operand. -/
theorem pureBitwiseClz_agrees_off_zero (w x : Nat) (hx : x ≠ 0) :
    evalBuiltin .clz w x = some (pureBitwiseClz w x) := by
  simp [evalBuiltin, BitCountBuiltin.kind, BitCountBuiltins.eval,
    BitCountBuiltins.count, pureBitwiseClz, hx]

/-- Pure bitwise `ctz` agrees with `evalBuiltin` on every nonzero operand. -/
theorem pureBitwiseCtz_agrees_off_zero (w x : Nat) (hx : x ≠ 0) :
    evalBuiltin .ctz w x = some (pureBitwiseCtz w x) := by
  simp [evalBuiltin, BitCountBuiltin.kind, BitCountBuiltins.eval,
    BitCountBuiltins.count, pureBitwiseCtz, hx]

/-! ## 3. Conformance decision model for `K2-BUILTIN-BIT-COUNTS` -/

/-- Abstract call/site shapes exercised by `K2-BUILTIN-BIT-COUNTS`. -/
inductive CallShape where
  /-- Unguarded `__builtin_c{l,t}z{,l,ll}(x)` (including `assert(x != 0)` under `NDEBUG`). -/
  | unguardedBuiltin (op : BitCountBuiltin)
  /-- Zero literal `__builtin_c{l,t}z{,l,ll}(0u)`. -/
  | zeroLiteralBuiltin (op : BitCountBuiltin)
  /-- Wrong-edge guard (`if (x == 0) __builtin_clz(x)`). -/
  | wrongEdgeBuiltin (op : BitCountBuiltin)
  /-- Operand written/mutated in the function (`Reason.unstable`). -/
  | mutatedOperandBuiltin (op : BitCountBuiltin)
  /-- Narrowed operand (`(U32)val` on 64-bit `val`, `Reason.operand`). -/
  | narrowedOperandBuiltin (op : BitCountBuiltin)
  /-- Guard `x == K` (`K ≠ 0`), outside rule 94's closed guard vocabulary. -/
  | nonzeroConstEqGuardBuiltin (op : BitCountBuiltin)
  /-- Guard under `__builtin_expect` or call-backed xor operand (`find_match_length`). -/
  | unstrippedExpectBuiltin (op : BitCountBuiltin)
  /-- Named-object builtin site checked by rule 94's `BitCountBuiltins.decide`. -/
  | guardedBuiltin (op : BitCountBuiltin) (facts : BitCountBuiltins.SiteFacts)
  /-- Call to a helper evaluated under `BitCountEntryPremise.decideEntry` with caller actual facts. -/
  | premisedCalleeCall
      (calleeFacts : BitCountBuiltins.SiteFacts)
      (formal : Option Nat)
      (closed : Bool)
      (actualFacts : BitCountBuiltins.SiteFacts)
  /-- Pure C loop/bitwise bit-count (total, no compiler builtin call). -/
  | pureBitwiseLoop
  deriving Repr

/-- Per-site verdict under rule 94 (`K2-BUILTIN-BIT-COUNTS`). -/
def evalK2Call : CallShape → Verdict
  | .unguardedBuiltin _ => .unknown
  | .zeroLiteralBuiltin _ => .unknown
  | .wrongEdgeBuiltin _ => .unknown
  | .mutatedOperandBuiltin _ => .unknown
  | .narrowedOperandBuiltin _ => .unknown
  | .nonzeroConstEqGuardBuiltin _ => .unknown
  | .unstrippedExpectBuiltin _ => .unknown
  | .guardedBuiltin _ facts =>
      match BitCountBuiltins.decide facts with
      | .ok () => .safe
      | .error _ => .unknown
  | .premisedCalleeCall calleeFacts formal closed actualFacts =>
      match BitCountEntryPremise.decideEntry calleeFacts formal closed with
      | .ok .admit => .safe
      | .ok (.premise _) =>
          match BitCountBuiltins.decide actualFacts with
          | .ok () => .safe
          | .error _ => .unknown
      | .error _ => .unknown
  | .pureBitwiseLoop => .safe

/-- Resource custody outcome for the enclosing function. -/
inductive CustodyOutcome where
  | clean
  | leak
  deriving DecidableEq, Repr

/-- Verdict contribution of custody analysis. -/
def custodyVerdict : CustodyOutcome → Verdict
  | .clean => .safe
  | .leak => .unsafe_

/-- Function-level verdict: join every site verdict with the custody verdict. -/
def evalK2Function (sites : List CallShape) (custody : CustodyOutcome) : Verdict :=
  sites.foldl (fun acc s => joinVerdict acc (evalK2Call s)) (custodyVerdict custody)

/-! ## 4. Fail-closed refusal theorems -/

theorem unguarded_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.unguardedBuiltin op) = .unknown ∧
      evalK2Call (.unguardedBuiltin op) ≠ .safe := by
  simp [evalK2Call]

theorem zero_literal_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.zeroLiteralBuiltin op) = .unknown ∧
      evalK2Call (.zeroLiteralBuiltin op) ≠ .safe := by
  simp [evalK2Call]

theorem wrong_edge_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.wrongEdgeBuiltin op) = .unknown := by
  simp [evalK2Call]

theorem mutated_operand_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.mutatedOperandBuiltin op) = .unknown := by
  simp [evalK2Call]

theorem narrowed_operand_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.narrowedOperandBuiltin op) = .unknown := by
  simp [evalK2Call]

theorem nonzero_const_eq_guard_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.nonzeroConstEqGuardBuiltin op) = .unknown := by
  simp [evalK2Call]

theorem unstripped_expect_builtin_stays_unknown (op : BitCountBuiltin) :
    evalK2Call (.unstrippedExpectBuiltin op) = .unknown := by
  simp [evalK2Call]

theorem refused_guarded_builtin_stays_unknown
    (op : BitCountBuiltin) (facts : BitCountBuiltins.SiteFacts) (r : BitCountBuiltins.Reason)
    (h : BitCountBuiltins.decide facts = .error r) :
    evalK2Call (.guardedBuiltin op facts) = .unknown := by
  simp [evalK2Call, h]

theorem open_linkage_unguarded_helper_stays_unknown
    (calleeFacts actualFacts : BitCountBuiltins.SiteFacts) (formal : Option Nat)
    (h : BitCountBuiltins.decide calleeFacts = .error .unguarded) :
    evalK2Call (.premisedCalleeCall calleeFacts formal false actualFacts) = .unknown := by
  simp [evalK2Call, BitCountEntryPremise.decideEntry, h]

theorem premised_callee_unguarded_caller_stays_unknown
    (calleeFacts actualFacts : BitCountBuiltins.SiteFacts) (formal : Option Nat) (k : Nat)
    (r : BitCountBuiltins.Reason)
    (hcallee : BitCountEntryPremise.decideEntry calleeFacts formal true = .ok (.premise k))
    (hactual : BitCountBuiltins.decide actualFacts = .error r) :
    evalK2Call (.premisedCalleeCall calleeFacts formal true actualFacts) = .unknown := by
  simp [evalK2Call, hcallee, hactual]

/-! ## 5. Positive controls and function-level monotonicity -/

theorem pure_bitwise_loop_certifies_safe :
    evalK2Call .pureBitwiseLoop = .safe := rfl

theorem pure_bitwise_function_clean_is_safe :
    evalK2Function [.pureBitwiseLoop] .clean = .safe := rfl

theorem pure_bitwise_function_leak_is_unsafe :
    evalK2Function [.pureBitwiseLoop] .leak = .unsafe_ := rfl

private theorem foldl_joinVerdict_safe_iff (sites : List CallShape) (init : Verdict) :
    sites.foldl (fun acc s => joinVerdict acc (evalK2Call s)) init = .safe ↔
      init = .safe ∧ ∀ s ∈ sites, evalK2Call s = .safe := by
  induction sites generalizing init with
  | nil => simp
  | cons s rest ih =>
      simp only [List.foldl_cons, ih, joinVerdict_safe_iff, List.mem_cons]
      constructor
      · rintro ⟨⟨hinit, hs⟩, hrest⟩
        refine ⟨hinit, ?_⟩
        intro t ht
        rcases ht with rfl | hmem
        · exact hs
        · exact hrest t hmem
      · rintro ⟨hinit, hall⟩
        exact ⟨⟨hinit, hall s (Or.inl rfl)⟩, fun t ht => hall t (Or.inr ht)⟩

/-- Function-level soundness: `evalK2Function sites custody = .safe` iff custody
is `.clean` and every site in `sites` independently certifies `.safe`. -/
theorem safe_function_iff (sites : List CallShape) (custody : CustodyOutcome) :
    evalK2Function sites custody = .safe ↔
      custody = .clean ∧ ∀ s ∈ sites, evalK2Call s = .safe := by
  unfold evalK2Function
  rw [foldl_joinVerdict_safe_iff]
  cases custody <;> simp [custodyVerdict]

/-- Whole-body refusal: any unguarded builtin site in `sites` prevents the
function from certifying `Safe`, even when other sites are guarded. -/
theorem any_unguarded_site_prevents_safe
    (sites : List CallShape) (custody : CustodyOutcome) (op : BitCountBuiltin)
    (hmem : CallShape.unguardedBuiltin op ∈ sites) :
    evalK2Function sites custody ≠ .safe := by
  intro hsafe
  have hall := (safe_function_iff sites custody).mp hsafe
  have hsite := hall.2 (.unguardedBuiltin op) hmem
  simp [evalK2Call] at hsite

/-- Custody leak preservation: a custody leak always dominates the function
verdict as `Unsafe`, regardless of bit-count sites. -/
private theorem foldl_joinVerdict_unsafe (sites : List CallShape) :
    sites.foldl (fun acc s => joinVerdict acc (evalK2Call s)) .unsafe_ = .unsafe_ := by
  induction sites with
  | nil => rfl
  | cons s rest ih =>
      simp only [List.foldl_cons, joinVerdict_unsafe_dominates_left, ih]

theorem custody_leak_preserved (sites : List CallShape) :
    evalK2Function sites .leak = .unsafe_ :=
  foldl_joinVerdict_unsafe sites

/-! ## 6. Runtime soundness bridge to `QCore.BitCountBuiltins` -/

/-- A runtime operand `v : Nat` satisfies every guard on `facts`. -/
def runtimeMatchesFacts (v : Nat) (facts : BitCountBuiltins.SiteFacts) : Prop :=
  ∀ g ∈ facts.guards,
    match g with
    | .expression c e => BitCountBuiltins.edge (Int.ofNat v) c = e
    | .branch c e => facts.structured = true → BitCountBuiltins.edge (Int.ofNat v) c = e
    | .earlyExit c => facts.structured = true → BitCountBuiltins.edge (Int.ofNat v) c = false

/-- Every `guardedBuiltin` site that certifies `Safe` evaluates to a defined
result (`isSome = true`) at any matching runtime value `v`. -/
theorem guardedBuiltin_safe_implies_defined
    (op : BitCountBuiltin) (facts : BitCountBuiltins.SiteFacts) (w v : Nat)
    (hsafe : evalK2Call (.guardedBuiltin op facts) = .safe)
    (hmatch : runtimeMatchesFacts v facts) :
    (evalBuiltin op w v).isSome = true := by
  simp only [evalK2Call] at hsafe
  cases hd : BitCountBuiltins.decide facts with
  | error e => simp [hd] at hsafe
  | ok u =>
      cases u
      have hadm := (BitCountBuiltins.admitted_exactly_when facts).mp hd
      rcases hadm with href | ⟨_, _, g, hg, hdis⟩
      · rw [List.any_eq_true] at href
        rcases href with ⟨g, hg, hgr⟩
        have hmg := hmatch g hg
        cases g with
        | expression c e =>
            exact absurd hmg (BitCountBuiltins.refutes_sound c e (Int.ofNat v) hgr)
        | branch c e =>
            simp only [BitCountBuiltins.Guard.refutes, Bool.and_eq_true] at hgr
            exact absurd (hmg hgr.1) (BitCountBuiltins.refutes_sound c e (Int.ofNat v) hgr.2)
        | earlyExit c =>
            simp only [BitCountBuiltins.Guard.refutes, Bool.and_eq_true] at hgr
            exact absurd (hmg hgr.1) (BitCountBuiltins.refutes_sound c false (Int.ofNat v) hgr.2)
      · have hmg := hmatch g hg
        have hvne : Int.ofNat v ≠ 0 := by
          cases g with
          | expression c e =>
              exact BitCountBuiltins.proves_sound c e (Int.ofNat v) hdis hmg
          | branch c e =>
              simp only [BitCountBuiltins.Guard.discharges, Bool.and_eq_true] at hdis
              exact BitCountBuiltins.proves_sound c e (Int.ofNat v) hdis.2 (hmg hdis.1)
          | earlyExit c =>
              simp only [BitCountBuiltins.Guard.discharges, Bool.and_eq_true] at hdis
              exact BitCountBuiltins.proves_sound c false (Int.ofNat v) hdis.2 (hmg hdis.1)
        have hvn : v ≠ 0 := fun hz => hvne (by simp [hz])
        exact builtin_defined_off_zero op w v hvn

/-! ## 7. Concrete conformance witness -/

private def log2FloorTernaryFacts : BitCountBuiltins.SiteFacts :=
  { namedOperand := true
    stable := true
    structured := true
    guards := [.expression (.cmp .eq .read .zero) false] }

private def unguardedSiteFacts : BitCountBuiltins.SiteFacts :=
  { namedOperand := true
    stable := true
    structured := true
    guards := [] }

theorem concrete_k2_builtin_bit_counts_witness :
    evalK2Call (.unguardedBuiltin .clz) = .unknown ∧
      evalK2Call (.unguardedBuiltin .ctz) = .unknown ∧
      evalK2Call (.unguardedBuiltin .clzll) = .unknown ∧
      evalK2Call (.unguardedBuiltin .ctzll) = .unknown ∧
      evalK2Call (.zeroLiteralBuiltin .clz) = .unknown ∧
      evalK2Call (.wrongEdgeBuiltin .clz) = .unknown ∧
      evalK2Call (.mutatedOperandBuiltin .clz) = .unknown ∧
      evalK2Call (.narrowedOperandBuiltin .ctz) = .unknown ∧
      evalK2Call (.nonzeroConstEqGuardBuiltin .clz) = .unknown ∧
      evalK2Call (.unstrippedExpectBuiltin .ctzll) = .unknown ∧
      evalK2Call (.guardedBuiltin .clz log2FloorTernaryFacts) = .safe ∧
      evalK2Call (.premisedCalleeCall unguardedSiteFacts (some 0) true unguardedSiteFacts) = .unknown ∧
      evalK2Call (.premisedCalleeCall unguardedSiteFacts (some 0) true log2FloorTernaryFacts) = .safe ∧
      evalK2Function [.guardedBuiltin .clz log2FloorTernaryFacts, .unguardedBuiltin .ctz] .clean = .unknown ∧
      evalK2Function [.pureBitwiseLoop] .clean = .safe ∧
      evalK2Function [.pureBitwiseLoop] .leak = .unsafe_ := by
  decide

end QCore.K2BuiltinBitCounts

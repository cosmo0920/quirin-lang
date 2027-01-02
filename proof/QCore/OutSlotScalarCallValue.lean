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
# Fail-closed boundary for out-slot scalar stores with call-valued pointers or values (card `OUT-SLOT-SCALAR-CALL-VALUE`)

Models the fail-closed boundary implemented across:
* `crates/qcore-c-gateway/src/legacy_classify.rs` (rule 10k(5): scalar store
  named for an out slot),
* `crates/qcore-c-gateway/src/typed_access_path.rs` (`StatementIndex` /
  `path`: `CallExpr` is never an admitted pointer base, and `CallExpr` RHS is
  not admitted under rule 10k(5)'s empty `opaque_calls`),
* `crates/qcore-c-gateway/src/legacy_effective_type.rs` (rule 11r(7):
  `Frame::spares` keys only `ParmVarDecl` formals other than pointer out-slot
  formals with a non-character integer or enumeration lvalue type under
  `strict_aliasing_in_force`), and
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (refused-write frame
  poisoning of sanctioned out slots unless disjoint or spared under rule 11r(7)).

## What this proves

1. **Call-valued RHS refused (`call_valued_rhs_refused`,
   `macro_local_call_value_never_safe`):** a scalar store whose RHS is a call
   (such as librdkafka's `int64_t *_vp = dstptr; *_vp = be64toh(_v);`) is not
   admitted by rule 10k(5) and stays an `Unknown` out-slot refusal.
2. **Call-valued pointer base refused (`call_result_pointer_refused`,
   `call_result_pointer_never_spares_out_slot`,
   `call_result_pointer_body_never_safe`):** a scalar store through a pointer
   obtained from a call (`*get_ptr() = 1;` or `int *p = get_ptr(); *p = 1;`)
   alongside a bound out slot `*out = alloc()` is refused and never spares
   `*out`, so the body never certifies `Safe`.
3. **Macro-local pointer alongside a bound out slot (`macro_local_plain_scalar_never_spares_out_slot`,
   `macro_local_alongside_out_slot_never_safe`):** because rule 11r(7) keys
   only `ParmVarDecl` formals, a store through a local pointer `VarDecl` never
   spares a bound pointer out slot `*out` and keeps the body `Unknown`.
4. **Positive control (`plain_formal_wide_scalar_admitted_and_safe`):** a
   plain direct non-character integer or enumeration scalar store into a
   distinct formal (`int *flag`) alongside `*out = alloc()` under strict
   aliasing is admitted, spares `*out`, and certifies `Safe` when all other
   obligations discharge.
5. **Converse soundness (`safe_requires_admitted_and_spared`) and fail-closed
   verdict composition (`verdict_join_unknown_never_safe`):** `Safe` requires
   both statement admission and out-slot sparing, and joining an `Unknown`
   refusal with any verdict never yields `Safe`.

## What this is not

A model of the gateway's classification and sparing decisions, not of full C
semantics. Faithful Clang AST extraction of `ParmVarDecl` vs `VarDecl`,
`CallExpr` nodes, lvalue types, and `-fno-strict-aliasing` flags are review
premises (trust boundary 28).
-/

namespace QCore.OutSlotScalarCallValue

/-- Four-value QCore verdict (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | Safe
  | Pending
  | Unknown
  | Unsafe
  deriving DecidableEq, Repr

def verdictRank : Verdict → Nat
  | .Safe => 0
  | .Pending => 1
  | .Unknown => 2
  | .Unsafe => 3

/-- Fail-closed verdict join (`Safe < Pending < Unknown < Unsafe`). -/
def verdictJoin (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

/-- Origin of the pointer base `B` in a store `*B = V`. -/
inductive StoreBase where
  | distinctFormal
  | outSlotFormal
  | macroLocalAlias
  | callResultPointer
  | freshLocalHeap
  deriving DecidableEq, Repr

/-- Lvalue type of `*B` read by Clang. -/
inductive LValueType where
  | wideInteger
  | character
  | pointer
  | other
  deriving DecidableEq, Repr

/-- Right-hand side expression `V` of `*B = V`. -/
inductive RhsKind where
  | plainScalar
  | callValue (contracted : Bool)
  | pointerValue
  deriving DecidableEq, Repr

/-- Rule 10k(5) classification outcome for a store `*B = V`. -/
inductive StoreDecision where
  | admitScalarFrame
  | refuseOutSlot
  deriving DecidableEq, Repr

def isScalarLValue : LValueType → Bool
  | .wideInteger => true
  | .character => true
  | .pointer => false
  | .other => false

/-- Rule 10k(5) statement classification:
admits a typed scalar store only when the RHS is a plain scalar (no call, no
pointer value), the lvalue type is scalar, and the base is neither a
call-result pointer nor the pointer out-slot formal itself. -/
def classifyOutSlotStore (base : StoreBase) (ltype : LValueType) (rhs : RhsKind) :
    StoreDecision :=
  match base, rhs with
  | .callResultPointer, _ => .refuseOutSlot
  | .outSlotFormal, _ => .refuseOutSlot
  | _, .callValue _ => .refuseOutSlot
  | _, .pointerValue => .refuseOutSlot
  | _, .plainScalar =>
    if isScalarLValue ltype then .admitScalarFrame else .refuseOutSlot

/-- Whether an admitted scalar store spares a bound pointer out slot `*out`
from its refused-write frame (`legacy_transfer.rs` + `legacy_effective_type.rs`):
* a fresh local heap allocation is disjoint from caller out slots;
* under `strictAliasing`, a non-character integer/enum store through a distinct
  `ParmVarDecl` formal spares `*out` under rule 11r(7) (`effective-type:`);
* every other base (including `macroLocalAlias` `VarDecl`s and
  `callResultPointer`s) and every character/pointer/other store poisons `*out`. -/
def sparesBoundOutSlot (strictAliasing : Bool) (base : StoreBase) (ltype : LValueType)
    (rhs : RhsKind) : Bool :=
  match classifyOutSlotStore base ltype rhs with
  | .refuseOutSlot => false
  | .admitScalarFrame =>
    match base with
    | .freshLocalHeap => true
    | .distinctFormal => strictAliasing && decide (ltype = .wideInteger)
    | .outSlotFormal => false
    | .macroLocalAlias => false
    | .callResultPointer => false

/-- Body-level verdict for a function containing a bound pointer out slot
`*out = alloc()` alongside a store `*base = rhs`. -/
def outSlotBodyVerdict (strictAliasing : Bool) (base : StoreBase) (ltype : LValueType)
    (rhs : RhsKind) (otherObligationsDischarged : Bool) : Verdict :=
  match classifyOutSlotStore base ltype rhs with
  | .refuseOutSlot => .Unknown
  | .admitScalarFrame =>
    if sparesBoundOutSlot strictAliasing base ltype rhs && otherObligationsDischarged then
      .Safe
    else
      .Unknown

/-! ## Fail-closed refusal theorems -/

theorem call_valued_rhs_refused (base : StoreBase) (ltype : LValueType) (contracted : Bool) :
    classifyOutSlotStore base ltype (.callValue contracted) = .refuseOutSlot := by
  cases base <;> rfl

theorem call_result_pointer_refused (ltype : LValueType) (rhs : RhsKind) :
    classifyOutSlotStore .callResultPointer ltype rhs = .refuseOutSlot := by
  cases rhs <;> rfl

theorem pointer_rhs_refused (base : StoreBase) (ltype : LValueType) :
    classifyOutSlotStore base ltype .pointerValue = .refuseOutSlot := by
  cases base <;> rfl

theorem out_slot_formal_scalar_route_refused (ltype : LValueType) (rhs : RhsKind) :
    classifyOutSlotStore .outSlotFormal ltype rhs = .refuseOutSlot := by
  cases rhs <;> rfl

theorem call_result_pointer_never_spares_out_slot (strict : Bool) (ltype : LValueType)
    (rhs : RhsKind) :
    sparesBoundOutSlot strict .callResultPointer ltype rhs = false := by
  simp [sparesBoundOutSlot, call_result_pointer_refused]

theorem call_result_pointer_body_never_safe (strict : Bool) (ltype : LValueType)
    (rhs : RhsKind) (ok : Bool) :
    outSlotBodyVerdict strict .callResultPointer ltype rhs ok = .Unknown := by
  simp [outSlotBodyVerdict, call_result_pointer_refused]

theorem macro_local_call_value_never_safe (strict : Bool) (ltype : LValueType)
    (contracted : Bool) (ok : Bool) :
    outSlotBodyVerdict strict .macroLocalAlias ltype (.callValue contracted) ok = .Unknown := by
  simp [outSlotBodyVerdict, call_valued_rhs_refused]

theorem macro_local_plain_scalar_never_spares_out_slot (strict : Bool) (ltype : LValueType)
    (rhs : RhsKind) :
    sparesBoundOutSlot strict .macroLocalAlias ltype rhs = false := by
  cases rhs <;> cases ltype <;> simp [sparesBoundOutSlot, classifyOutSlotStore, isScalarLValue]

theorem macro_local_alongside_out_slot_never_safe (strict : Bool) (ltype : LValueType)
    (rhs : RhsKind) (ok : Bool) :
    outSlotBodyVerdict strict .macroLocalAlias ltype rhs ok = .Unknown := by
  cases rhs <;> cases ltype <;>
    simp [outSlotBodyVerdict, sparesBoundOutSlot, classifyOutSlotStore, isScalarLValue]

theorem character_store_never_spares_formal (strict : Bool) (rhs : RhsKind) :
    sparesBoundOutSlot strict .distinctFormal .character rhs = false := by
  cases rhs <;> simp [sparesBoundOutSlot, classifyOutSlotStore, isScalarLValue]

theorem no_strict_aliasing_never_spares_formal (ltype : LValueType) (rhs : RhsKind) :
    sparesBoundOutSlot false .distinctFormal ltype rhs = false := by
  cases rhs <;> cases ltype <;> simp [sparesBoundOutSlot, classifyOutSlotStore, isScalarLValue]

/-! ## Positive control and converse soundness theorems -/

theorem plain_formal_wide_scalar_admitted :
    classifyOutSlotStore .distinctFormal .wideInteger .plainScalar = .admitScalarFrame := by
  rfl

theorem plain_formal_wide_scalar_admitted_and_safe :
    outSlotBodyVerdict true .distinctFormal .wideInteger .plainScalar true = .Safe := by
  rfl

theorem fresh_local_heap_scalar_admitted_and_safe (strict : Bool) (ltype : LValueType)
    (hscalar : isScalarLValue ltype = true) :
    outSlotBodyVerdict strict .freshLocalHeap ltype .plainScalar true = .Safe := by
  cases ltype <;> simp_all [outSlotBodyVerdict, sparesBoundOutSlot, classifyOutSlotStore, isScalarLValue]

theorem safe_requires_admitted_and_spared (strict : Bool) (base : StoreBase)
    (ltype : LValueType) (rhs : RhsKind) (ok : Bool)
    (hsafe : outSlotBodyVerdict strict base ltype rhs ok = .Safe) :
    classifyOutSlotStore base ltype rhs = .admitScalarFrame ∧
      sparesBoundOutSlot strict base ltype rhs = true ∧
      ok = true := by
  unfold outSlotBodyVerdict at hsafe
  cases hc : classifyOutSlotStore base ltype rhs with
  | refuseOutSlot => simp [hc] at hsafe
  | admitScalarFrame =>
    simp only [hc] at hsafe
    by_cases hsp : sparesBoundOutSlot strict base ltype rhs && ok
    · simp only [Bool.and_eq_true] at hsp
      exact ⟨rfl, hsp.1, hsp.2⟩
    · simp [hsp] at hsafe

/-! ## Fail-closed verdict composition -/

theorem verdict_join_unknown_never_safe_left (v : Verdict) :
    verdictJoin .Unknown v ≠ .Safe := by
  cases v <;> decide

theorem verdict_join_unknown_never_safe_right (v : Verdict) :
    verdictJoin v .Unknown ≠ .Safe := by
  cases v <;> decide

end QCore.OutSlotScalarCallValue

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

import QCore.CrossUnitSummary

/-!
# Sound narrow admission of zero-parameter no-prototype calls (rule 40)

Card **LINK-STANDING-NO-PROTOTYPE-ZERO-PARAMETERS** (C11 6.7.6.3p14 &
6.5.2.2p6).

Rule 40 (`QCore.CrossUnitSummary`) compares Clang's canonical type of a
cross-unit callee in the caller unit and in the home unit (`typeAgrees`).
Previously, any `FunctionNoProtoType` was refused as unavailable.

C11 6.7.6.3p14 states that an empty parameter list in a function definition
specifies that the function has no parameters, and C11 6.5.2.2p6 makes a call
to an unprototyped function defined when the argument count matches the
parameter count (with no default argument promotions needed for 0 arguments).

This module formalises the narrow sound admission implemented in
`crates/qcore-c-gateway/src/link_call_type.rs` (`read_home`, `read_caller`,
`agree`):

1. Both units have `FunctionNoProtoType` with equal canonical return types
   and equal function attributes (including calling convention), and every
   tagged record named in the return type has compatible layouts.
2. The home unit contains a single body-bearing definition of the function
   with zero parameters (`ParmVarDecl` count = 0).
3. Every reference to the function in the caller unit is a direct
   zero-argument call (`name()`), with no non-zero-argument calls and no
   address taken / indirect uses.

Every case outside this narrow class (mixed prototype / no-prototype, missing
or multi-parameter home definition, non-zero-argument call, address taken,
mismatched return type or attributes, or incompatible record layout) fails
closed.
-/

namespace QCore.LinkStandingNoProtoZeroParams

open QCore.CrossUnitSummary

/-- Canonical signature of a prototyped function (`FunctionProtoType`). -/
structure ProtoSig where
  returnType : String
  params : List String
  attributes : String
  deriving DecidableEq, Repr

/-- Canonical signature of an unprototyped function (`FunctionNoProtoType`). -/
structure NoProtoSig where
  returnType : String
  attributes : String
  deriving DecidableEq, Repr

/-- A reference to an unprototyped function in the caller translation unit. -/
inductive CallerUse where
  /-- A direct call `name(arg_1, ..., arg_n)` with `n` arguments. -/
  | directCall (argCount : Nat)
  /-- Any use outside a direct call (address taken `&f`, function-to-pointer
  decay `p = f`, callback argument `g(f)`, return `return f`, etc.). -/
  | addressTaken
  deriving DecidableEq, Repr

/-- The home unit's reading of a callee (`read_home` in `link_call_type.rs`). -/
inductive HomeReading where
  | proto (sig : ProtoSig)
  | noProto (sig : NoProtoSig) (hasSingleDefinition : Bool) (paramCount : Nat)
  | unavailable
  deriving DecidableEq, Repr

/-- The caller unit's reading of a callee (`read_caller` in `link_call_type.rs`). -/
inductive CallerReading where
  | proto (sig : ProtoSig)
  | noProto (sig : NoProtoSig) (uses : List CallerUse)
  | unavailable
  deriving DecidableEq, Repr

/-- Canonical comparison key with disjoint tags for prototyped (`fn(...)`)
and zero-parameter no-prototype (`fn-noproto-0(...)`) signatures. -/
inductive CanonicalKey where
  | proto (sig : ProtoSig)
  | noProtoZero (sig : NoProtoSig)
  deriving DecidableEq, Repr

/-- Single caller reference check: only a direct zero-argument call is
admissible under C11 6.5.2.2p6. -/
def callerUseAdmissible : CallerUse → Bool
  | .directCall 0 => true
  | .directCall (_ + 1) => false
  | .addressTaken => false

/-- Caller-side check: every reference to the unprototyped callee in the
caller unit is a direct zero-argument call (no address taken). -/
def callerUsesAdmissible (uses : List CallerUse) : Bool :=
  uses.all callerUseAdmissible

/-- Home-side reading (`link_call_type::read_home`). -/
def readHome : HomeReading → Option CanonicalKey
  | .proto sig => some (.proto sig)
  | .noProto sig true 0 => some (.noProtoZero sig)
  | .noProto _ _ _ => none
  | .unavailable => none

/-- Caller-side reading (`link_call_type::read_caller`). -/
def readCaller : CallerReading → Option CanonicalKey
  | .proto sig => some (.proto sig)
  | .noProto sig uses =>
    if callerUsesAdmissible uses then some (.noProtoZero sig) else none
  | .unavailable => none

/-- Extended rule 40 type agreement (`link_call_type::agree` signature check),
built directly on `QCore.CrossUnitSummary.typeAgrees`. -/
def extendedTypeAgrees (caller : CallerReading) (home : HomeReading) : Bool :=
  QCore.CrossUnitSummary.typeAgrees (readCaller caller) (readHome home)

/-- Layout status of a tagged record in one translation unit. -/
inductive RecordLayout where
  | incomplete
  | complete (digest : String)
  | ambiguous
  deriving DecidableEq, Repr

/-- Compatibility of one named record's layout across caller and home units
(`link_call_type::agree` record loop). -/
def recordLayoutAgrees (caller home : RecordLayout) : Bool :=
  match caller, home with
  | .ambiguous, _ => false
  | _, .ambiguous => false
  | .complete left, .complete right => decide (left = right)
  | _, _ => true

/-- Full agreement: signature agreement plus compatibility of every named
record in the signature (including return-type records of no-prototype
functions). -/
def fullTypeAgrees (caller : CallerReading) (home : HomeReading)
    (records : List (RecordLayout × RecordLayout)) : Bool :=
  extendedTypeAgrees caller home &&
    records.all (fun pair => recordLayoutAgrees pair.1 pair.2)

/-! ### Characterization and soundness theorems -/

theorem callerUseAdmissible_iff (u : CallerUse) :
    callerUseAdmissible u = true ↔ u = .directCall 0 := by
  cases u with
  | directCall n =>
    cases n with
    | zero => simp [callerUseAdmissible]
    | succ k => simp [callerUseAdmissible]
  | addressTaken => simp [callerUseAdmissible]

theorem callerUsesAdmissible_iff (uses : List CallerUse) :
    callerUsesAdmissible uses = true ↔ ∀ u ∈ uses, u = .directCall 0 := by
  unfold callerUsesAdmissible
  rw [List.all_eq_true]
  constructor
  · intro h u hu
    exact (callerUseAdmissible_iff u).1 (h u hu)
  · intro h u hu
    exact (callerUseAdmissible_iff u).2 (h u hu)

/-- Backward compatibility: two prototyped readings agree iff their canonical
prototype signatures are equal. -/
theorem proto_agrees_iff (cSig hSig : ProtoSig) :
    extendedTypeAgrees (.proto cSig) (.proto hSig) = true ↔ cSig = hSig := by
  simp [extendedTypeAgrees, readCaller, readHome, QCore.CrossUnitSummary.typeAgrees]

/-- Exact characterization of the zero-parameter no-prototype admission
(C11 6.7.6.3p14 & 6.5.2.2p6). -/
theorem noProto_zero_param_agrees_iff (cSig hSig : NoProtoSig)
    (uses : List CallerUse) (hasSingleDef : Bool) (paramCount : Nat) :
    extendedTypeAgrees (.noProto cSig uses) (.noProto hSig hasSingleDef paramCount) = true ↔
      cSig = hSig ∧ hasSingleDef = true ∧ paramCount = 0 ∧
        ∀ u ∈ uses, u = .directCall 0 := by
  cases hasSingleDef with
  | false =>
    simp [extendedTypeAgrees, readCaller, readHome, QCore.CrossUnitSummary.typeAgrees]
  | true =>
    cases paramCount with
    | zero =>
      unfold extendedTypeAgrees readCaller readHome
      by_cases hUses : callerUsesAdmissible uses = true
      · simp only [hUses, ↓reduceIte, QCore.CrossUnitSummary.typeAgrees, decide_eq_true_eq,
          CanonicalKey.noProtoZero.injEq, true_and]
        have hAll := (callerUsesAdmissible_iff uses).1 hUses
        exact ⟨fun hEq => ⟨hEq, hAll⟩, fun h => h.1⟩
      · have hFalse : callerUsesAdmissible uses = false :=
          Bool.eq_false_iff.2 hUses
        simp only [hFalse, Bool.false_eq_true, ↓reduceIte,
          QCore.CrossUnitSummary.typeAgrees, false_iff, not_and]
        intro _ _ _ hAll
        exact hUses ((callerUsesAdmissible_iff uses).2 hAll)
    | succ k =>
      simp [extendedTypeAgrees, readCaller, readHome, QCore.CrossUnitSummary.typeAgrees]

/-- Soundness of the narrow zero-parameter no-prototype admission: equal
return types and attributes, a single zero-parameter home definition, and
all caller uses being direct zero-argument calls suffice for agreement. -/
theorem noProto_zero_param_sound (sig : NoProtoSig) (uses : List CallerUse)
    (hUses : ∀ u ∈ uses, u = .directCall 0) :
    extendedTypeAgrees (.noProto sig uses) (.noProto sig true 0) = true :=
  (noProto_zero_param_agrees_iff sig sig uses true 0).2 ⟨rfl, rfl, rfl, hUses⟩

/-! ### Fail-closed refusal theorems -/

/-- A prototyped caller never agrees with an unprototyped home. -/
theorem proto_noProto_mismatch_refuses_left (cSig : ProtoSig) (hSig : NoProtoSig)
    (hasSingleDef : Bool) (paramCount : Nat) :
    extendedTypeAgrees (.proto cSig) (.noProto hSig hasSingleDef paramCount) = false := by
  cases hasSingleDef <;> cases paramCount <;>
    simp [extendedTypeAgrees, readCaller, readHome, QCore.CrossUnitSummary.typeAgrees]

/-- An unprototyped caller never agrees with a prototyped home. -/
theorem proto_noProto_mismatch_refuses_right (cSig : NoProtoSig)
    (uses : List CallerUse) (hSig : ProtoSig) :
    extendedTypeAgrees (.noProto cSig uses) (.proto hSig) = false := by
  unfold extendedTypeAgrees readCaller readHome
  cases h : callerUsesAdmissible uses <;> simp [h, QCore.CrossUnitSummary.typeAgrees]

/-- Missing home definition (e.g., declaration-only home unit) refuses. -/
theorem home_missing_definition_refuses (caller : CallerReading)
    (hSig : NoProtoSig) (paramCount : Nat) :
    extendedTypeAgrees caller (.noProto hSig false paramCount) = false := by
  unfold extendedTypeAgrees readHome
  cases readCaller caller <;> rfl

/-- Any K&R home definition with non-zero parameters (`int f(a) int a;`) refuses. -/
theorem home_nonzero_params_refuses (caller : CallerReading)
    (hSig : NoProtoSig) (hasSingleDef : Bool) (paramCount : Nat)
    (hNonZero : paramCount ≠ 0) :
    extendedTypeAgrees caller (.noProto hSig hasSingleDef paramCount) = false := by
  cases paramCount with
  | zero => exact False.elim (hNonZero rfl)
  | succ k =>
    cases hasSingleDef <;> unfold extendedTypeAgrees readHome <;>
      cases readCaller caller <;> rfl

/-- Any non-zero-argument direct call `f(x, ...)` in the caller refuses. -/
theorem caller_nonzero_arg_call_refuses (cSig : NoProtoSig)
    (uses : List CallerUse) (home : HomeReading) (n : Nat)
    (hCall : .directCall (n + 1) ∈ uses) :
    extendedTypeAgrees (.noProto cSig uses) home = false := by
  have hBad : callerUsesAdmissible uses = false := by
    apply Bool.eq_false_iff.2
    intro hTrue
    have hEq := (callerUsesAdmissible_iff uses).1 hTrue (.directCall (n + 1)) hCall
    cases hEq
  have hRead : readCaller (.noProto cSig uses) = none := by
    simp [readCaller, hBad]
  unfold extendedTypeAgrees
  rw [hRead]
  exact QCore.CrossUnitSummary.missing_caller_type_disagrees (readHome home)

/-- Any address-taken or indirect use (`&f`, `p = f`, `g(f)`, `return f`)
in the caller refuses. -/
theorem caller_address_taken_refuses (cSig : NoProtoSig)
    (uses : List CallerUse) (home : HomeReading)
    (hAddr : .addressTaken ∈ uses) :
    extendedTypeAgrees (.noProto cSig uses) home = false := by
  have hBad : callerUsesAdmissible uses = false := by
    apply Bool.eq_false_iff.2
    intro hTrue
    have hEq := (callerUsesAdmissible_iff uses).1 hTrue .addressTaken hAddr
    cases hEq
  have hRead : readCaller (.noProto cSig uses) = none := by
    simp [readCaller, hBad]
  unfold extendedTypeAgrees
  rw [hRead]
  exact QCore.CrossUnitSummary.missing_caller_type_disagrees (readHome home)

/-- Differing return types between unprototyped caller and home refuse. -/
theorem return_type_mismatch_refuses (cSig hSig : NoProtoSig)
    (uses : List CallerUse) (hasSingleDef : Bool) (paramCount : Nat)
    (hDiff : cSig.returnType ≠ hSig.returnType) :
    extendedTypeAgrees (.noProto cSig uses) (.noProto hSig hasSingleDef paramCount) = false := by
  apply Bool.eq_false_iff.2
  intro hTrue
  have hEq := ((noProto_zero_param_agrees_iff cSig hSig uses hasSingleDef paramCount).1 hTrue).1
  exact hDiff (congrArg NoProtoSig.returnType hEq)

/-- Differing function attributes (e.g. calling convention) refuse. -/
theorem attributes_mismatch_refuses (cSig hSig : NoProtoSig)
    (uses : List CallerUse) (hasSingleDef : Bool) (paramCount : Nat)
    (hDiff : cSig.attributes ≠ hSig.attributes) :
    extendedTypeAgrees (.noProto cSig uses) (.noProto hSig hasSingleDef paramCount) = false := by
  apply Bool.eq_false_iff.2
  intro hTrue
  have hEq := ((noProto_zero_param_agrees_iff cSig hSig uses hasSingleDef paramCount).1 hTrue).1
  exact hDiff (congrArg NoProtoSig.attributes hEq)

/-- An unavailable caller reading always refuses. -/
theorem unavailable_caller_refuses (home : HomeReading) :
    extendedTypeAgrees .unavailable home = false := by
  unfold extendedTypeAgrees readCaller
  exact QCore.CrossUnitSummary.missing_caller_type_disagrees (readHome home)

/-- An unavailable home reading always refuses. -/
theorem unavailable_home_refuses (caller : CallerReading) :
    extendedTypeAgrees caller .unavailable = false := by
  unfold extendedTypeAgrees readHome
  cases readCaller caller <;> rfl

/-- Differing complete layouts of a named record (e.g. in the return type of
an unprototyped function) refuse full agreement. -/
theorem record_layout_mismatch_refuses (caller : CallerReading) (home : HomeReading)
    (records : List (RecordLayout × RecordLayout)) (left right : String)
    (hMem : (.complete left, .complete right) ∈ records) (hDiff : left ≠ right) :
    fullTypeAgrees caller home records = false := by
  unfold fullTypeAgrees
  have hAllFalse : records.all (fun pair => recordLayoutAgrees pair.1 pair.2) = false := by
    apply Bool.eq_false_iff.2
    intro hAll
    have hPair := List.all_eq_true.1 hAll (.complete left, .complete right) hMem
    simp [recordLayoutAgrees, hDiff] at hPair
  rw [hAllFalse, Bool.and_false]

/-- An ambiguous record layout in either unit refuses full agreement. -/
theorem ambiguous_record_layout_refuses (caller : CallerReading) (home : HomeReading)
    (records : List (RecordLayout × RecordLayout)) (other : RecordLayout)
    (hMem : (.ambiguous, other) ∈ records ∨ (other, .ambiguous) ∈ records) :
    fullTypeAgrees caller home records = false := by
  unfold fullTypeAgrees
  have hAllFalse : records.all (fun pair => recordLayoutAgrees pair.1 pair.2) = false := by
    apply Bool.eq_false_iff.2
    intro hAll
    cases hMem with
    | inl hL =>
      have hPair := List.all_eq_true.1 hAll (.ambiguous, other) hL
      simp [recordLayoutAgrees] at hPair
    | inr hR =>
      have hPair := List.all_eq_true.1 hAll (other, .ambiguous) hR
      cases other <;> simp [recordLayoutAgrees] at hPair
  rw [hAllFalse, Bool.and_false]

/-! ### Integration with rule 40 (`QCore.CrossUnitSummary.standing`) -/

/-- Whenever `fullTypeAgrees` fails, rule 40's `standing` refuses and the
cross-unit import is not admitted. -/
theorem refusal_blocks_rule40_standing {σ : Type}
    (definitions : List (QCore.CrossUnitSummary.Unit × Name))
    (artifactDigest : String) (facts : Name → QCore.CrossUnitSummary.Unit → DerivedFacts)
    (declared : Name → Option σ) (home : Home σ) (source environment : String)
    (valid : Home σ → Prop)
    (callerR : CallerReading) (homeR : HomeReading)
    (records : List (RecordLayout × RecordLayout))
    (hBound : (facts home.function home.unit).typeEqual =
      fullTypeAgrees callerR homeR records)
    (hRefused : fullTypeAgrees callerR homeR records = false) :
    ¬ admitted definitions (derivedPremise artifactDigest facts) declared home source
        environment valid := by
  apply derived_refusal_is_not_admitted
  apply unequal_type_refuses
  rw [hBound, hRefused]

end QCore.LinkStandingNoProtoZeroParams

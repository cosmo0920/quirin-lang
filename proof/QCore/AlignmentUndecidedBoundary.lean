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

import QCore.LayoutExtents

/-!
# Alignment-undecided conformance boundary
(card CG17-ALIGNMENT-UNDECIDED, gateway rule 11u)

Formalizes the fail-closed conformance boundary over `QCore.LayoutExtents`
matching `crates/qcore-c-gateway/src/layout_extents.rs`
(`alignment`, `alignment_verdict`, `byte_aligned`, `derived_casts`,
`decide_cast`, `layout_report`) and the route-G place boundary in
`crates/qcore-c-gateway/src/typed_access_path.rs`.

## Fail-closed boundary (never `.safe`)

1. **Under-aligned base to stricter target** (e.g., `(int *)(buf + 1)` or
   `(struct S *)(buf + 1)` from `char *` / `unsigned char *` where `base = 1`
   and `required > 1`, or `base = 4` and `required = 8`):
   `alignment r b offset = .undecided`, so the verdict is `.unknown`.
2. **Non-multiple scaled stride or unknown offset** (e.g., `(int *)((char *)p + i)`
   with `stride = 1` and `required = 4`, or overflow/unknown offset):
   `alignment r b offset = .undecided`, so the verdict is `.unknown`.
3. **Missing or zero Clang alignment numbers** (`decideCast` receiving `none`
   for `required` or `base`, or `required = 0`): `.undecided`, verdict `.unknown`.
4. **Known constant misalignment** (e.g., `(int *)((char *)&x + 1)`):
   `alignment r b (.const k) = .misaligned`; without reachability validation,
   `alignmentVerdict` joins to `.unknown` (never `.safe`).
5. **Unaligned integer/offset-to-pointer cast** (e.g., `((struct S *)(addr + 1))`):
   refused at the gateway boundary (`ConversionOutcome.refused`), verdict `.unknown`.

## Admitted positive controls (`.safe`)

1. **Alignment-preserving byte targets** (`char *`, `signed char *`,
   `unsigned char *`, `void *`): `byte_aligned` emits no alignment obligation
   (`ConversionOutcome.noObligation`), verdict `.safe`.
2. **Same-alignment or stricter base with multiple offset** (constant or
   scaled stride divisible by `required`, under `P-CG17-POINTER-ALIGNED`):
   `alignment r b offset = .aligned`, verdict `.safe`, backed by
   `QCore.LayoutExtents.aligned_is_sound`.
-/

namespace QCore.AlignmentUndecidedBoundary

open QCore.LayoutExtents
  (Alignment Offset Verdict alignment alignmentVerdict aligned_is_sound)

/-! ## Verdict join -/

/-- Fail-closed join on property verdicts (`safe < unknown`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .safe, .safe => .safe
  | _, _ => .unknown

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_unknown_left (b : Verdict) :
    joinVerdict .unknown b = .unknown := by
  cases b <;> rfl

theorem joinVerdict_unknown_right (a : Verdict) :
    joinVerdict a .unknown = .unknown := by
  cases a <;> rfl

/-! ## Clang-backed cast decision (`layout_extents::decide_cast`) -/

/-- `layout_extents::decide_cast`: if either Clang `_Alignof` query is
missing (`none`), the obligation stays `.undecided`. -/
def decideCast (required base : Option Nat) (offset : Offset) : Alignment :=
  match required, base with
  | some r, some b => alignment r b offset
  | _, _ => .undecided

theorem decideCast_missing_required_undecided (base : Option Nat) (offset : Offset) :
    decideCast none base offset = .undecided := rfl

theorem decideCast_missing_base_undecided (required : Option Nat) (offset : Offset) :
    decideCast required none offset = .undecided := by
  cases required <;> rfl

theorem decideCast_zero_required_undecided (base : Option Nat) (offset : Offset) :
    decideCast (some 0) base offset = .undecided := by
  cases base <;> simp [decideCast, alignment]

/-! ## Under-aligned and undecided alignment laws -/

/-- Casting a byte-aligned base (`char *` / `unsigned char *`, `base = 1`)
to any stricter-alignment pointer type (`required > 1`) is always `.undecided`,
regardless of the offset. -/
theorem char_base_stricter_target_undecided (r : Nat) (hr : 1 < r) (offset : Offset) :
    alignment r 1 offset = .undecided := by
  unfold alignment
  have hr0 : r ≠ 0 := by omega
  have hmod : 1 % r ≠ 0 := by
    rw [Nat.mod_eq_of_lt hr]
    decide
  simp [hr0, hmod]

/-- Whenever the base's guaranteed alignment is not a multiple of the required
alignment, `alignment` is `.undecided` (never `.aligned`). -/
theorem underaligned_base_undecided (r b : Nat) (h : b % r ≠ 0) (offset : Offset) :
    alignment r b offset = .undecided := by
  unfold alignment
  by_cases hr : r = 0
  · simp [hr]
  · simp [hr, h]

/-- A scaled offset whose element stride is not a multiple of the required
alignment stays `.undecided` even when the base is aligned. -/
theorem non_multiple_stride_undecided (r b s : Nat) (hs : s % r ≠ 0) :
    alignment r b (.scaled s) = .undecided := by
  unfold alignment
  by_cases hr : r = 0
  · simp [hr]
  · by_cases hb : b % r ≠ 0
    · simp [hr, hb]
    · simp [hr, hb, hs]

/-- An unknown offset is always `.undecided`. -/
theorem unknown_offset_undecided (r b : Nat) :
    alignment r b .unknown = .undecided := by
  unfold alignment
  by_cases hr : r = 0
  · simp [hr]
  · by_cases hb : b % r ≠ 0
    · simp [hr, hb]
    · simp [hr, hb]

/-- An undecided obligation in a function's list forces `alignmentVerdict` to
`.unknown`. -/
theorem undecided_obligation_prevents_safe (os : List Alignment)
    (h : Alignment.undecided ∈ os) : alignmentVerdict os = .unknown := by
  unfold alignmentVerdict
  have : os.all (· == .aligned) = false := by
    rw [List.all_eq_false]
    exact ⟨.undecided, h, by decide⟩
  simp [this]

/-! ## Conversion-level conformance boundary -/

/-- Classification of a pointer conversion at the CG17 alignment boundary. -/
inductive CastForm where
  /-- Conversion to a byte-aligned referent (`char *`, `signed char *`,
  `unsigned char *`, `void *`): `byte_aligned` returns true and no alignment
  obligation is emitted. -/
  | byteTarget
  /-- `BitCast` of a derived address (`B ± k` or `&x`) to a non-byte-aligned
  object pointer, decided from Clang's `_Alignof`/`sizeof`. -/
  | derivedBitCast (required base : Option Nat) (offset : Offset)
  /-- Conversion from an integer or unaligned offset address to an object
  pointer (e.g., `(struct S *)(addr + 1)`): refused fail-closed. -/
  | integerToPointer
  deriving DecidableEq, Repr

/-- Result of checking one conversion at the conformance boundary. -/
inductive ConversionOutcome where
  | noObligation
  | obligation (a : Alignment)
  | refused
  deriving DecidableEq, Repr

/-- Evaluate one conversion form. -/
def evaluateConversion : CastForm → ConversionOutcome
  | .byteTarget => .noObligation
  | .derivedBitCast req base off => .obligation (decideCast req base off)
  | .integerToPointer => .refused

/-- Verdict of a single conversion outcome: only `.noObligation` or
`.obligation .aligned` is `.safe`; `.misaligned`, `.undecided`, and
`.refused` all stay `.unknown`. -/
def boundaryVerdict : ConversionOutcome → Verdict
  | .noObligation => .safe
  | .obligation .aligned => .safe
  | .obligation .misaligned => .unknown
  | .obligation .undecided => .unknown
  | .refused => .unknown

/-- Function-level verdict across all conversions in a function. -/
def functionBoundaryVerdict (outcomes : List ConversionOutcome) : Verdict :=
  outcomes.foldl (fun acc o => joinVerdict acc (boundaryVerdict o)) .safe

private theorem foldl_join_unknown (xs : List ConversionOutcome) :
    xs.foldl (fun acc o => joinVerdict acc (boundaryVerdict o)) .unknown = .unknown := by
  induction xs with
  | nil => rfl
  | cons x rest ih =>
      simp only [List.foldl, joinVerdict_unknown_left]
      exact ih

theorem functionBoundaryVerdict_safe_iff (xs : List ConversionOutcome) :
    functionBoundaryVerdict xs = .safe ↔ ∀ x ∈ xs, boundaryVerdict x = .safe := by
  unfold functionBoundaryVerdict
  induction xs with
  | nil => simp
  | cons x rest ih =>
      simp only [List.foldl]
      cases hx : boundaryVerdict x with
      | safe =>
          simp only [joinVerdict]
          constructor
          · intro h y hy
            rcases List.mem_cons.mp hy with rfl | hy'
            · exact hx
            · exact ih.mp h y hy'
          · intro h
            exact ih.mpr (fun y hy => h y (List.mem_cons_of_mem x hy))
      | unknown =>
          rw [joinVerdict_unknown_right, foldl_join_unknown]
          constructor
          · intro h; cases h
          · intro h
            have := h x (List.mem_cons_self ..)
            rw [hx] at this
            cases this

/-! ## Boundary theorems: positive and negative controls -/

/-- Alignment-preserving casts to `char *` / `unsigned char *` / `void *`
emit no obligation and certify `.safe`. -/
theorem byte_target_cast_admitted :
    boundaryVerdict (evaluateConversion .byteTarget) = .safe := rfl

/-- Casting an integer/offset address to a pointer is refused and stays
`.unknown`. -/
theorem integer_to_pointer_stays_unknown :
    boundaryVerdict (evaluateConversion .integerToPointer) = .unknown := rfl

/-- Casting a `char *` / `unsigned char *` buffer (base alignment 1) to a
stricter type (`required > 1`, e.g., `int *` or `struct S *`) stays `.unknown`. -/
theorem char_base_stricter_cast_stays_unknown (r : Nat) (hr : 1 < r) (offset : Offset) :
    boundaryVerdict (evaluateConversion (.derivedBitCast (some r) (some 1) offset)) = .unknown := by
  simp [evaluateConversion, decideCast, char_base_stricter_target_undecided r hr offset,
    boundaryVerdict]

/-- Known constant misalignment (e.g., `(int *)((char *)&x + 1)`) stays
`.unknown` (never `.safe`). -/
theorem const_misaligned_stays_unknown (r b : Nat) (k : Int)
    (hr : r ≠ 0) (hb : b % r = 0) (hk : k % (r : Int) ≠ 0) :
    boundaryVerdict (evaluateConversion (.derivedBitCast (some r) (some b) (.const k))) =
      .unknown := by
  have halign : alignment r b (.const k) = .misaligned := by
    unfold alignment
    simp [hr, hb, hk]
  simp [evaluateConversion, decideCast, halign, boundaryVerdict]

/-- Same-alignment or stricter base with a constant offset divisible by
`required` certifies `.aligned` and `.safe`. -/
theorem aligned_const_cast_certifies_safe (r b : Nat) (k : Int)
    (hr : r ≠ 0) (hb : b % r = 0) (hk : k % (r : Int) = 0) :
    boundaryVerdict (evaluateConversion (.derivedBitCast (some r) (some b) (.const k))) =
      .safe := by
  have halign : alignment r b (.const k) = .aligned := by
    unfold alignment
    simp [hr, hb, hk]
  simp [evaluateConversion, decideCast, halign, boundaryVerdict]

/-- Same-alignment or stricter base with a scaled stride divisible by
`required` certifies `.aligned` and `.safe`. -/
theorem aligned_scaled_cast_certifies_safe (r b s : Nat)
    (hr : r ≠ 0) (hb : b % r = 0) (hs : s % r = 0) :
    boundaryVerdict (evaluateConversion (.derivedBitCast (some r) (some b) (.scaled s))) =
      .safe := by
  have halign : alignment r b (.scaled s) = .aligned := by
    unfold alignment
    simp [hr, hb, hs]
  simp [evaluateConversion, decideCast, halign, boundaryVerdict]

/-- Any undecided conversion in a function prevents `.safe`. -/
theorem any_undecided_in_function_prevents_safe (xs : List ConversionOutcome)
    (h : ConversionOutcome.obligation .undecided ∈ xs) :
    functionBoundaryVerdict xs = .unknown := by
  cases hfv : functionBoundaryVerdict xs with
  | unknown => rfl
  | safe =>
      have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ h
      cases this

/-- Any misaligned conversion in a function prevents `.safe`. -/
theorem any_misaligned_in_function_prevents_safe (xs : List ConversionOutcome)
    (h : ConversionOutcome.obligation .misaligned ∈ xs) :
    functionBoundaryVerdict xs = .unknown := by
  cases hfv : functionBoundaryVerdict xs with
  | unknown => rfl
  | safe =>
      have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ h
      cases this

/-- Any refused conversion (e.g. integer-to-pointer) in a function prevents `.safe`. -/
theorem any_refused_in_function_prevents_safe (xs : List ConversionOutcome)
    (h : ConversionOutcome.refused ∈ xs) :
    functionBoundaryVerdict xs = .unknown := by
  cases hfv : functionBoundaryVerdict xs with
  | unknown => rfl
  | safe =>
      have := (functionBoundaryVerdict_safe_iff xs).mp hfv _ h
      cases this

/-- End-to-end soundness: if a function certifies `.safe` at the alignment
boundary, then every derived-cast conversion in it was proved `.aligned`, and
by `QCore.LayoutExtents.aligned_is_sound` every concrete derived address
satisfies divisibility by `r`. -/
theorem safe_function_implies_derived_address_aligned
    (forms : List CastForm)
    (hsafe : functionBoundaryVerdict (forms.map evaluateConversion) = .safe)
    (r b : Nat) (o : Offset)
    (hmem : CastForm.derivedBitCast (some r) (some b) o ∈ forms)
    (a d : Int) (ha : (b : Int) ∣ a) (hd : o.denotes d) :
    (r : Int) ∣ a + d := by
  have hout : evaluateConversion (.derivedBitCast (some r) (some b) o) ∈
      forms.map evaluateConversion := List.mem_map.mpr ⟨_, hmem, rfl⟩
  have hbv := (functionBoundaryVerdict_safe_iff _).mp hsafe _ hout
  simp only [evaluateConversion, decideCast] at hbv
  cases halign : alignment r b o with
  | aligned => exact aligned_is_sound r b o halign a d ha hd
  | misaligned => rw [halign] at hbv; cases hbv
  | undecided => rw [halign] at hbv; cases hbv

/-! ## Concrete conformance vectors -/

/-- Concrete boundary vectors covering positive and negative controls:
`(form, expectedVerdict)`. -/
def boundaryVectors : List (CastForm × Verdict) :=
  [ -- Negative controls: char */unsigned char * -> int * / struct S * (base = 1)
    (.derivedBitCast (some 4) (some 1) (.const 1), .unknown)
  , (.derivedBitCast (some 8) (some 1) (.const 1), .unknown)
  , (.derivedBitCast (some 4) (some 1) (.const 0), .unknown)
    -- Negative control: under-aligned base (4 -> 8)
  , (.derivedBitCast (some 8) (some 4) (.const 0), .unknown)
    -- Negative control: non-multiple scaled stride (byte stride into int *)
  , (.derivedBitCast (some 4) (some 4) (.scaled 1), .unknown)
    -- Negative control: unknown offset
  , (.derivedBitCast (some 4) (some 4) .unknown, .unknown)
    -- Negative control: known constant misalignment ((int *)((char *)&x + 1))
  , (.derivedBitCast (some 4) (some 4) (.const 1), .unknown)
    -- Negative control: missing Clang _Alignof query
  , (.derivedBitCast none (some 4) (.const 0), .unknown)
  , (.derivedBitCast (some 4) none (.const 0), .unknown)
    -- Negative control: integer/offset address cast to struct pointer
  , (.integerToPointer, .unknown)
    -- Positive control: alignment-preserving byte target (char */unsigned char */void *)
  , (.byteTarget, .safe)
    -- Positive control: same-alignment constant multiple offset
  , (.derivedBitCast (some 4) (some 4) (.const 8), .safe)
    -- Positive control: same-alignment scaled multiple offset
  , (.derivedBitCast (some 4) (some 4) (.scaled 4), .safe)
  , (.derivedBitCast (some 8) (some 8) (.scaled 8), .safe) ]

theorem boundary_vectors_hold :
    boundaryVectors.all (fun (f, v) => boundaryVerdict (evaluateConversion f) == v) = true := by
  decide

end QCore.AlignmentUndecidedBoundary

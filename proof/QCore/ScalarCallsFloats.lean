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

import QCore.FloatRenderRoundtrip
import QCore.ScalarTypedErrors
import QCore.ScalarCallsOutput

/-! The scalars of `source.scalar-calls.v1` (card SCALAR-CALLS-TYPE-SOUNDNESS, row
R04): the types of `QCore.ScalarTypes` and `f32` and `f64`, with one set of operations
over both, as the Rust `scalar_types` dispatches.

A float is its IEEE bit pattern, a number from 0 to `2^width - 1`. Its operations are
those of `QCore.Ieee754Ops`; they never fault, there is no `%`, and only a conversion to
an integer can fail. An operation that makes a NaN makes the quiet one. Payloads and
signs of NaNs are not specified, and `nan_is_not_observed` says that no operation tells
two NaNs apart. -/
namespace QCore.ScalarCallsFloats

open QCore.ScalarTypes (Width Op Cmp)
open QCore.ScalarTypedErrors (ArithError)
open QCore.Ieee754 (Format Datum binary32 binary64 decode encode)
open QCore.FloatTypes (Effect)
open QCore.StdIo (Rendering)

inductive Scalar where
  | bool | i8 | i16 | i32 | i64 | isize | u8 | u16 | u32 | u64 | usize | f32 | f64
  deriving DecidableEq, Repr

/-- A type of `QCore.ScalarTypes`, or a float with its format. -/
inductive Kind where
  | exact (ty : ScalarTypes.Ty)
  | float (f : Format)
  deriving DecidableEq, Repr

def Scalar.kind : Scalar → Kind
  | .bool => .exact .bool
  | .i8 => .exact .i8
  | .i16 => .exact .i16
  | .i32 => .exact .i32
  | .i64 => .exact .i64
  | .isize => .exact .isize
  | .u8 => .exact .u8
  | .u16 => .exact .u16
  | .u32 => .exact .u32
  | .u64 => .exact .u64
  | .usize => .exact .usize
  | .f32 => .float binary32
  | .f64 => .float binary64

def Scalar.isFloat (s : Scalar) : Bool :=
  match s.kind with
  | .exact _ => false
  | .float _ => true

/-- Whether the type has a meaning: `isize` and `usize` need a recorded width. -/
def Scalar.known (t : Option Width) (s : Scalar) : Bool :=
  match s.kind with
  | .exact ty => (ty.range t).isSome
  | .float _ => true

/-- The range of an integer type or `bool` with a width of its own. -/
def Scalar.ownRange (s : Scalar) : Option (Int × Int) :=
  match s.kind with
  | .exact ty => ty.range none
  | .float _ => none

/-- Whether `n` is a value of `s`: every pattern of a float's width is one. -/
def fits (t : Option Width) (s : Scalar) (n : Int) : Bool :=
  match s.kind with
  | .exact ty => ScalarTypes.fits t ty n
  | .float f => decide (0 ≤ n) && decide (n.toNat < 2 ^ f.width)

/-! ## Operations -/

/-- A type with arithmetic: an integer or a float, of a known width. -/
def numeric (t : Option Width) (s : Scalar) : Bool := decide (s ≠ .bool) && s.known t

/-- The IEEE operation; there is no float `%`. -/
def ieee : Op → Option Ieee754.ArithOp
  | .add => some .add
  | .sub => some .sub
  | .mul => some .mul
  | .div => some .div
  | .rem => none

/-- Whether the type has the operation. -/
def hasOp (t : Option Width) (op : Op) (s : Scalar) : Bool :=
  numeric t s && !(decide (op = .rem) && s.isFloat)

/-- `a op b` at `s`. The float `%` names an error, but `hasOp` keeps it out. -/
def arith (t : Option Width) (op : Op) (s : Scalar) (a b : Int) : Except ArithError Int :=
  match s.kind with
  | .exact ty => ScalarTypedErrors.checkedE t op ty a b
  | .float f =>
    match ieee op with
    | some op => .ok (Ieee754.arithBits f op a.toNat b.toNat)
    | none => .error .outOfRange

/-- Unary minus: `0 - a` for an integer, the sign bit flipped for a float. -/
def negate (t : Option Width) (s : Scalar) (a : Int) : Except ArithError Int :=
  match s.kind with
  | .exact ty => ScalarTypedErrors.checkedE t .sub ty 0 a
  | .float f => .ok (Ieee754.negBits f a.toNat)

def ieeeCmp : Cmp → Ieee754.Cmp
  | .eq => .eq
  | .ne => .ne
  | .lt => .lt
  | .le => .le
  | .gt => .gt
  | .ge => .ge

def compare (c : Cmp) (s : Scalar) (a b : Int) : Option Bool :=
  match s.kind with
  | .exact ty => ScalarTypes.compare c ty a b
  | .float f => some (Ieee754.cmpBits f (ieeeCmp c) a.toNat b.toNat)

def ordering : Cmp → Bool
  | .eq | .ne => false
  | _ => true

/-- The effect a comparison needs in the row: none unless it compares floats. -/
def needs (c : Cmp) (s : Scalar) : Option Effect :=
  if s.isFloat then some (ieeeCmp c).effect else none

/-- `v as dst`. To a float it rounds and never fails; from a float to an integer it
truncates, and fails when that is no value of `dst`. -/
def convert (t : Option Width) (src dst : Scalar) (v : Int) : Except ArithError Int :=
  match src.kind, dst.kind with
  | .exact a, .exact b => ScalarTypedErrors.convertE t a b v
  | .exact _, .float f => .ok (Ieee754.ofIntBits f v)
  | .float f, .float g => .ok (Ieee754.convertBits f g v.toNat)
  | .float f, .exact b =>
    match Ieee754.toIntBits f t b v.toNat with
    | some n => .ok n
    | none => .error .outOfRange

/-- The errors an operation at `s` can fault with. -/
def faultsOf (op : Op) (s : Scalar) : List ArithError :=
  if s.isFloat then []
  else
    match op with
    | .div | .rem => [.overflow, .divisionByZero]
    | _ => [.overflow]

/-- The errors a conversion to `dst` can fault with. -/
def conversionFaults (dst : Scalar) : List ArithError := if dst.isFloat then [] else [.outOfRange]

/-! ## Text -/

/-- Whether a line statement may render the type. `bool` has no `hex`. `dec` lets a
`dec` line of a float through (now proved by `QCore.FloatRenderRoundtrip`). -/
def printable (dec : Bool) (r : Rendering) (s : Scalar) : Bool :=
  match r with
  | .hex => decide (s ≠ .bool)
  | .dec => dec || !s.isFloat

/-- The text of a value: none for a value without that rendering. -/
def render (t : Option Width) (r : Rendering) (s : Scalar) (n : Int) : Option (List Nat) :=
  match s.kind with
  | .exact ty => ScalarCallsOutput.render t r ty n
  | .float f =>
    if fits t s n = true then
      match r with
      | .hex => some (FloatText.hexText f n.toNat)
      | .dec => some (FloatRenderRoundtrip.decText f n.toNat)
    else none

/-! ## What the operations return -/

theorem kind_float {s : Scalar} {f : Format} (h : s.kind = .float f) :
    s.isFloat = true ∧ f.Valid ∧ (f = binary32 ∨ f = binary64) := by
  refine ⟨by simp [Scalar.isFloat, h], ?_⟩
  cases s <;> simp [Scalar.kind] at h <;> subst h
  · exact ⟨Ieee754.binary32_valid, .inl rfl⟩
  · exact ⟨Ieee754.binary64_valid, .inr rfl⟩

theorem kind_exact {s : Scalar} {ty : ScalarTypes.Ty} (h : s.kind = .exact ty) :
    s.isFloat = false ∧ (s = .bool ↔ ty = .bool) := by
  refine ⟨by simp [Scalar.isFloat, h], ?_⟩
  cases s <;> simp [Scalar.kind] at h <;> subst h <;> simp

theorem ownRange_some {s : Scalar} {r : Int × Int} (h : s.ownRange = some r) :
    ∃ ty, s.kind = .exact ty ∧ ty.range none = some r := by
  unfold Scalar.ownRange at h
  split at h
  · exact ⟨_, ‹_›, h⟩
  · contradiction

theorem fits_exact {t : Option Width} {s : Scalar} {ty : ScalarTypes.Ty} (h : s.kind = .exact ty)
    (n : Int) : fits t s n = ScalarTypes.fits t ty n := by simp only [fits, h]

theorem fits_float {t : Option Width} {s : Scalar} {f : Format} (h : s.kind = .float f) {n : Int} :
    fits t s n = true ↔ 0 ≤ n ∧ n.toNat < 2 ^ f.width := by simp [fits, h]

theorem fits_pattern {t : Option Width} {s : Scalar} {f : Format} (h : s.kind = .float f) {b : Nat}
    (hb : b < 2 ^ f.width) : fits t s b = true := (fits_float h).mpr ⟨by omega, by simpa using hb⟩

theorem round_valid (f : Format) (s : Bool) (n d : Nat) : (Ieee754.round f s n d).Valid f := by
  unfold Ieee754.round
  split
  · exact Ieee754.roundMag_rep f ‹_›
  · trivial

theorem zero_rep (f : Format) : Ieee754.Rep f 0 :=
  ⟨⟨0, 0, Nat.two_pow_pos _, by simp⟩, Nat.zero_le _⟩

theorem arith_valid (f : Format) (op : Ieee754.ArithOp) (a b : Datum) :
    (op.eval f a b).Valid f := by
  have add : ∀ a b, (Ieee754.add f a b).Valid f := by
    intro a b
    unfold Ieee754.add
    split <;> (try split) <;> first | trivial | exact zero_rep f | exact round_valid _ _ _ _
  cases op with
  | add => exact add a b
  | sub => exact add a _
  | mul =>
    simp only [Ieee754.ArithOp.eval]
    unfold Ieee754.mul
    split <;> (try split) <;> first | trivial | exact round_valid _ _ _ _
  | div =>
    simp only [Ieee754.ArithOp.eval]
    unfold Ieee754.div
    split <;> (try split) <;> (try split) <;>
      first | trivial | exact zero_rep f | exact round_valid _ _ _ _

theorem convert_valid (f g : Format) (a : Datum) : (Ieee754.convert f g a).Valid g := by
  cases a <;> first | trivial | exact round_valid _ _ _ _

/-- **An operation returns a value of its type.** -/
theorem arith_fits {t : Option Width} {op : Op} {s : Scalar} {a b n : Int}
    (h : arith t op s a b = .ok n) : fits t s n = true := by
  unfold arith at h
  split at h
  · rename_i hk
    rw [fits_exact hk]; exact ScalarTypedErrors.checkedE_in_range h
  · rename_i f hk
    split at h
    · cases h
      exact fits_pattern hk (Ieee754.encode_lt (kind_float hk).2.1 (arith_valid _ _ _ _))
    · contradiction

theorem negate_fits {t : Option Width} {s : Scalar} {a n : Int} (ha : fits t s a = true)
    (h : negate t s a = .ok n) : fits t s n = true := by
  unfold negate at h
  split at h
  · rename_i hk
    rw [fits_exact hk]; exact ScalarTypedErrors.checkedE_in_range h
  · rename_i f hk
    cases h
    exact fits_pattern hk (Ieee754.negBits_lt f ((fits_float hk).mp ha).2)

theorem convert_fits {t : Option Width} {src dst : Scalar} {v n : Int}
    (hd : numeric t dst = true) (h : convert t src dst v = .ok n) : fits t dst n = true := by
  unfold convert at h
  split at h
  · rename_i hk
    rw [fits_exact hk]
    unfold ScalarTypedErrors.convertE at h
    split at h
    · rename_i hw; cases h; exact (ScalarTypes.convert_value hw).2
    · contradiction
  · rename_i hk
    cases h
    exact fits_pattern hk (Ieee754.encode_lt (kind_float hk).2.1 (round_valid _ _ _ _))
  · rename_i hk
    cases h
    exact fits_pattern hk (Ieee754.encode_lt (kind_float hk).2.1 (convert_valid _ _ _))
  · rename_i f _ hk hk'
    split at h
    · rename_i hi
      cases h
      rw [fits_exact hk']
      have hq : 0 < f.qneg := by
        rcases (kind_float hk).2.2 with h | h <;> rw [h] <;> decide
      have hb : ‹ScalarTypes.Ty› ≠ .bool := by
        rintro rfl
        simp [numeric, (kind_exact hk').2.mpr rfl] at hd
      obtain ⟨_, _, _, _, hf⟩ := (Ieee754.toInt_some_iff _ hq hb).mp hi
      exact hf
    · contradiction

theorem arith_fault {t : Option Width} {op : Op} {s : Scalar} {a b : Int} {e : ArithError}
    (ho : hasOp t op s = true) (h : arith t op s a b = .error e) : e ∈ faultsOf op s := by
  unfold arith at h
  split at h
  · rename_i hk
    rw [ScalarTypedErrors.checkedE_raises_classified h]
    simp only [faultsOf, (kind_exact hk).1]
    cases op <;> simp [ScalarTypedErrors.classify] <;> omega
  · rename_i hk
    split at h
    · contradiction
    · rename_i hn
      cases op <;> simp [ieee] at hn
      simp [hasOp, (kind_float hk).1] at ho

theorem negate_fault {t : Option Width} {s : Scalar} {a : Int} {e : ArithError}
    (h : negate t s a = .error e) : e ∈ faultsOf .sub s := by
  unfold negate at h
  split at h
  · rename_i hk
    rw [ScalarTypedErrors.checkedE_raises_classified h]
    simp [faultsOf, (kind_exact hk).1, ScalarTypedErrors.classify]
  · contradiction

theorem convert_fault {t : Option Width} {src dst : Scalar} {v : Int} {e : ArithError}
    (h : convert t src dst v = .error e) : e ∈ conversionFaults dst := by
  unfold convert at h
  split at h
  · rename_i hk
    simp [conversionFaults, (kind_exact hk).1, ScalarTypedErrors.convertE_raises_out_of_range h]
  · contradiction
  · contradiction
  · rename_i hk
    split at h
    · contradiction
    · cases h; simp [conversionFaults, (kind_exact hk).1]

/-- **Arithmetic on floats never faults**, and neither does a conversion to one. -/
theorem floats_never_fault {t : Option Width} {s : Scalar} (hs : s.isFloat = true) :
    (∀ op a b, op ≠ .rem → ∃ n, arith t op s a b = .ok n) ∧ (∀ a, ∃ n, negate t s a = .ok n) ∧
      ∀ src v, ∃ n, convert t src s v = .ok n := by
  cases hk : s.kind with
  | exact ty => simp [Scalar.isFloat, hk] at hs
  | float f =>
    refine ⟨fun op a b h => ?_, fun a => ⟨_, by simp only [negate, hk]; rfl⟩, fun src v => ?_⟩
    · cases op <;> first | exact absurd rfl h | exact ⟨_, by simp only [arith, hk, ieee]; rfl⟩
    · cases hs : src.kind <;> exact ⟨_, by simp only [convert, hk, hs]; rfl⟩

theorem compare_total {c : Cmp} {s : Scalar} (h : s = .bool → ordering c = false) (x y : Int) :
    ∃ r, compare c s x y = some r := by
  unfold compare
  split
  · rename_i ty hk
    by_cases hs : ty = .bool
    · subst hs
      have hc := h ((kind_exact hk).2.mpr rfl)
      cases c <;> first | exact ⟨_, rfl⟩ | simp [ordering] at hc
    · exact ScalarTypes.integer_comparison_total c ty x y hs
  · exact ⟨_, rfl⟩

/-- **Every value of a type that may be rendered has a text.** -/
theorem render_total {dec : Bool} {t : Option Width} {r : Rendering} {s : Scalar} {n : Int}
    (hr : printable dec r s = true) (h : fits t s n = true) :
    ∃ text, render t r s n = some text := by
  unfold render
  split
  · rename_i hk
    refine ScalarCallsOutput.render_total (fun he hb => ?_) (fits_exact hk n ▸ h)
    subst he
    simp [printable, (kind_exact hk).2.mpr hb] at hr
  · rename_i hk
    cases r with
    | dec => exact ⟨_, by simp only [h, ↓reduceIte]; rfl⟩
    | hex => exact ⟨_, by simp only [h, ↓reduceIte]; rfl⟩

/-- Only a value has a text. -/
theorem render_fits {t : Option Width} {r : Rendering} {s : Scalar} {n : Int} {text : List Nat}
    (h : render t r s n = some text) : fits t s n = true := by
  unfold render at h
  split at h
  · rename_i hk; rw [fits_exact hk]; exact (ScalarCallsOutput.render_fits h).1
  · split at h
    · assumption
    · contradiction

/-! ## NaN -/

/-- Two numbers are the same value of `s`: equal, or both a NaN of a float type
(`scalar_floats::same_value`). -/
def sameValue (s : Scalar) (a b : Int) : Bool :=
  match s.kind with
  | .exact _ => decide (a = b)
  | .float f => decide (a = b) || Ieee754.sameValue f a.toNat b.toNat

theorem sameValue_decode {s : Scalar} {f : Format} (hk : s.kind = .float f) {a b : Int}
    (h : sameValue s a b = true) : decode f a.toNat = decode f b.toNat := by
  simp only [sameValue, hk, Ieee754.sameValue, Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq,
    Bool.and_eq_true] at h
  rcases h with rfl | h | ⟨ha, hb⟩
  · rfl
  · rw [h]
  · have nan : ∀ d : Datum, d.isNaN = true → d = .nan := by
      intro d hd; cases d <;> first | rfl | simp [Datum.isNaN] at hd
    rw [nan _ ha, nan _ hb]

/-- **No operation tells two NaNs apart.** Operands that are the same value give the same
arithmetic result, comparison, conversion and text, bit for bit, and negations that are
the same value. -/
theorem nan_is_not_observed {t : Option Width} {s : Scalar} (hs : s.isFloat = true)
    {a a' b b' : Int} (fa : fits t s a = true) (fa' : fits t s a' = true)
    (ha : sameValue s a a' = true) (hb : sameValue s b b' = true) :
    (∀ op, arith t op s a b = arith t op s a' b') ∧ (∀ c, compare c s a b = compare c s a' b') ∧
      (∀ dst, convert t s dst a = convert t s dst a') ∧
      (∀ r, render t r s a = render t r s a') ∧
      ∃ n n', negate t s a = .ok n ∧ negate t s a' = .ok n' ∧ sameValue s n n' = true := by
  cases hk : s.kind with
  | exact ty => simp [Scalar.isFloat, hk] at hs
  | float f =>
    have ea := sameValue_decode hk ha
    have eb := sameValue_decode hk hb
    refine ⟨fun op => ?_, fun c => ?_, fun dst => ?_, fun r => ?_, _, _,
      by simp only [negate, hk]; rfl, by simp only [negate, hk]; rfl, ?_⟩
    · simp only [arith, hk, Ieee754.arithBits, ea, eb]
    · simp only [compare, hk, Ieee754.cmpBits, ea, eb]
    · unfold convert
      cases dst.kind <;> simp only [hk, Ieee754.convertBits, Ieee754.toIntBits, ea]
    · cases r <;> simp only [render, hk, fa, fa', ↓reduceIte, FloatText.hexText_congr ea,
        FloatRenderRoundtrip.decText_congr ea]
    · have wa := ((fits_float hk).mp fa).2
      have wa' := ((fits_float hk).mp fa').2
      simp only [sameValue, hk, Ieee754.sameValue, Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq,
        Bool.and_eq_true, Int.toNat_natCast, Int.ofNat_inj, Ieee754.decode_negBits f wa,
        Ieee754.decode_negBits f wa', ea]
      cases hd : decode f a'.toNat with
      | nan => simp [Ieee754.neg, Datum.isNaN]
      | _ =>
        refine .inl ?_
        have h1 : a.toNat = a'.toNat := by
          rw [← Ieee754.encode_decode wa (by rw [ea, hd]; simp),
            ← Ieee754.encode_decode wa' (by rw [hd]; simp), ea]
        rw [h1]

end QCore.ScalarCallsFloats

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

import QCore.Ieee754Ops
import QCore.ScalarCallsOutput

/-! The text of a float in `.qr` sources and output (card
SCALAR-CALLS-TYPE-SOUNDNESS, row R04).

**Literals.** `readLiteral` reads a spelling (character codes) as `digits · 10^scale`,
following the grammar of the Rust `scalar_floats::is_literal_spelling`, and
`literalBits` is that number's value at a format, following `parse_literal`: the exact
number rounded once, or a refusal when it rounds to infinity or is nonzero and rounds
to zero. `readLiteral_spelled` says which number a spelling is, `literalBits_nearest`
that an accepted literal is the nearest value, ties to even, and
`literalBits_overflows_iff` and `literalBits_underflows_iff` exactly which literals
refuse.

**The `hex` text.** `hexText` follows `scalar_floats::render_hex`: `0x1.DIGITSp±E`,
normalised, without trailing zeros. `hexText_value` says that it denotes the value.

The `dec` text of a float is not defined here: it needs the shortest-digit search
(`W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`). No project axiom is used. -/
namespace QCore.FloatText

open QCore.Ieee754
open QCore.ScalarCallsOutput (code decimal hexadecimal number)

/-! ## Reading a literal -/

/-- The number `digits · 10^scale`. -/
structure Literal where
  digits : Nat
  scale : Int
  deriving DecidableEq, Repr

/-- The leading decimal digits of a text, as numbers, and what follows them. -/
def takeDigits : List Nat → List Nat × List Nat
  | [] => ([], [])
  | c :: rest =>
    if 48 ≤ c ∧ c ≤ 57 then ((c - 48) :: (takeDigits rest).1, (takeDigits rest).2)
    else ([], c :: rest)

/-- `[+|-] DIGITS` to the end of the text. -/
def readExponent (text : List Nat) : Option Int :=
  let negative := text.head? = some 45
  let text := if negative ∨ text.head? = some 43 then text.tail else text
  match takeDigits text with
  | (d :: ds, []) =>
    some (if negative then -(number 10 (d :: ds) : Int) else (number 10 (d :: ds) : Int))
  | _ => none

/-- `DIGITS . DIGITS [(e|E) [+|-] DIGITS]` or `DIGITS (e|E) [+|-] DIGITS`. -/
def readLiteral (text : List Nat) : Option Literal :=
  match takeDigits text with
  | ([], _) => none
  | (whole, 46 :: rest) =>
    match takeDigits rest with
    | ([], _) => none
    | (fraction, []) => some ⟨number 10 (whole ++ fraction), -(fraction.length : Int)⟩
    | (fraction, e :: rest) =>
      if e = 101 ∨ e = 69 then
        (readExponent rest).map fun x => ⟨number 10 (whole ++ fraction), x - fraction.length⟩
      else none
  | (whole, e :: rest) =>
    if e = 101 ∨ e = 69 then (readExponent rest).map fun x => ⟨number 10 whole, x⟩ else none
  | (_, []) => none

theorem takeDigits_spelled : ∀ (ds rest : List Nat), (∀ d ∈ ds, d < 10) →
    (∀ c, rest.head? = some c → ¬(48 ≤ c ∧ c ≤ 57)) →
      takeDigits (ds.map code ++ rest) = (ds, rest)
  | [], [], _, _ => rfl
  | [], c :: rest, _, h => by simp only [List.map_nil, List.nil_append, takeDigits, h c rfl, ↓reduceIte]
  | d :: ds, rest, hd, h => by
    have hlt := hd d (by simp)
    have ih := takeDigits_spelled ds rest (fun d hd' => hd d (by simp [hd'])) h
    have hc : code d = 48 + d := by simp [code, hlt]
    simp only [List.map_cons, List.cons_append, takeDigits, ih, hc]
    rw [ite_eq_left (by omega), Nat.add_sub_cancel_left]

/-- An exponent part: `none`, or whether the letter is `E`, the sign (`none` for no
sign, whether it is a minus otherwise) and the digits. -/
abbrev Exponent := Option (Bool × Option Bool × List Nat)

def spellExponent : Exponent → List Nat
  | none => []
  | some (upper, sign, ds) =>
    (if upper then 69 else 101) ::
      ((match sign with
        | none => []
        | some minus => [if minus then 45 else 43]) ++ ds.map code)

def exponentValue : Exponent → Int
  | none => 0
  | some (_, sign, ds) => if sign = some true then -(number 10 ds : Int) else number 10 ds

theorem readExponent_spelled (upper : Bool) (sign : Option Bool) (ds : List Nat)
    (hd : ∀ d ∈ ds, d < 10) (hne : ds ≠ []) :
    ∃ c rest, spellExponent (some (upper, sign, ds)) = c :: rest ∧ (c = 101 ∨ c = 69) ∧
      readExponent rest = some (exponentValue (some (upper, sign, ds))) := by
  have ht := takeDigits_spelled ds [] hd (by simp)
  rw [List.append_nil] at ht
  refine ⟨_, _, rfl, by cases upper <;> simp, ?_⟩
  obtain ⟨d, ds, rfl⟩ := List.exists_cons_of_ne_nil hne
  have hlt := hd d (by simp)
  have hc : code d = 48 + d := by simp [code, hlt]
  rcases sign with _ | _ | _
  · have h1 : ¬ code d = 45 := by omega
    have h2 : ¬ code d = 43 := by omega
    simp [readExponent, exponentValue, h1, h2]; simp [List.map_cons] at ht; simp [ht]
  · simp [readExponent, exponentValue]; simp [List.map_cons] at ht; simp [ht]
  · simp [readExponent, exponentValue]; simp [List.map_cons] at ht; simp [ht]

/-- **What a spelling denotes.** `WHOLE . FRACTION`, with or without an exponent `X`, is
the number with the digits `WHOLE FRACTION`, scaled by `10^(X - |FRACTION|)`; without a
fraction the exponent must be there. -/
theorem readLiteral_spelled {whole fraction : List Nat} {x : Exponent}
    (hw : ∀ d ∈ whole, d < 10) (hf : ∀ d ∈ fraction, d < 10) (hne : whole ≠ [])
    (hx : ∀ u s ds, x = some (u, s, ds) → ds ≠ [] ∧ ∀ d ∈ ds, d < 10) :
    (fraction ≠ [] →
      readLiteral (whole.map code ++ (46 :: (fraction.map code ++ spellExponent x))) =
        some ⟨number 10 (whole ++ fraction), exponentValue x - fraction.length⟩) ∧
    (x ≠ none → readLiteral (whole.map code ++ spellExponent x) =
      some ⟨number 10 whole, exponentValue x⟩) := by
  have head : ∀ c, (spellExponent x).head? = some c → ¬(48 ≤ c ∧ c ≤ 57) := by
    intro c h
    rcases x with _ | ⟨u, s, ds⟩
    · simp [spellExponent] at h
    · cases u <;> simp [spellExponent] at h <;> omega
  obtain ⟨w, ws, rfl⟩ := List.exists_cons_of_ne_nil hne
  constructor
  · intro hfne
    obtain ⟨g, gs, rfl⟩ := List.exists_cons_of_ne_nil hfne
    unfold readLiteral
    rw [takeDigits_spelled _ _ hw (by simp)]
    simp only
    rw [takeDigits_spelled _ _ hf head]
    rcases x with _ | ⟨u, s, ds⟩
    · simp [spellExponent, exponentValue]
    · obtain ⟨hds, hlt⟩ := hx u s ds rfl
      obtain ⟨c, rest, hs, hc, hr⟩ := readExponent_spelled u s ds hlt hds
      simp only [hs, hc, ↓reduceIte, hr, Option.map_some]
  · intro hxne
    unfold readLiteral
    rw [takeDigits_spelled _ _ hw head]
    rcases x with _ | ⟨u, s, ds⟩
    · contradiction
    · obtain ⟨hds, hlt⟩ := hx u s ds rfl
      obtain ⟨c, rest, hs, hc, hr⟩ := readExponent_spelled u s ds hlt hds
      rw [hs]
      rcases hc with rfl | rfl <;> simp [hr]

/-! ## A literal's value -/

/-- Why a literal is no value of a format (`scalar_floats::LiteralError`). -/
inductive LiteralError where
  | overflows
  | underflows
  deriving DecidableEq, Repr

/-- The literal is `num / den` units of the format's least subnormal. -/
def Literal.num (f : Format) (l : Literal) : Nat := l.digits * 10 ^ l.scale.toNat * 2 ^ f.qneg
def Literal.den (l : Literal) : Nat := 10 ^ (-l.scale).toNat

/-- The literal at a format: the exact number rounded once, to nearest, ties to even. -/
def literalBits (f : Format) (l : Literal) : Except LiteralError Nat :=
  match roundMag f (l.num f) l.den with
  | none => .error .overflows
  | some N => if N = 0 ∧ l.digits ≠ 0 then .error .underflows else .ok (encode f (.fin false N))

theorem Literal.den_pos (l : Literal) : 0 < l.den := Nat.pow_pos (by decide)

theorem literalBits_ok {f : Format} {l : Literal} {b : Nat} (h : literalBits f l = .ok b) :
    ∃ N, roundMag f (l.num f) l.den = some N ∧ (N = 0 → l.digits = 0) ∧
      b = encode f (.fin false N) := by
  unfold literalBits at h
  split at h
  · contradiction
  · rename_i N hN
    split at h
    · contradiction
    · rename_i hz
      cases h
      refine ⟨N, hN, fun h0 => ?_, rfl⟩
      cases Nat.eq_zero_or_pos l.digits with
      | inl h => exact h
      | inr h => exact absurd ⟨h0, by omega⟩ hz

/-- **An accepted literal is the nearest value**: a pattern of the format, not negative,
whose magnitude `N` is at least as near to the written number as any other of the
format, the even one at a tie, and zero only for a written zero. -/
theorem literalBits_nearest {f : Format} (hf : f.Valid) {l : Literal} {b : Nat}
    (h : literalBits f l = .ok b) :
    b < 2 ^ f.width ∧ ∃ N, decode f b = .fin false N ∧ Rep f N ∧ (N = 0 → l.digits = 0) ∧
      (∀ K, Rep f K → dist (l.num f) l.den N ≤ dist (l.num f) l.den K) ∧
      ∀ K, Rep f K → K ≠ N → dist (l.num f) l.den K = dist (l.num f) l.den N →
        encodeMag f N % 2 = 0 := by
  obtain ⟨N, hN, hz, rfl⟩ := literalBits_ok h
  have hr := roundMag_rep f hN
  exact ⟨encode_lt hf (d := .fin false N) hr, N, decode_encode hf (d := .fin false N) hr, hr, hz,
    fun _ hK => roundMag_nearest f l.den_pos hN hK,
    fun _ hK hne he => (roundMag_tie_even f hf l.den_pos hN hK hne he).2⟩

/-- **The overflow refusal**: exactly a number at or past the largest finite value plus
half a unit of its last place. -/
theorem literalBits_overflows_iff {f : Format} (hf : f.Valid) {l : Literal} :
    literalBits f l = .error .overflows ↔
      (f.maxN + 2 ^ f.p * 2 ^ f.kmax) * l.den ≤ 2 * l.num f := by
  rw [← roundMag_none_iff f hf l.den_pos]
  unfold literalBits
  split
  · simp_all
  · split <;> simp_all

theorem roundUnb_zero_iff (f : Format) {n d : Nat} (hd : 0 < d) :
    roundUnb f n d = 0 ↔ 2 * n ≤ d := by
  by_cases hlt : n < d
  · have hq : n / d = 0 := Nat.div_eq_of_lt hlt
    have hs : rshift f n d = 0 := rshift_small f (by rw [hq]; exact Nat.two_pow_pos _)
    have hrq : rq f n d = 0 := by simp [rq, ru, hs, hq]
    have hrr : rr f n d = n := by simp [rr, ru, hs, Nat.mod_eq_of_lt hlt]
    have hru : ru f n d = d := by simp [ru, hs]
    unfold roundUnb
    rw [hrq, hrr, hru, hs]
    split <;> rename_i h <;> simp at h ⊢ <;> omega
  · constructor
    · intro h
      -- One unit is a value, and zero is no nearer than it.
      exfalso
      have h1 : UnbRep f 1 := ⟨1, 0, by
        have := Nat.pow_le_pow_right (n := 2) (by decide) (p_pos f); omega, rfl⟩
      have := roundUnb_nearest f hd h1 (n := n)
      rw [h] at this
      unfold dist at this
      simp at this
      split at this <;> omega
    · intro h; omega

/-- **The underflow refusal**: exactly a nonzero number of at most half the least
subnormal. -/
theorem literalBits_underflows_iff {f : Format} {l : Literal} :
    literalBits f l = .error .underflows ↔ l.digits ≠ 0 ∧ 2 * l.num f ≤ l.den := by
  rw [← roundUnb_zero_iff f l.den_pos]
  unfold literalBits roundMag
  split
  · rename_i h
    split at h
    · contradiction
    · rename_i hgt
      simp only [reduceCtorEq, Except.error.injEq, false_iff, not_and]
      intro _ h0; rw [h0] at hgt; omega
  · rename_i N h
    split at h
    · cases h
      split <;> rename_i hz
      · simp [hz.1, hz.2]
      · simp only [reduceCtorEq, false_iff]; exact fun h => hz ⟨h.2, h.1⟩
    · contradiction

/-! ## The `hex` text -/

/-- The character `0`-`9` or `a`-`f`. -/
def lower (d : Nat) : Nat := if d < 10 then 48 + d else 87 + d

/-- Digits without their trailing zeros. -/
def trimmed : List Nat → List Nat
  | [] => []
  | d :: ds => if trimmed ds = [] ∧ d = 0 then [] else d :: trimmed ds

def minus (negative : Bool) : List Nat := if negative then [45] else []

/-- The hexadecimal digits a fraction of the format fills. -/
def hexWidth (f : Format) : Nat := (f.tw + 3) / 4

/-- The fraction's digits of a nonzero magnitude, normalised to a leading 1. -/
def hexFraction (f : Format) (N : Nat) : List Nat :=
  trimmed (hexadecimal (hexWidth f) (N * 16 ^ hexWidth f / 2 ^ ilog2 N))

/-- The `hex` text of a pattern. -/
def hexText (f : Format) (b : Nat) : List Nat :=
  match decode f b with
  | .nan => [110, 97, 110]
  | .inf s => minus s ++ [105, 110, 102]
  | .fin s N =>
    if N = 0 then minus s ++ [48, 120, 48, 112, 43, 48]
    else
      let x : Int := (ilog2 N : Int) - f.qneg
      minus s ++ ([48, 120, 49] ++
        ((if hexFraction f N = [] then [] else 46 :: (hexFraction f N).map lower) ++
          (112 :: (if x < 0 then 45 else 43) :: (decimal 19 x.natAbs).map code)))

theorem trimmed_spec : ∀ (ds : List Nat), ∃ z, ds = trimmed ds ++ List.replicate z 0
  | [] => ⟨0, rfl⟩
  | d :: ds => by
    obtain ⟨z, hz⟩ := trimmed_spec ds
    unfold trimmed
    split
    · rename_i h
      refine ⟨z + 1, ?_⟩
      rw [h.1, List.nil_append] at hz
      rw [h.2, List.nil_append, List.replicate_succ, ← hz]
    · exact ⟨z, by rw [List.cons_append, ← hz]⟩

theorem trimmed_last : ∀ (ds : List Nat), (trimmed ds).getLast? ≠ some 0
  | [] => by simp [trimmed]
  | d :: ds => by
    have ih := trimmed_last ds
    unfold trimmed
    split
    · simp
    · rename_i h
      cases ht : trimmed ds with
      | nil => simpa [ht] using h
      | cons a as => rw [List.getLast?_cons_cons, ← ht]; exact ih

theorem number_zeros (ds : List Nat) : ∀ z,
    number 16 (ds ++ List.replicate z 0) = number 16 ds * 16 ^ z
  | 0 => by simp
  | z + 1 => by
    rw [List.replicate_succ', ← List.append_assoc, ScalarCallsOutput.number_append,
      number_zeros ds z, Nat.pow_succ]
    simp [Nat.mul_assoc]

/-- The digits of a representable magnitude are exact: `N = 1.DIGITS · 2^(log2 N)`. -/
theorem hexFraction_value {f : Format} {N : Nat} (h : UnbRep f N) (h0 : N ≠ 0) :
    N * 16 ^ (hexFraction f N).length =
      (16 ^ (hexFraction f N).length + number 16 (hexFraction f N)) * 2 ^ ilog2 N := by
  have h1 : 2 ^ N.log2 ≤ N := Nat.log2_self_le h0
  have h2 : N < 2 ^ (N.log2 + 1) := Nat.lt_log2_self
  unfold hexFraction
  rw [ilog2_eq]
  generalize hw : hexWidth f = w
  have h16 : 16 ^ w = 2 ^ (4 * w) := by rw [show (16 : Nat) = 2 ^ 4 from rfl, ← Nat.pow_mul]
  -- The division is exact.
  have hdvd : 2 ^ N.log2 ∣ N * 16 ^ w := by
    obtain hc := sig_mul_shift h
    have hs : N.log2 ≤ shift f N + 4 * w := by
      simp only [shift, ilog2_eq]
      simp only [hexWidth] at hw
      omega
    rw [h16]
    refine Nat.dvd_trans (Nat.pow_dvd_pow 2 hs) ?_
    rw [Nat.pow_add]
    refine Nat.mul_dvd_mul ⟨sig f N, ?_⟩ (Nat.dvd_refl _)
    rw [Nat.mul_comm]; exact hc.symm
  obtain ⟨q, hq⟩ := hdvd
  have hpos := Nat.two_pow_pos N.log2
  rw [hq, Nat.mul_div_cancel_left _ hpos]
  have hw0 : 0 < 16 ^ w := Nat.pow_pos (by decide)
  have lo : 16 ^ w ≤ q := by
    refine Nat.le_of_mul_le_mul_left ?_ hpos
    rw [← hq]; exact Nat.mul_le_mul_right _ h1
  have hi : q < 2 * 16 ^ w := by
    refine Nat.lt_of_mul_lt_mul_left (a := 2 ^ N.log2) ?_
    rw [← hq, ← Nat.mul_assoc, ← Nat.pow_succ]
    exact Nat.mul_lt_mul_of_pos_right h2 hw0
  have hm : q % 16 ^ w = q - 16 ^ w := by
    rw [Nat.mod_eq_sub_mod lo, Nat.mod_eq_of_lt (by omega)]
  have hn := ScalarCallsOutput.hexadecimal_number w q
  have hl := ScalarCallsOutput.hexadecimal_length w q
  obtain ⟨z, hz⟩ := trimmed_spec (hexadecimal w q)
  generalize trimmed (hexadecimal w q) = ds at hz ⊢
  rw [hz] at hn hl
  rw [number_zeros, hm] at hn
  simp only [List.length_append, List.length_replicate] at hl
  have hz0 : 0 < 16 ^ z := Nat.pow_pos (by decide)
  refine Nat.eq_of_mul_eq_mul_right hz0 ?_
  rw [Nat.mul_assoc, ← Nat.pow_add, hl, hq, Nat.mul_right_comm, Nat.add_mul, ← Nat.pow_add, hl, hn,
    Nat.mul_comm, show 16 ^ w + (q - 16 ^ w) = q by omega]

/-- **The `hex` text of a finite nonzero value reads back**: `0x1.DIGITSp±E`, where
`N = 1.DIGITS · 2^(E + qneg)` units of `2^(-qneg)`, so the value is `1.DIGITS · 2^E`. The
last digit is not zero, and `E` is in decimal. -/
theorem hexText_value {f : Format} (hf : f.Valid) {b N : Nat} {s : Bool}
    (hb : decode f b = .fin s N) (h0 : N ≠ 0) :
    ∃ ds x, hexText f b = minus s ++ ([48, 120, 49] ++
        ((if ds = [] then [] else 46 :: ds.map lower) ++
          (112 :: (if x < 0 then 45 else 43) :: (decimal 19 (x : Int).natAbs).map code))) ∧
      0 ≤ x + f.qneg ∧
      N * 16 ^ ds.length = (16 ^ ds.length + number 16 ds) * 2 ^ (x + f.qneg).toNat ∧
      ds.getLast? ≠ some 0 := by
  have hv := decode_valid hf b
  rw [hb] at hv
  refine ⟨hexFraction f N, (ilog2 N : Int) - f.qneg, by simp only [hexText, hb, h0, ↓reduceIte],
    by omega, ?_, trimmed_last _⟩
  rw [show ((ilog2 N : Int) - f.qneg + f.qneg).toNat = ilog2 N by omega]
  exact hexFraction_value hv.1 h0

/-- The exponent's digits denote it, in both formats. -/
theorem hexText_exponent {f : Format} (hf : f = binary32 ∨ f = binary64) {b N : Nat} {s : Bool}
    (hb : decode f b = .fin s N) :
    number 10 (decimal 19 ((ilog2 N : Int) - f.qneg).natAbs) = ((ilog2 N : Int) - f.qneg).natAbs := by
  have hval : f.Valid := by
    rcases hf with rfl | rfl
    · exact binary32_valid
    · exact binary64_valid
  have hv := decode_valid hval b
  rw [hb] at hv
  refine ScalarCallsOutput.decimal_number 19 _ ?_
  have hs := shift_le_kmax hv
  simp only [shift] at hs
  rcases hf with rfl | rfl <;> simp [binary32, binary64, Format.kmax, Format.qneg] at hs ⊢ <;> omega

/-- Two NaNs have one text. -/
theorem hexText_congr {f : Format} {a b : Nat} (h : decode f a = decode f b) :
    hexText f a = hexText f b := by simp only [hexText, h]

/-- `1.5`, `-0`, the least subnormals, the largest finite values, an infinity and a NaN
in `hex`: `0x1.8p+0`, `-0x0p+0`, `0x1p-149`, `0x1p-1074`, `0x1.fffffep+127`, `-inf`, `nan`. -/
theorem hexText_examples :
    hexText binary32 0x3FC00000 = [48, 120, 49, 46, 56, 112, 43, 48] ∧
      hexText binary64 0x8000000000000000 = [45, 48, 120, 48, 112, 43, 48] ∧
      hexText binary32 1 = [48, 120, 49, 112, 45, 49, 52, 57] ∧
      hexText binary64 1 = [48, 120, 49, 112, 45, 49, 48, 55, 52] ∧
      hexText binary32 0x7F7FFFFF =
        [48, 120, 49, 46, 102, 102, 102, 102, 102, 101, 112, 43, 49, 50, 55] ∧
      hexText binary64 0xFFF0000000000000 = [45, 105, 110, 102] ∧
      hexText binary32 0xFFC00001 = [110, 97, 110] := by decide +kernel

/-- `0.1` is a different value at each format, `1e39` overflows `f32` only, and `1e-46`
underflows it. `1.`, `.5`, `1` and `1e` are no literals. -/
theorem literal_examples :
    let at_ := fun f text => (readLiteral text).map fun l =>
      match literalBits f l with
      | .ok b => Sum.inl b
      | .error e => Sum.inr e
    let tenth := [48, 46, 49]
    at_ binary32 tenth = some (.inl 0x3DCCCCCD) ∧
      at_ binary64 tenth = some (.inl 0x3FB999999999999A) ∧
      at_ binary32 [49, 101, 51, 57] = some (.inr .overflows) ∧
      at_ binary64 [49, 101, 51, 57] = some (.inl 0x48078287F49C4A1D) ∧
      at_ binary32 [49, 101, 45, 52, 54] = some (.inr .underflows) ∧
      at_ binary32 [48, 46, 48, 69, 43, 57] = some (.inl 0) ∧
      [[49, 46], [46, 53], [49], [49, 101]].all (fun t => (readLiteral t).isNone) = true := by
  decide +kernel

end QCore.FloatText

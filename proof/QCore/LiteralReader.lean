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

import QCore.ScalarTypes

/-! Decimal integer literals of `.qr` sources, from spelling to value (card
`LITERAL-READER-THEOREM`, row R07).

A spelling is text: an optional `-`, then one or more ASCII digits. `Denotes`
says which number a spelling is, by place value and with no bound. `read` is
the reader the compiler's integer sites follow: it accumulates the digits in a
machine integer of the site (its `Carrier`), refuses when that overflows, applies
the sign, and then checks the range of the type the position expects.

`read_iff` is the exact answer for every carrier, type, width and spelling. When
the carrier holds the whole type it is the range rule itself: accepted exactly
when the denoted value is in range (`covered_read_iff`), minimum included.

Floating literals are outside. The reader here is a Lean definition; the Rust
readers are compared with it on `literal_reader.vectors.json`, not proved equal
to it. That the lexer makes one `Integer` token of a maximal run of digits, and
that a site sees `-` as its own token, is read from the code, not modelled. -/
namespace QCore.LiteralReader

open QCore.ScalarTypes

/-! ## What a spelling denotes -/

def digitValue (c : Char) : Option Nat :=
  if 48 ≤ c.toNat ∧ c.toNat ≤ 57 then some (c.toNat - 48) else none

def digitValues : List Char → Option (List Nat)
  | [] => some []
  | c :: cs => (digitValue c).bind fun d => (digitValues cs).map (d :: ·)

/-- Place value: the first of `n` digits counts `10 ^ (n - 1)`. -/
def placeValue : List Nat → Nat
  | [] => 0
  | d :: ds => d * 10 ^ ds.length + placeValue ds

def signed (negative : Bool) (magnitude : Nat) : Int :=
  if negative then -(magnitude : Int) else (magnitude : Int)

/-- `text` is a decimal spelling of `v`: `["-"] DIGIT {DIGIT}`. Leading zeros
are allowed, and `-0` is a spelling of zero. -/
def Denotes (text : List Char) (v : Int) : Prop :=
  ∃ negative ds nums, text = (if negative then ['-'] else []) ++ ds ∧ ds ≠ [] ∧
    digitValues ds = some nums ∧ v = signed negative (placeValue nums)

/-! ## The reader -/

/-- The machine integer a site reads digits into, as the largest magnitude it
accepts without and with a sign. -/
structure Carrier where
  positive : Nat
  negative : Nat
  deriving DecidableEq, Repr

/-- Checked accumulation: refuse a non-digit, and refuse at the first digit
whose running value passes `limit`. -/
def accumulate (limit : Nat) : Nat → List Char → Option Nat
  | acc, [] => some acc
  | acc, c :: cs =>
    match digitValue c with
    | none => none
    | some d => if acc * 10 + d ≤ limit then accumulate limit (acc * 10 + d) cs else none

def magnitude (limit : Nat) (ds : List Char) : Option Nat :=
  if ds = [] then none else accumulate limit 0 ds

def Carrier.read (k : Carrier) : List Char → Option Int
  | [] => none
  | c :: cs =>
    if c = '-' then (magnitude k.negative cs).map (signed true)
    else (magnitude k.positive (c :: cs)).map (signed false)

/-- One literal at a position of type `ty`. `bool` takes no integer literal. -/
def read (k : Carrier) (t : Option Width) (ty : Ty) (text : String) : Option Int :=
  if ty = .bool then none else (k.read text.toList).bind (narrow t ty)

/-- The numbers a carrier can hold. -/
def Carrier.holds (k : Carrier) (v : Int) : Prop :=
  -(k.negative : Int) ≤ v ∧ v ≤ (k.positive : Int)

/-! ## Digits -/

def foldValue : Nat → List Nat → Nat
  | acc, [] => acc
  | acc, d :: ds => foldValue (acc * 10 + d) ds

theorem fold_is_place_value (ds : List Nat) :
    ∀ acc, foldValue acc ds = acc * 10 ^ ds.length + placeValue ds := by
  induction ds with
  | nil => intro acc; simp [foldValue, placeValue]
  | cons d ds ih =>
    intro acc
    simp only [foldValue, placeValue, List.length_cons]
    rw [ih, Nat.add_mul, Nat.pow_succ, Nat.mul_assoc, Nat.mul_comm 10, Nat.add_assoc]

theorem fold_grows (ds : List Nat) : ∀ acc, acc ≤ foldValue acc ds := by
  induction ds with
  | nil => intro acc; exact Nat.le_refl _
  | cons d ds ih =>
    intro acc
    have := ih (acc * 10 + d)
    simp only [foldValue]
    omega

/-- **Refusing at the first overflow is the same as comparing the whole value**
with the limit. -/
theorem accumulate_iff {limit m : Nat} (cs : List Char) :
    ∀ acc, acc ≤ limit →
      (accumulate limit acc cs = some m ↔
        ∃ nums, digitValues cs = some nums ∧ m = foldValue acc nums ∧ m ≤ limit) := by
  induction cs with
  | nil =>
    intro acc hacc
    simp only [accumulate, digitValues, Option.some.injEq, exists_eq_left', foldValue]
    omega
  | cons c cs ih =>
    intro acc _
    simp only [accumulate, digitValues]
    cases hd : digitValue c with
    | none => simp
    | some d =>
      simp only [Option.bind_some]
      split
      · rename_i hle
        rw [ih _ hle]
        constructor
        · rintro ⟨nums, hn, hm, hl⟩
          exact ⟨d :: nums, by simp [hn], hm, hl⟩
        · rintro ⟨nums, hn, hm, hl⟩
          cases hr : digitValues cs with
          | none => simp [hr] at hn
          | some rest =>
            simp only [hr, Option.map_some, Option.some.injEq] at hn
            subst hn
            exact ⟨rest, rfl, hm, hl⟩
      · rename_i hgt
        constructor
        · intro h; contradiction
        · rintro ⟨nums, hn, hm, hl⟩
          cases hr : digitValues cs with
          | none => simp [hr] at hn
          | some rest =>
            simp only [hr, Option.map_some, Option.some.injEq] at hn
            subst hn
            have := fold_grows rest (acc * 10 + d)
            simp only [foldValue] at hm
            omega

theorem magnitude_iff {limit m : Nat} {ds : List Char} :
    magnitude limit ds = some m ↔
      ds ≠ [] ∧ ∃ nums, digitValues ds = some nums ∧ m = placeValue nums ∧ m ≤ limit := by
  unfold magnitude
  split
  · rename_i h; simp [h]
  · rename_i h
    rw [accumulate_iff ds 0 (Nat.zero_le _)]
    simp only [fold_is_place_value, Nat.zero_mul, Nat.zero_add]
    exact ⟨fun x => ⟨h, x⟩, fun x => x.2⟩

theorem minus_is_no_digit {ds : List Char} : digitValues ('-' :: ds) = none := by
  have : digitValue '-' = none := by decide
  simp [digitValues, this]

/-! ## The reader's exact answer -/

theorem carrier_read_iff {k : Carrier} {text : List Char} {v : Int} :
    k.read text = some v ↔ Denotes text v ∧ k.holds v := by
  cases text with
  | nil =>
    simp only [Carrier.read, Denotes]
    constructor
    · intro h; contradiction
    · rintro ⟨⟨negative, ds, nums, htext, hne, _⟩, _⟩
      have := (List.append_eq_nil_iff.mp htext.symm).2
      contradiction
  | cons c cs =>
    simp only [Carrier.read]
    split
    · rename_i hc
      subst hc
      simp only [Option.map_eq_some_iff, magnitude_iff]
      constructor
      · rintro ⟨m, ⟨hne, nums, hn, hm, hl⟩, hv⟩
        refine ⟨⟨true, cs, nums, by simp, hne, hn, by rw [← hm]; exact hv.symm⟩, ?_⟩
        simp only [signed, ite_true] at hv
        constructor <;> omega
      · rintro ⟨⟨negative, ds, nums, htext, hne, hn, hv⟩, hlo, _⟩
        cases negative with
        | false =>
          simp only [Bool.false_eq_true, ite_false, List.nil_append] at htext
          rw [← htext, minus_is_no_digit] at hn
          contradiction
        | true =>
          simp only [ite_true, List.cons_append, List.nil_append, List.cons.injEq, true_and]
            at htext
          subst htext
          refine ⟨placeValue nums, ⟨hne, nums, hn, rfl, ?_⟩, hv.symm⟩
          simp only [signed, ite_true] at hv
          omega
    · rename_i hc
      simp only [Option.map_eq_some_iff, magnitude_iff]
      constructor
      · rintro ⟨m, ⟨hne, nums, hn, hm, hl⟩, hv⟩
        refine ⟨⟨false, c :: cs, nums, by simp, hne, hn, by rw [← hm]; exact hv.symm⟩, ?_⟩
        simp only [signed, Bool.false_eq_true, ite_false] at hv
        constructor <;> omega
      · rintro ⟨⟨negative, ds, nums, htext, hne, hn, hv⟩, _, hhi⟩
        cases negative with
        | true =>
          simp only [ite_true, List.cons_append, List.cons.injEq] at htext
          exact absurd htext.1 hc
        | false =>
          simp only [Bool.false_eq_true, ite_false, List.nil_append] at htext
          subst htext
          refine ⟨placeValue nums, ⟨hne, nums, hn, rfl, ?_⟩, hv.symm⟩
          simp only [signed, Bool.false_eq_true, ite_false] at hv
          omega

/-- **The reader's exact answer**, for every carrier, target, integer type and
text: it returns `v` exactly when the text spells `v`, `v` is a value of the
type, and the carrier can hold `v`. -/
theorem read_iff {k : Carrier} {t : Option Width} {ty : Ty} {text : String} {v : Int} :
    read k t ty text = some v ↔
      ty ≠ .bool ∧ Denotes text.toList v ∧ fits t ty v = true ∧ k.holds v := by
  unfold read
  split
  · rename_i h; simp [h]
  · rename_i h
    simp only [Option.bind_eq_some_iff, carrier_read_iff]
    constructor
    · rintro ⟨n, ⟨hd, hh⟩, hn⟩
      obtain ⟨hf, rfl⟩ := narrow_sound hn
      exact ⟨h, hd, hf, hh⟩
    · rintro ⟨_, hd, hf, hh⟩
      exact ⟨v, ⟨hd, hh⟩, by simp [narrow, hf]⟩

/-- A carrier covers a type when it holds every value of it. -/
def Carrier.covers (k : Carrier) (t : Option Width) (ty : Ty) : Prop :=
  ∀ v, fits t ty v = true → k.holds v

/-- **The range rule on spellings.** Where the carrier covers the type, a
literal is read as `v` exactly when it spells `v` and `v` is in range. -/
theorem covered_read_iff {k : Carrier} {t : Option Width} {ty : Ty} {text : String} {v : Int}
    (integer : ty ≠ .bool) (covered : k.covers t ty) :
    read k t ty text = some v ↔ Denotes text.toList v ∧ fits t ty v = true := by
  rw [read_iff]
  exact ⟨fun h => ⟨h.2.1, h.2.2.1⟩, fun h => ⟨integer, h.1, h.2, covered v h.2⟩⟩

/-- **Refusal is exact too**: a literal is refused exactly when no value of the
type is what it spells. -/
theorem covered_refusal_iff {k : Carrier} {t : Option Width} {ty : Ty} {text : String}
    (integer : ty ≠ .bool) (covered : k.covers t ty) :
    read k t ty text = none ↔ ∀ v, Denotes text.toList v → fits t ty v = false := by
  constructor
  · intro h v hd
    cases hf : fits t ty v with
    | false => rfl
    | true =>
      rw [(covered_read_iff integer covered).mpr ⟨hd, hf⟩] at h
      contradiction
  · intro h
    cases hr : read k t ty text with
    | none => rfl
    | some v =>
      obtain ⟨hd, hf⟩ := (covered_read_iff integer covered).mp hr
      rw [h v hd] at hf
      contradiction

/-- Which covering carrier a site uses does not matter. -/
theorem covering_carriers_agree {j k : Carrier} {t : Option Width} {ty : Ty}
    (integer : ty ≠ .bool) (hj : j.covers t ty) (hk : k.covers t ty) (text : String) :
    read j t ty text = read k t ty text :=
  Option.ext fun v => by
    rw [covered_read_iff integer hj, covered_read_iff integer hk]

/-- A spelling denotes one number. -/
theorem denotes_unique {text : List Char} {v w : Int} (hv : Denotes text v)
    (hw : Denotes text w) : v = w := by
  let k : Carrier := ⟨v.natAbs + w.natAbs, v.natAbs + w.natAbs⟩
  have hkv : k.read text = some v := carrier_read_iff.mpr ⟨hv, by
    simp only [Carrier.holds, k]; omega⟩
  have hkw : k.read text = some w := carrier_read_iff.mpr ⟨hw, by
    simp only [Carrier.holds, k]; omega⟩
  rw [hkv] at hkw
  exact Option.some.inj hkw

/-! ## Every number has a spelling -/

def digitChar (d : Nat) : Char := Char.ofNat (48 + d)

def spellDigits : Nat → Nat → List Char
  | 0, n => [digitChar (n % 10)]
  | fuel + 1, n =>
    if n < 10 then [digitChar n] else spellDigits fuel (n / 10) ++ [digitChar (n % 10)]

/-- The canonical decimal digits of `n`: no leading zero. -/
def spellNat (n : Nat) : List Char := spellDigits n n

def spell (v : Int) : String :=
  String.ofList ((if v < 0 then ['-'] else []) ++ spellNat v.natAbs)

theorem digit_char_value {d : Nat} (h : d < 10) : digitValue (digitChar d) = some d := by
  have : ∀ d : Fin 10, digitValue (digitChar d.val) = some d.val := by decide
  exact this ⟨d, h⟩

theorem digit_values_append {xs ys : List Char} {as bs : List Nat}
    (hx : digitValues xs = some as) (hy : digitValues ys = some bs) :
    digitValues (xs ++ ys) = some (as ++ bs) := by
  induction xs generalizing as with
  | nil => simp only [digitValues, Option.some.injEq] at hx; subst hx; simpa using hy
  | cons c cs ih =>
    simp only [digitValues, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hx
    obtain ⟨d, hd, rest, hr, rfl⟩ := hx
    simp [digitValues, hd, ih hr]

theorem fold_append (as : List Nat) (d : Nat) :
    ∀ acc, foldValue acc (as ++ [d]) = foldValue acc as * 10 + d := by
  induction as with
  | nil => intro acc; rfl
  | cons a as ih => intro acc; exact ih _

theorem place_value_append (as : List Nat) (d : Nat) :
    placeValue (as ++ [d]) = placeValue as * 10 + d := by
  have h := fold_append as d 0
  simpa [fold_is_place_value] using h

theorem spell_digits_value (fuel : Nat) : ∀ n, n ≤ fuel →
    ∃ nums, digitValues (spellDigits fuel n) = some nums ∧ placeValue nums = n ∧
      spellDigits fuel n ≠ [] := by
  induction fuel with
  | zero =>
    intro n hn
    have : n = 0 := by omega
    subst this
    exact ⟨[0], by decide, by decide, by decide⟩
  | succ fuel ih =>
    intro n hn
    simp only [spellDigits]
    split
    · rename_i h
      exact ⟨[n], by simp [digitValues, digit_char_value h], by simp [placeValue], by simp⟩
    · rename_i h
      obtain ⟨nums, hv, hp, _⟩ := ih (n / 10) (by omega)
      have hd : digitValues [digitChar (n % 10)] = some [n % 10] := by
        simp [digitValues, digit_char_value (Nat.mod_lt n (by decide : 0 < 10))]
      refine ⟨nums ++ [n % 10], digit_values_append hv hd, ?_, by simp⟩
      rw [place_value_append, hp]
      omega

/-- **Every integer has a spelling**, and it denotes that integer. -/
theorem spell_denotes (v : Int) : Denotes (spell v).toList v := by
  obtain ⟨nums, hv, hp, hne⟩ := spell_digits_value v.natAbs v.natAbs (Nat.le_refl _)
  refine ⟨decide (v < 0), spellNat v.natAbs, nums, ?_, hne, hv, ?_⟩
  · simp [spell]
  · rw [hp]
    by_cases h : v < 0
    · simp only [signed, h, decide_true, ite_true]; omega
    · simp only [signed, h, decide_false, Bool.false_eq_true, ite_false]; omega

/-- **The spelling of a number is accepted exactly when the number is in range**,
and is then read as that number. -/
theorem spelled_number_is_read_iff {k : Carrier} {t : Option Width} {ty : Ty} (v : Int)
    (integer : ty ≠ .bool) (covered : k.covers t ty) :
    read k t ty (spell v) = some v ↔ fits t ty v = true := by
  rw [covered_read_iff integer covered]
  exact ⟨fun h => h.2, fun h => ⟨spell_denotes v, h⟩⟩

theorem spelled_number_is_refused_iff {k : Carrier} {t : Option Width} {ty : Ty} (v : Int)
    (integer : ty ≠ .bool) (covered : k.covers t ty) :
    read k t ty (spell v) = none ↔ fits t ty v = false := by
  rw [covered_refusal_iff integer covered]
  constructor
  · intro h; exact h v (spell_denotes v)
  · intro h w hw; rw [denotes_unique hw (spell_denotes v)]; exact h

/-- **Both extrema are read and one past each is refused**, at every integer type
that has a range. The signed minimum is the negated spelling of a magnitude the
positive spelling cannot reach. -/
theorem extrema_are_read_and_one_past_refused {k : Carrier} {t : Option Width} {ty : Ty}
    {lo hi : Int} (integer : ty ≠ .bool) (covered : k.covers t ty)
    (range : ty.range t = some (lo, hi)) :
    read k t ty (spell lo) = some lo ∧ read k t ty (spell hi) = some hi ∧
      read k t ty (spell (lo - 1)) = none ∧ read k t ty (spell (hi + 1)) = none := by
  have hle : lo ≤ hi := by
    cases ty <;> cases t <;> simp only [Ty.range, Option.map_none, Option.map_some,
      Option.some.injEq, Prod.mk.injEq] at range <;> try contradiction
    all_goals first
      | omega
      | (rename_i w; cases w <;> simp only [signedRange, unsignedRange, Prod.mk.injEq] at range <;>
          omega)
  rw [spelled_number_is_read_iff _ integer covered, spelled_number_is_read_iff _ integer covered,
    spelled_number_is_refused_iff _ integer covered,
    spelled_number_is_refused_iff _ integer covered]
  simp only [fits, range, Bool.and_eq_true, Bool.and_eq_false_iff, decide_eq_true_eq,
    decide_eq_false_iff_not]
  omega

/-! ## The compiler's integer readers -/

/-- The digit readers behind the sites of `r07_signed_literal_routes.rs`. -/
inductive Reader where
  /-- `i128`, magnitude first and then negated: scalar calls, declared outcomes,
  value statements, extern arguments, the task route's fixed-width literals, record
  fields, FFI. -/
  | wide
  /-- The task route's `i32` operand: `i32` without a sign, `u64` with one. -/
  | taskI32
  /-- `i64`, magnitude first and then negated, then `i32`: the buffer route's own
  `i32` operands. -/
  | bufferI32
  deriving DecidableEq, Repr

def Reader.carrier : Reader → Carrier
  | .wide => ⟨170141183460469231731687303715884105727, 170141183460469231731687303715884105727⟩
  | .taskI32 => ⟨2147483647, 18446744073709551615⟩
  | .bufferI32 => ⟨9223372036854775807, 9223372036854775807⟩

/-- One literal at one reader, under a recorded width. -/
def readAt (reader : Reader) (w : Width) (ty : Ty) (text : String) : Option Int :=
  read reader.carrier (some w) ty text

theorem wide_covers_every_type (t : Option Width) (ty : Ty) : Reader.wide.carrier.covers t ty := by
  intro v h
  obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds h
  simp only [Carrier.holds, Reader.carrier]
  cases ty <;> cases t <;> simp only [Ty.range, Option.map_none, Option.map_some,
    Option.some.injEq, Prod.mk.injEq] at hr <;> try contradiction
  all_goals first
    | omega
    | (rename_i w; cases w <;> simp only [signedRange, unsignedRange, Prod.mk.injEq] at hr <;>
        omega)

theorem every_reader_covers_i32 (reader : Reader) (t : Option Width) :
    reader.carrier.covers t .i32 := by
  intro v h
  obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds h
  simp only [Ty.range, Option.some.injEq, Prod.mk.injEq] at hr
  cases reader <;> simp only [Carrier.holds, Reader.carrier] <;> omega

/-- **The compiler's `i128` reader is the range rule** for `i8` to `i64`, `u8` to
`u64`, and `isize`/`usize` at the recorded width, 32 or 64. -/
theorem wide_reader_is_the_range_rule {w : Width} {ty : Ty} {text : String} {v : Int}
    (integer : ty ≠ .bool) :
    readAt .wide w ty text = some v ↔ Denotes text.toList v ∧ fits (some w) ty v = true :=
  covered_read_iff integer (wide_covers_every_type _ _)

theorem i32_readers_are_the_range_rule (reader : Reader) {w : Width} {text : String} {v : Int} :
    readAt reader w .i32 text = some v ↔ Denotes text.toList v ∧ fits (some w) .i32 v = true :=
  covered_read_iff (by decide) (every_reader_covers_i32 _ _)

theorem wide_reader_extrema {w : Width} {ty : Ty} {lo hi : Int} (integer : ty ≠ .bool)
    (range : ty.range (some w) = some (lo, hi)) :
    readAt .wide w ty (spell lo) = some lo ∧ readAt .wide w ty (spell hi) = some hi ∧
      readAt .wide w ty (spell (lo - 1)) = none ∧ readAt .wide w ty (spell (hi + 1)) = none :=
  extrema_are_read_and_one_past_refused integer (wide_covers_every_type _ _) range

/-! ## Extern call arguments -/

/-- `ValueTyping::integer_argument` over the `i128` reader: one literal at a
declared `source.extern-call.v1` parameter, in a call or an error-arm
disposition. `bool` takes `0` and `1`. Without a recorded target a literal must
be a value of the type at both widths a target can record. -/
def externArgumentAt (t : Option Width) (ty : Ty) (text : String) : Option Int :=
  (Reader.wide.carrier.read text.toList).bind fun v =>
    match t with
    | some w => narrow (some w) ty v
    | none => if fits (some .w32) ty v && fits (some .w64) ty v then some v else none

/-- **The extern argument reader is the range rule**: at every parameter type,
`bool` included, under either recorded width, a literal is accepted exactly when
it spells a value of the type. -/
theorem extern_argument_is_the_range_rule {w : Width} {ty : Ty} {text : String} {v : Int} :
    externArgumentAt (some w) ty text = some v ↔
      Denotes text.toList v ∧ fits (some w) ty v = true := by
  unfold externArgumentAt
  simp only [Option.bind_eq_some_iff, carrier_read_iff]
  constructor
  · rintro ⟨n, ⟨hd, _⟩, hn⟩
    obtain ⟨hf, rfl⟩ := narrow_sound hn
    exact ⟨hd, hf⟩
  · rintro ⟨hd, hf⟩
    exact ⟨v, ⟨hd, wide_covers_every_type _ _ v hf⟩, by simp [narrow, hf]⟩

/-- It is the reader of the compiler's other `i128` sites. -/
theorem extern_argument_is_the_wide_reader {w : Width} {ty : Ty} (integer : ty ≠ .bool)
    (text : String) : externArgumentAt (some w) ty text = readAt .wide w ty text :=
  Option.ext fun v => by
    rw [extern_argument_is_the_range_rule, wide_reader_is_the_range_rule integer]

/-- Both extrema are read and one past each is refused, whatever the type. -/
theorem extern_argument_extrema {w : Width} {ty : Ty} {lo hi : Int} (integer : ty ≠ .bool)
    (range : ty.range (some w) = some (lo, hi)) :
    externArgumentAt (some w) ty (spell lo) = some lo ∧
      externArgumentAt (some w) ty (spell hi) = some hi ∧
      externArgumentAt (some w) ty (spell (lo - 1)) = none ∧
      externArgumentAt (some w) ty (spell (hi + 1)) = none := by
  simp only [extern_argument_is_the_wide_reader integer]
  exact wide_reader_extrema integer range

/-- **With no recorded target** a literal is accepted exactly when it spells a
value of the type at 32 bits and at 64 bits. -/
theorem extern_argument_without_target {ty : Ty} {text : String} {v : Int} :
    externArgumentAt none ty text = some v ↔
      Denotes text.toList v ∧ fits (some .w32) ty v = true ∧ fits (some .w64) ty v = true := by
  unfold externArgumentAt
  simp only [Option.bind_eq_some_iff, carrier_read_iff, Option.ite_none_right_eq_some,
    Bool.and_eq_true, Option.some.injEq]
  constructor
  · rintro ⟨n, ⟨hd, _⟩, hf, rfl⟩
    exact ⟨hd, hf⟩
  · rintro ⟨hd, hf⟩
    exact ⟨v, ⟨hd, wide_covers_every_type _ _ v hf.1⟩, hf, rfl⟩

/-- So an argument admitted without a target is the same argument under every
target that could be recorded, and nothing else is admitted. -/
theorem extern_argument_without_target_is_every_target {ty : Ty} {text : String} {v : Int} :
    externArgumentAt none ty text = some v ↔ ∀ w, externArgumentAt (some w) ty text = some v := by
  rw [extern_argument_without_target]
  simp only [extern_argument_is_the_range_rule]
  constructor
  · rintro ⟨hd, h32, h64⟩ w
    cases w
    · exact ⟨hd, h32⟩
    · exact ⟨hd, h64⟩
  · intro h
    exact ⟨(h .w32).1, (h .w32).2, (h .w64).2⟩

/-- A 32-bit value is a 64-bit value, so this is the 32-bit rule. -/
theorem extern_argument_without_target_is_the_32_bit_rule (ty : Ty) (text : String) :
    externArgumentAt none ty text = externArgumentAt (some .w32) ty text :=
  Option.ext fun v => by
    rw [extern_argument_without_target, extern_argument_is_the_range_rule]
    refine ⟨fun h => ⟨h.1, h.2.1⟩, fun h => ⟨h.1, h.2, ?_⟩⟩
    obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds h.2
    cases ty <;> simp only [Ty.range, Option.map_some, signedRange, unsignedRange,
      Option.some.injEq, Prod.mk.injEq] at hr <;>
      simp only [fits, Ty.range, Option.map_some, signedRange, unsignedRange, Bool.and_eq_true,
        decide_eq_true_eq] <;> omega

/-- Without a recorded target no `isize`/`usize` literal is read at all. -/
theorem no_target_no_literal (k : Carrier) (text : String) :
    read k none .isize text = none ∧ read k none .usize text = none := by
  constructor <;>
  · cases h : read k none _ text with
    | none => rfl
    | some v =>
      have := (read_iff.mp h).2.2.1
      simp [fits, Ty.range] at this

end QCore.LiteralReader

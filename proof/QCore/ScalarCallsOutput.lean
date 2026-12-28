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
import QCore.StdIo

/-! The lines `source.scalar-calls.v1` prints (card SCALAR-CALLS-TYPE-SOUNDNESS,
row R04).

`print(EXPR);` writes an `i32`. `print dec|hex X;` and `log LEVEL dec|hex X;` write
the text of a scalar: `render` is the Rust `scalar_types::render` for `bool` and
the integer types, as character codes. `render_total` says when a value has a text,
and `render_dec_value` and `render_hex_value` say that the text reads back.

The tag a `log` line starts with (`[INFO] `) and the stream a line goes to are the
framing of `std_io`. Here a line keeps its level instead. -/
namespace QCore.ScalarCallsOutput

open QCore.ScalarTypes (Width Ty fits fits_bounds)
open QCore.StdIo (Rendering Level)

/-- What a line statement writes and where. -/
inductive Line where
  | print (r : Rendering)
  | log (l : Level) (r : Rendering)
  deriving DecidableEq, Repr

def Line.rendering : Line → Rendering
  | .print r => r
  | .log _ r => r

def Line.level : Line → Option Level
  | .print _ => none
  | .log l _ => some l

/-- One line of output: the number `print(EXPR);` writes, or a line statement's text
as character codes, on standard output without a level. -/
inductive Event where
  | number (n : Int)
  | text (level : Option Level) (body : List Nat)
  deriving DecidableEq, Repr

/-! ## Digits -/

/-- The character `0`-`9` or `A`-`F`. -/
def code (d : Nat) : Nat := if d < 10 then 48 + d else 55 + d

/-- The decimal digits of `n`, at most `k + 1` of them. -/
def decimal : Nat → Nat → List Nat
  | 0, n => [n % 10]
  | k + 1, n => if n < 10 then [n] else decimal k (n / 10) ++ [n % 10]

/-- The last `k` hexadecimal digits of `n`. -/
def hexadecimal : Nat → Nat → List Nat
  | 0, _ => []
  | k + 1, n => hexadecimal k (n / 16) ++ [n % 16]

/-- The number that digits denote. -/
def number (base : Nat) (digits : List Nat) : Nat := digits.foldl (fun n d => n * base + d) 0

theorem number_append (base : Nat) (ds : List Nat) (d : Nat) :
    number base (ds ++ [d]) = number base ds * base + d := by simp [number]

theorem decimal_number : ∀ (k n : Nat), n < 10 ^ (k + 1) → number 10 (decimal k n) = n
  | 0, n, h => by simp [decimal, number]; omega
  | k + 1, n, h => by
    unfold decimal
    split
    · simp [number]
    · rw [number_append, decimal_number k (n / 10) (by rw [Nat.pow_succ] at h; omega)]
      omega

theorem decimal_digits : ∀ (k n : Nat), ∀ d ∈ decimal k n, d < 10
  | 0, n, d, h => by simp [decimal] at h; omega
  | k + 1, n, d, h => by
    unfold decimal at h
    split at h
    · simp at h; omega
    · rcases List.mem_append.mp h with h | h
      · exact decimal_digits k _ d h
      · simp at h; omega

theorem hexadecimal_number : ∀ (k n : Nat), number 16 (hexadecimal k n) = n % 16 ^ k
  | 0, n => by simp [hexadecimal, number, Nat.mod_one]
  | k + 1, n => by
    rw [hexadecimal, number_append, hexadecimal_number k, Nat.pow_succ, Nat.mul_comm (16 ^ k) 16,
      Nat.mod_mul]
    omega

theorem hexadecimal_length : ∀ (k n : Nat), (hexadecimal k n).length = k
  | 0, _ => rfl
  | k + 1, n => by simp [hexadecimal, hexadecimal_length k]

/-! ## Rendering -/

/-- The hexadecimal digits of a type's bit pattern: its width in bits over 4. -/
def hexDigits (t : Option Width) : Ty → Option Nat
  | .bool => none
  | .i8 | .u8 => some 2
  | .i16 | .u16 => some 4
  | .i32 | .u32 => some 8
  | .i64 | .u64 => some 16
  | .isize | .usize => t.map fun
    | .w32 => 8
    | .w64 => 16

/-- The two's complement pattern of `n` in `k` hexadecimal digits. -/
def pattern (k : Nat) (n : Int) : Nat := (if n < 0 then n + 16 ^ k else n).toNat

/-- The text of a value: `true` or `false`, signed decimal, or `0x` and the bit
pattern at the type's full width. `bool` has no `hex`, and a number outside the type
no text. -/
def render (t : Option Width) (r : Rendering) (s : Ty) (n : Int) : Option (List Nat) :=
  if fits t s n = true then
    match r with
    | .dec =>
      if s = .bool then
        some (if n = 1 then [116, 114, 117, 101] else [102, 97, 108, 115, 101])
      else some ((if n < 0 then [45] else []) ++ (decimal 19 n.natAbs).map code)
    | .hex => (hexDigits t s).map fun k => 48 :: 120 :: (hexadecimal k (pattern k n)).map code
  else none

theorem hexDigits_total {t : Option Width} {s : Ty} (hs : s ≠ .bool)
    (hw : (s.range t).isSome = true) : ∃ k, hexDigits t s = some k := by
  cases s <;> first | exact absurd rfl hs | exact ⟨_, rfl⟩ | (cases t <;> simp_all [Ty.range, hexDigits])

/-- **Every value has a text**, a `bool` in `dec` only. -/
theorem render_total {t : Option Width} {r : Rendering} {s : Ty} {n : Int}
    (hr : r = .hex → s ≠ .bool) (h : fits t s n = true) : ∃ text, render t r s n = some text := by
  simp only [render, h, ↓reduceIte]
  cases r with
  | dec => simp only; split <;> exact ⟨_, rfl⟩
  | hex =>
    obtain ⟨_, _, hw, _⟩ := fits_bounds h
    obtain ⟨k, hk⟩ := hexDigits_total (hr rfl) (by rw [hw]; rfl)
    simp only [hk, Option.map_some]
    exact ⟨_, rfl⟩

/-- Only a value has a text. -/
theorem render_fits {t : Option Width} {r : Rendering} {s : Ty} {n : Int} {text : List Nat}
    (h : render t r s n = some text) : fits t s n = true ∧ (r = .hex → s ≠ .bool) := by
  unfold render at h
  split at h
  · rename_i hf
    refine ⟨hf, ?_⟩
    rintro rfl rfl
    simp [hexDigits] at h
  · contradiction

theorem range_small {t : Option Width} {s : Ty} {lo hi : Int} (h : s.range t = some (lo, hi)) :
    -(10 ^ 20) < lo ∧ hi < 10 ^ 20 := by
  cases s <;> rcases t with _ | _ | _ <;>
    simp [Ty.range, ScalarTypes.signedRange, ScalarTypes.unsignedRange] at h <;> omega

/-- **The `dec` text of an integer reads back**: a minus for a negative one, then
decimal digits of its magnitude. -/
theorem render_dec_value {t : Option Width} {s : Ty} {n : Int} (hs : s ≠ .bool)
    (h : fits t s n = true) : ∃ digits,
      render t .dec s n = some ((if n < 0 then [45] else []) ++ digits.map code) ∧
        number 10 digits = n.natAbs ∧ ∀ d ∈ digits, d < 10 := by
  refine ⟨decimal 19 n.natAbs, by simp [render, h, hs], decimal_number 19 _ ?_,
    decimal_digits 19 _⟩
  obtain ⟨lo, hi, hr, h1, h2⟩ := fits_bounds h
  have := range_small hr
  omega

theorem pattern_spec {t : Option Width} {s : Ty} {n : Int} {k : Nat} (h : fits t s n = true)
    (hk : hexDigits t s = some k) : pattern k n < 16 ^ k ∧ ((pattern k n : Nat) : Int) = n % 16 ^ k := by
  obtain ⟨lo, hi, hr, h1, h2⟩ := fits_bounds h
  cases s <;> rcases t with _ | _ | _ <;>
    simp [Ty.range, ScalarTypes.signedRange, ScalarTypes.unsignedRange, hexDigits] at hr hk <;>
    subst hk <;> simp only [pattern] <;> constructor <;> split <;> omega

/-- **The `hex` text of an integer is its bit pattern**: its digits denote `n` modulo
the type's width. -/
theorem render_hex_value {t : Option Width} {s : Ty} {n : Int} (hs : s ≠ .bool)
    (h : fits t s n = true) : ∃ digits,
      render t .hex s n = some (48 :: 120 :: digits.map code) ∧
        hexDigits t s = some digits.length ∧
        ((number 16 digits : Nat) : Int) = n % 16 ^ digits.length := by
  obtain ⟨_, _, hw, _⟩ := fits_bounds h
  obtain ⟨k, hk⟩ := hexDigits_total hs (by rw [hw]; rfl)
  obtain ⟨hlt, he⟩ := pattern_spec h hk
  refine ⟨hexadecimal k (pattern k n), by simp [render, h, hk], ?_, ?_⟩
  · rw [hexadecimal_length, hk]
  · rw [hexadecimal_length, hexadecimal_number, Nat.mod_eq_of_lt hlt, he]

/-- `-128i8` in both renderings, and what has no text. -/
theorem render_examples :
    render none .dec .i8 (-128) = some [45, 49, 50, 56] ∧
      render none .hex .i8 (-128) = some [48, 120, 56, 48] ∧
      render none .hex .u16 171 = some [48, 120, 48, 48, 65, 66] ∧
      render none .dec .u64 0 = some [48] ∧ render none .hex .bool 1 = none ∧
      render none .dec .u8 256 = none ∧ render none .hex .usize 1 = none ∧
      render (some .w32) .hex .isize (-1) = some [48, 120, 70, 70, 70, 70, 70, 70, 70, 70] := by
  decide

end QCore.ScalarCallsOutput

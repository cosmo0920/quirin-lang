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

import QCore.LiteralReader

/-! Rendered C integer literals (card `LITERAL-READER-THEOREM`, follow-up
`LITERAL-C-RENDERING`, row R07).

`scalarLiteral` transcribes `scalar_types::c_literal`, `sourceI32` transcribes
`c_emit::c_i32`, `taskI32` the `i32` arm of `task_c_emit::scalar`, `callsI32` the
`i32` literal of `scalar_calls_c_emit`, `sharedI32` transcribes
`scalar_types::c_i32_constant`, the one `i32` form of the I/O, buffer, string, socket,
resource-call, task-mutex and extern routes, `externArgument` transcribes
`extern_c_emit::integer_argument`, and `bare` is the undecorated number
`extern_c_emit` writes for a declared outcome inside `i32`. `eval` is a **declared
reading** of the few C11 constant expressions they produce:

* `INTn_C(DIGITS)` and `UINT64_C(DIGITS)` are the denoted number at the macro's
  type, and have a reading only when the number is a value of that type
  (7.20.4.1p2).
* A sign written inside the macro applies to the constant: `INT64_C(-5)` is
  `-5LL` or `-5L`. C11 asks for an unsuffixed integer *constant* there, which `-5`
  is not, so this follows how implementations define the macro, by suffixing.
* An undecorated decimal has type `int` when it fits and `long long`'s range when
  that fits (6.4.4.1p5); past it there is no reading.
* Text binds as C does: a unary `-` before a binary one.
* `INTn_MIN` is the minimum. Unary and binary `-` must stay in the operand's type.
* A cast has a reading only when the value fits, where it preserves it
  (6.3.1.3p1).

Every other case has no reading, never a guessed one. The reading is a definition,
not a C semantics that has been validated, and nothing here is about Clang. The
rendered text is compared with Rust's on `literal_rendering.vectors.json`. -/
namespace QCore.LiteralRendering

open QCore.ScalarTypes QCore.LiteralReader

inductive Expr where
  | int32C (negative : Bool) (digits : List Char)
  | int64C (negative : Bool) (digits : List Char)
  | uint64C (digits : List Char)
  | decimal (digits : List Char)
  | int32Min
  | int64Min
  | paren (e : Expr)
  | negate (e : Expr)
  | minus (a b : Expr)
  | cast (ty : Ty) (e : Expr)
  | truth (b : Bool)
  deriving DecidableEq, Repr

/-! ## Text -/

/-- `scalar_types::c_type`. -/
def cType : Ty → String
  | .bool => "bool"
  | .i8 => "int8_t" | .i16 => "int16_t" | .i32 => "int32_t" | .i64 => "int64_t"
  | .isize => "ptrdiff_t"
  | .u8 => "uint8_t" | .u16 => "uint16_t" | .u32 => "uint32_t" | .u64 => "uint64_t"
  | .usize => "size_t"

def signedText (negative : Bool) (digits : List Char) : String :=
  String.ofList ((if negative then ['-'] else []) ++ digits)

def Expr.text : Expr → String
  | .int32C n ds => "INT32_C(" ++ signedText n ds ++ ")"
  | .int64C n ds => "INT64_C(" ++ signedText n ds ++ ")"
  | .uint64C ds => "UINT64_C(" ++ signedText false ds ++ ")"
  | .decimal ds => signedText false ds
  | .int32Min => "INT32_MIN"
  | .int64Min => "INT64_MIN"
  | .paren e => "(" ++ e.text ++ ")"
  | .negate e => "-" ++ e.text
  | .minus a b => a.text ++ " - " ++ b.text
  | .cast ty e => "((" ++ cType ty ++ ")" ++ e.text ++ ")"
  | .truth b => if b then "true" else "false"

/-! ## The declared reading -/

/-- A value at its C type, only when it is one. The types read here have fixed
widths, except a cast to `ptrdiff_t`/`size_t`, which needs the recorded target. -/
def typed (t : Option Width) (ty : Ty) (v : Int) : Option (Ty × Int) :=
  (narrow t ty v).map (ty, ·)

/-- The constant is read first, at the macro's type; a sign applies to it. -/
def constant (t : Option Width) (ty : Ty) (negative : Bool) (digits : List Char) :
    Option (Ty × Int) :=
  if digits = [] then none
  else (digitValues digits).bind fun nums =>
    if fits t ty (placeValue nums) = true then typed t ty (signed negative (placeValue nums))
    else none

def eval (t : Option Width) : Expr → Option (Ty × Int)
  | .int32C n ds => constant t .i32 n ds
  | .int64C n ds => constant t .i64 n ds
  | .uint64C ds => constant t .u64 false ds
  | .decimal ds => (constant t .i32 false ds).or (constant t .i64 false ds)
  | .int32Min => some (.i32, -2147483648)
  | .int64Min => some (.i64, -9223372036854775808)
  | .paren e => eval t e
  | .negate e => (eval t e).bind fun (ty, v) => typed t ty (-v)
  | .minus a b => (eval t a).bind fun (ty, v) => (eval t b).bind fun (ty', w) =>
      if ty = ty' then typed t ty (v - w) else none
  | .cast ty e => (eval t e).bind fun (_, v) => typed t ty v
  | .truth b => some (.i32, if b then 1 else 0)

/-! ## The renderers -/

/-- `scalar_types::c_literal`, floats excluded. -/
def scalarLiteral (ty : Ty) (v : Int) : Expr :=
  if ty = .bool then .truth (v == 1)
  else .cast ty (.paren
    (if v = -9223372036854775808 then .int64Min
    else if v < 0 ∨ ty.signed = true then .int64C (decide (v < 0)) (spellNat v.natAbs)
    else .uint64C (spellNat v.natAbs)))

/-- `c_emit::c_i32`. -/
def sourceI32 (v : Int) : Expr :=
  if v = -2147483648 then .int32Min
  else if v < 0 then .paren (.negate (.int32C false (spellNat v.natAbs)))
  else .int32C false (spellNat v.natAbs)

/-- The `ScalarOperand::I32` arms of `task_c_emit::scalar`. -/
def taskI32 (v : Int) : Expr :=
  if v = -2147483648 then
    .paren (.minus (.negate (.int32C false (spellNat 2147483647))) (.int32C false (spellNat 1)))
  else if v < 0 then .paren (.negate (.int32C false (spellNat v.natAbs)))
  else .int32C false (spellNat v.natAbs)

/-- `INT32_C({value})`, written directly. It has no reading at the minimum. -/
def plainI32 (v : Int) : Expr := .int32C (decide (v < 0)) (spellNat v.natAbs)

/-- `scalar_types::c_i32_constant`. -/
def sharedI32 (v : Int) : Expr := if v = -2147483648 then .int32Min else plainI32 v

/-- The `i32` literal of `scalar_calls_c_emit`. -/
def callsI32 (v : Int) : Expr := .cast .i32 (.int64C (decide (v < 0)) (spellNat v.natAbs))

/-- The number as Rust prints it, with no macro. -/
def bare (v : Int) : Expr :=
  if v < 0 then .negate (.decimal (spellNat v.natAbs)) else .decimal (spellNat v.natAbs)

/-- `extern_c_emit::integer_argument`. -/
def externArgument (v : Int) : Expr :=
  if v = -9223372036854775808 then .int64Min
  else if 9223372036854775807 < v then .uint64C (spellNat v.natAbs)
  else bare v

inductive Form where
  | scalar | sourceI32 | taskI32 | callsI32 | sharedI32 | bare | externArgument
  deriving DecidableEq, Repr

def render : Form → Ty → Int → Expr
  | .scalar, ty, v => scalarLiteral ty v
  | .sourceI32, _, v => LiteralRendering.sourceI32 v
  | .taskI32, _, v => LiteralRendering.taskI32 v
  | .callsI32, _, v => LiteralRendering.callsI32 v
  | .sharedI32, _, v => LiteralRendering.sharedI32 v
  | .bare, _, v => LiteralRendering.bare v
  | .externArgument, _, v => LiteralRendering.externArgument v

/-- Whether `text` is what the form writes for `v`. -/
def rendersAs (form : Form) (ty : Ty) (v : Int) (text : String) : Bool :=
  (render form ty v).text == text

/-- The forms written with no type of their own: they are read where they are
used, converted to `ty` (a declared parameter's, 6.5.2.2p7). -/
def Form.converted : Form → Bool
  | .bare | .externArgument => true
  | _ => false

/-- Whether the written expression has a reading, and it is `v` at `ty`. -/
def denotes (form : Form) (w : Width) (ty : Ty) (v : Int) : Bool :=
  let written := render form ty v
  eval (some w) (if form.converted then .cast ty written else written) == some (ty, v)

/-! ## Rendered literals denote their value -/

theorem typed_of_fits {t : Option Width} {ty : Ty} {v : Int} (h : fits t ty v = true) :
    typed t ty v = some (ty, v) := by
  simp [typed, narrow, h]

theorem constant_of_spelling {t : Option Width} {ty : Ty} {negative : Bool} {n : Nat}
    (hc : fits t ty n = true) (hv : fits t ty (signed negative n) = true) :
    constant t ty negative (spellNat n) = some (ty, signed negative n) := by
  obtain ⟨nums, hn, hp, hne⟩ := spell_digits_value n n (Nat.le_refl _)
  have hne' : spellNat n ≠ [] := hne
  have hn' : digitValues (spellNat n) = some nums := hn
  unfold constant
  simp only [hne', ite_false, hn', Option.bind_some, hp, hc]
  simpa using typed_of_fits hv

theorem fixed_range_bounds {t : Option Width} {ty : Ty} {v : Int} (h : fits t ty v = true) :
    -9223372036854775808 ≤ v ∧ v ≤ 18446744073709551615 ∧
      (ty.signed = true → v ≤ 9223372036854775807) := by
  obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds h
  cases ty <;> cases t <;> simp only [Ty.range, Option.map_none, Option.map_some,
    Option.some.injEq, Prod.mk.injEq] at hr <;> try contradiction
  all_goals simp only [Ty.signed, Bool.false_eq_true, false_implies, true_implies, and_true]
  all_goals first
    | omega
    | (rename_i w; cases w <;> simp only [signedRange, unsignedRange, Prod.mk.injEq] at hr <;>
        omega)

/-- **`c_literal` denotes its value** at every integer type and recorded width,
each minimum included: the rendered expression has type `ty` and value `v`. -/
theorem scalar_literal_denotes {t : Option Width} {ty : Ty} {v : Int} (integer : ty ≠ .bool)
    (value : fits t ty v = true) : eval t (scalarLiteral ty v) = some (ty, v) := by
  obtain ⟨hlo, hhi, hs⟩ := fixed_range_bounds value
  unfold scalarLiteral
  rw [ite_eq_right integer]
  simp only [eval]
  suffices h : ∃ c, eval t (if v = -9223372036854775808 then .int64Min
      else if v < 0 ∨ ty.signed = true then .int64C (decide (v < 0)) (spellNat v.natAbs)
      else .uint64C (spellNat v.natAbs)) = some (c, v) by
    obtain ⟨c, hc⟩ := h
    rw [hc]
    exact typed_of_fits value
  split
  · rename_i hm
    exact ⟨.i64, by rw [hm]; rfl⟩
  · rename_i hm
    have hsign : signed (decide (v < 0)) v.natAbs = v := by
      by_cases h : v < 0 <;> simp only [signed, h, decide_true, decide_false, Bool.false_eq_true,
        ite_true, ite_false] <;> omega
    split
    · rename_i hneg
      have hle : v ≤ 9223372036854775807 := by
        rcases hneg with h | h
        · omega
        · exact hs h
      refine ⟨.i64, ?_⟩
      simp only [eval]
      rw [constant_of_spelling, hsign]
      · exact fits_of_bounds rfl (by omega) (by omega)
      · rw [hsign]; exact fits_of_bounds rfl (by omega) (by omega)
    · rename_i hneg
      have hpos : 0 ≤ v := by
        have := not_or.mp hneg
        omega
      have hv : signed false v.natAbs = v := by
        simp only [signed, Bool.false_eq_true, ite_false]; omega
      refine ⟨.u64, ?_⟩
      simp only [eval]
      rw [constant_of_spelling, hv]
      · exact fits_of_bounds rfl (by omega) (by omega)
      · rw [hv]; exact fits_of_bounds rfl (by omega) (by omega)

/-- `true` and `false` are the `int` constants 1 and 0 (C11 7.18p3). -/
theorem bool_literal_denotes {t : Option Width} {v : Int} (value : fits t .bool v = true) :
    eval t (scalarLiteral .bool v) = some (.i32, v) := by
  obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds value
  simp only [Ty.range, Option.some.injEq, Prod.mk.injEq] at hr
  have : v = 0 ∨ v = 1 := by omega
  rcases this with rfl | rfl <;> rfl

theorem small_constant {t : Option Width} {n : Nat} (h : n ≤ 2147483647) :
    eval t (.int32C false (spellNat n)) = some (.i32, (n : Int)) := by
  have hv : signed false n = (n : Int) := by simp [signed]
  simp only [eval]
  rw [constant_of_spelling, hv]
  · exact fits_of_bounds rfl (by omega) (by omega)
  · rw [hv]; exact fits_of_bounds rfl (by omega) (by omega)

theorem negated_constant {t : Option Width} {n : Nat} (h : n ≤ 2147483647) :
    eval t (.negate (.int32C false (spellNat n))) = some (.i32, -(n : Int)) := by
  rw [eval, small_constant h]
  exact typed_of_fits (fits_of_bounds rfl (by omega) (by omega))

theorem i32_bounds {t : Option Width} {v : Int} (value : fits t .i32 v = true) :
    -2147483648 ≤ v ∧ v ≤ 2147483647 := by
  obtain ⟨lo, hi, hr, hl, hh⟩ := fits_bounds value
  simp only [Ty.range, Option.some.injEq, Prod.mk.injEq] at hr
  omega

/-- **`c_i32` denotes its value**, `INT32_MIN` included. -/
theorem source_i32_denotes {t : Option Width} {v : Int} (value : fits t .i32 v = true) :
    eval t (sourceI32 v) = some (.i32, v) := by
  obtain ⟨hl, hh⟩ := i32_bounds value
  unfold sourceI32
  split
  · rename_i h; rw [h]; rfl
  · split
    · rw [eval, negated_constant (by omega)]
      simp only [Option.some.injEq, Prod.mk.injEq, true_and]; omega
    · rw [small_constant (by omega)]
      simp only [Option.some.injEq, Prod.mk.injEq, true_and]; omega

/-- **The task route's `i32` operand denotes its value**; the minimum is
`(-INT32_C(2147483647) - INT32_C(1))`, which never leaves the type. -/
theorem task_i32_denotes {t : Option Width} {v : Int} (value : fits t .i32 v = true) :
    eval t (taskI32 v) = some (.i32, v) := by
  obtain ⟨hl, hh⟩ := i32_bounds value
  unfold taskI32
  split
  · rename_i h
    rw [eval, eval, negated_constant (by omega), small_constant (by omega), h]
    have hmin : fits t .i32 (-2147483648) = true := h ▸ value
    exact typed_of_fits hmin
  · split
    · rw [eval, negated_constant (by omega)]
      simp only [Option.some.injEq, Prod.mk.injEq, true_and]; omega
    · rw [small_constant (by omega)]
      simp only [Option.some.injEq, Prod.mk.injEq, true_and]; omega

/-- `INT32_C(value)` denotes every `i32` **except the minimum**. -/
theorem plain_i32_denotes {t : Option Width} {v : Int} (value : fits t .i32 v = true)
    (not_minimum : v ≠ -2147483648) : eval t (plainI32 v) = some (.i32, v) := by
  obtain ⟨hl, hh⟩ := i32_bounds value
  have hsign : signed (decide (v < 0)) v.natAbs = v := by
    by_cases h : v < 0 <;> simp only [signed, h, decide_true, decide_false, Bool.false_eq_true,
      ite_true, ite_false] <;> omega
  simp only [plainI32, eval]
  rw [constant_of_spelling, hsign]
  · exact fits_of_bounds rfl (by omega) (by omega)
  · rw [hsign]; exact value

/-- `INT32_C(-2147483648)` has no reading: its constant, 2147483648, is not an
`int32_t` value, so C11 does not say what the macro gives. -/
theorem plain_i32_minimum_has_no_reading (t : Option Width) :
    eval t (plainI32 (-2147483648)) = none := by
  cases t with
  | none => decide
  | some w => cases w <;> decide

/-- **The shared `i32` constant denotes its value at `int32_t`**, minimum
included: `c_i32_constant` is the direct form everywhere else and `INT32_MIN`
there. -/
theorem shared_i32_denotes {t : Option Width} {v : Int} (value : fits t .i32 v = true) :
    eval t (sharedI32 v) = some (.i32, v) := by
  unfold sharedI32
  split
  · rename_i h; rw [h]; rfl
  · rename_i h; exact plain_i32_denotes value h

/-- Away from the minimum the shared constant is the text it always was. -/
theorem shared_i32_keeps_its_text {v : Int} (h : v ≠ -2147483648) :
    (sharedI32 v).text = (plainI32 v).text := by
  simp [sharedI32, h]

/-- **The scalar-calls `i32` literal denotes its value**, minimum included: the
constant is 64 bits wide. -/
theorem calls_i32_denotes {t : Option Width} {v : Int} (value : fits t .i32 v = true) :
    eval t (callsI32 v) = some (.i32, v) := by
  obtain ⟨hl, hh⟩ := i32_bounds value
  have hsign : signed (decide (v < 0)) v.natAbs = v := by
    by_cases h : v < 0 <;> simp only [signed, h, decide_true, decide_false, Bool.false_eq_true,
      ite_true, ite_false] <;> omega
  simp only [callsI32, eval]
  rw [constant_of_spelling, hsign]
  · exact typed_of_fits value
  · exact fits_of_bounds rfl (by omega) (by omega)
  · rw [hsign]; exact fits_of_bounds rfl (by omega) (by omega)

theorem constant_past_type {t : Option Width} {ty : Ty} {negative : Bool} {n : Nat}
    (h : fits t ty n = false) : constant t ty negative (spellNat n) = none := by
  obtain ⟨nums, hn, hp, hne⟩ := spell_digits_value n n (Nat.le_refl _)
  have hne' : spellNat n ≠ [] := hne
  have hn' : digitValues (spellNat n) = some nums := hn
  simp [constant, hne', hn', hp, h]

theorem decimal_reading {t : Option Width} {n : Nat} (h : n ≤ 9223372036854775807) :
    ∃ c, (c = .i32 ∨ c = .i64) ∧ eval t (.decimal (spellNat n)) = some (c, (n : Int)) ∧
      fits t c (-(n : Int)) = true := by
  have hv : signed false n = (n : Int) := by simp [signed]
  simp only [eval]
  by_cases hs : n ≤ 2147483647
  · refine ⟨.i32, .inl rfl, ?_, fits_of_bounds rfl (by omega) (by omega)⟩
    have hf : fits t .i32 (n : Int) = true := fits_of_bounds rfl (by omega) (by omega)
    rw [constant_of_spelling hf (by rw [hv]; exact hf), hv]
    rfl
  · refine ⟨.i64, .inr rfl, ?_, fits_of_bounds rfl (by omega) (by omega)⟩
    have hf : fits t .i64 (n : Int) = true := fits_of_bounds rfl (by omega) (by omega)
    have hp : fits t .i32 (n : Int) = false := by
      cases hc : fits t .i32 (n : Int) with
      | false => rfl
      | true => have := i32_bounds hc; omega
    rw [constant_past_type hp, constant_of_spelling hf (by rw [hv]; exact hf), hv]
    rfl

/-- **A bare number denotes itself** wherever it lies strictly between the `i64`
minimum and one past the maximum. -/
theorem bare_denotes {t : Option Width} {v : Int} (low : -9223372036854775808 < v)
    (high : v ≤ 9223372036854775807) : ∃ c, eval t (bare v) = some (c, v) := by
  obtain ⟨c, _, hc, hneg⟩ := decimal_reading (t := t) (n := v.natAbs) (by omega)
  unfold bare
  split
  · refine ⟨c, ?_⟩
    rw [eval, hc]
    have : -(v.natAbs : Int) = v := by omega
    rw [this] at hneg
    simpa only [Option.bind_some, this] using typed_of_fits hneg
  · refine ⟨c, ?_⟩
    rw [hc]
    have : (v.natAbs : Int) = v := by omega
    rw [this]

/-- `-9223372036854775808` has no reading: its constant fits no signed type. -/
theorem bare_i64_minimum_has_no_reading (t : Option Width) :
    eval t (bare (-9223372036854775808)) = none := by
  cases t with
  | none => decide
  | some w => cases w <;> decide

/-- **An extern argument denotes itself** at every value some 64-bit type holds,
the `i64` minimum and the `u64` maximum included. -/
theorem extern_argument_denotes {t : Option Width} {v : Int} (low : -9223372036854775808 ≤ v)
    (high : v ≤ 18446744073709551615) : ∃ c, eval t (externArgument v) = some (c, v) := by
  unfold externArgument
  split
  · rename_i h; exact ⟨.i64, by rw [h]; rfl⟩
  · split
    · have hv : signed false v.natAbs = v := by
        simp only [signed, Bool.false_eq_true, ite_false]; omega
      refine ⟨.u64, ?_⟩
      simp only [eval]
      rw [constant_of_spelling, hv]
      · exact fits_of_bounds rfl (by omega) (by omega)
      · rw [hv]; exact fits_of_bounds rfl (by omega) (by omega)
    · exact bare_denotes (by omega) (by omega)

/-- **The argument the callee receives is the literal**: converted to the
parameter's type, at every type and recorded width, the expression is `v`. -/
theorem extern_argument_at_its_parameter {t : Option Width} {ty : Ty} {v : Int}
    (value : fits t ty v = true) :
    eval t (.cast ty (externArgument v)) = some (ty, v) := by
  obtain ⟨hl, hh, _⟩ := fixed_range_bounds value
  obtain ⟨c, hc⟩ := extern_argument_denotes (t := t) hl hh
  rw [eval, hc]
  exact typed_of_fits value

/-- Strictly inside `i64` an argument is the bare number it always was. -/
theorem extern_argument_keeps_its_text {v : Int} (low : -9223372036854775808 < v)
    (high : v ≤ 9223372036854775807) : (externArgument v).text = (bare v).text := by
  have h₁ : v ≠ -9223372036854775808 := by omega
  have h₂ : ¬ 9223372036854775807 < v := by omega
  simp [externArgument, h₁, h₂]

/-- **From an extern argument's spelling to the callee**: an accepted literal is
the value its C expression denotes at the parameter's type. -/
theorem read_extern_argument_is_rendered {w : Width} {ty : Ty} {text : String} {v : Int}
    (accepted : externArgumentAt (some w) ty text = some v) :
    Denotes text.toList v ∧ eval (some w) (.cast ty (externArgument v)) = some (ty, v) := by
  obtain ⟨hd, hf⟩ := extern_argument_is_the_range_rule.mp accepted
  exact ⟨hd, extern_argument_at_its_parameter hf⟩

/-- **From source spelling to C**: what the `i128` readers accept is what the
rendered literal denotes. -/
theorem read_literal_is_rendered {w : Width} {ty : Ty} {text : String} {v : Int}
    (accepted : readAt .wide w ty text = some v) :
    Denotes text.toList v ∧ eval (some w) (scalarLiteral ty v) = some (ty, v) := by
  obtain ⟨integer, hd, hf, _⟩ := read_iff.mp accepted
  exact ⟨hd, scalar_literal_denotes integer hf⟩

end QCore.LiteralRendering

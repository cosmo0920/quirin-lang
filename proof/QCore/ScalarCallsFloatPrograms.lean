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

import QCore.ScalarCallsPrinting
import QCore.ScalarCallsAdmission

/-! Programs with `f32` and `f64` in `QCore.ScalarCallsTyping` (card
SCALAR-CALLS-TYPE-SOUNDNESS): the decision that `scalar_calls_floats.vectors.json`
compares, in which a NaN is a NaN, the link to the effect rule of `QCore.FloatTypes`,
and what goes wrong without each rule. The theorem about every program is
`ScalarCallsTyping.checked_program_is_sound`. -/
namespace QCore.ScalarCallsFloatPrograms

open QCore.ScalarCallsTyping QCore.ScalarCallsConstructs QCore.ScalarCallsPrinting
open QCore.FloatTypes (Effect Site)

/-! ## The decision -/

/-- The value with any NaN replaced by the quiet one (`scalar_floats::canonical`). -/
def canonical (s : Scalar) (n : Int) : Int :=
  match s.kind with
  | .exact _ => n
  | .float f =>
    match Ieee754.decode f n.toNat with
    | .nan => Ieee754.encode f .nan
    | _ => n

def canonicalAll : List Scalar → List Int → List Int
  | s :: ss, n :: ns => canonical s n :: canonicalAll ss ns
  | _, ns => ns

/-- An outcome of the result type `ty`, up to the payloads and signs of its NaNs. -/
def canonicalOutcome (w : World) (ty : Ty) : Outcome → Outcome
  | .value n =>
    match ty with
    | .scalar s => .value (canonical s n)
    | _ => .value n
  | .record ns => .record (canonicalAll ((layout w ty).getD []) ns)
  | o => o

/-- `ScalarCallsPrinting.observe`, comparing a NaN as a NaN. -/
def observeFloats (c : Module) : Observed :=
  let seen := observe c
  match c.program[c.entry]? with
  | none => seen
  | some f => { seen with outcome := canonicalOutcome ⟨c.target, c.records⟩ f.result seen.outcome }

theorem observeFloats_never_stuck (c : Module) : (observeFloats c).outcome ≠ .stuck := by
  have h := observe_never_stuck c
  unfold observeFloats
  simp only
  split
  · exact h
  · revert h
    generalize (observe c).outcome = o
    cases o <;> simp [canonicalOutcome]
    split <;> simp

/-- Two values of a type have one canonical form exactly when they are the same value:
equal, or two NaNs. -/
theorem canonical_eq_iff {s : Scalar} {a b : Int}
    (ha : ScalarCallsFloats.fits none s a = true) (hb : ScalarCallsFloats.fits none s b = true) :
    canonical s a = canonical s b ↔ ScalarCallsFloats.sameValue s a b = true := by
  cases hk : s.kind with
  | exact ty => simp [canonical, ScalarCallsFloats.sameValue, hk]
  | float f =>
    have hv := (ScalarCallsFloats.kind_float hk).2.1
    obtain ⟨a0, wa⟩ := (ScalarCallsFloats.fits_float hk).mp ha
    obtain ⟨b0, wb⟩ := (ScalarCallsFloats.fits_float hk).mp hb
    -- A pattern that is no NaN decodes and encodes to itself.
    have back : ∀ {n : Int}, 0 ≤ n → Ieee754.decode f n.toNat ≠ .nan →
        canonical s n = n ∧ Ieee754.decode f (canonical s n).toNat = Ieee754.decode f n.toNat := by
      intro n _ h
      have : canonical s n = n := by
        simp only [canonical, hk]
      exact ⟨this, by rw [this]⟩
    have quiet : ∀ {n : Int}, Ieee754.decode f n.toNat = .nan →
        canonical s n = Ieee754.encode f .nan := by
      intro n h; simp only [canonical, hk, h]
    have nan : Ieee754.decode f (Ieee754.encode f .nan) = .nan :=
      Ieee754.decode_encode hv (d := .nan) trivial
    constructor
    · intro h
      by_cases na : Ieee754.decode f a.toNat = .nan
      · by_cases nb : Ieee754.decode f b.toNat = .nan
        · simp [ScalarCallsFloats.sameValue, hk, Ieee754.sameValue, na, nb, Ieee754.Datum.isNaN]
        · rw [quiet na] at h
          have := (back b0 nb).2
          rw [← h, Int.toNat_natCast, nan] at this
          exact absurd this.symm nb
      · by_cases nb : Ieee754.decode f b.toNat = .nan
        · rw [quiet nb] at h
          have := (back a0 na).2
          rw [h, Int.toNat_natCast, nan] at this
          exact absurd this.symm na
        · rw [(back a0 na).1, (back b0 nb).1] at h
          simp [ScalarCallsFloats.sameValue, hk, h]
    · intro h
      have he := ScalarCallsFloats.sameValue_decode hk h
      by_cases na : Ieee754.decode f a.toNat = .nan
      · rw [quiet na, quiet (he ▸ na)]
      · have nb : Ieee754.decode f b.toNat ≠ .nan := he ▸ na
        have : a.toNat = b.toNat := by
          rw [← Ieee754.encode_decode wa na, ← Ieee754.encode_decode wb nb, he]
        rw [(back a0 na).1, (back b0 nb).1]
        omega

/-! ## The fragment and the compiler's checker -/

/-- **The fragment only refuses more.** What `check` accepts, the checker that also lets
the `dec` line of a float through accepts, with the same typed program. -/
theorem check_is_a_restriction {w : World} {p : List Function} {tp : List TFunction}
    (h : check w p = some tp) : checkWith true w p = some tp := by
  have stmt : ∀ {S : Scope} {s : Stmt} {locals : List Ty} {x : TStmt × List Ty},
      elabStmt S false locals s = some x → elabStmt S true locals s = some x := by
    intro S s locals x h
    cases s with
    | line l e =>
      simp only [elabStmt, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨found, hf, h⟩ := h
      refine ⟨found, hf, ?_⟩
      split at h
      · split at h
        · rename_i s _ hp
          have hp : ScalarCallsFloats.printable true l.rendering s = true := by
            revert hp
            cases l.rendering <;> simp [ScalarCallsFloats.printable]
          simp only [hp, ↓reduceIte, h]
        · contradiction
      · contradiction
    | _ => exact h
  have stmts : ∀ {S : Scope} (body : List Stmt) {locals : List Ty} {r : List TStmt × List Ty},
      elabStmts S false locals body = some r → elabStmts S true locals body = some r := by
    intro S body
    induction body with
    | nil => exact fun h => h
    | cons s rest ih =>
      intro locals r h
      simp only [elabStmts, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h ⊢
      obtain ⟨x, hx, y, hy, rfl⟩ := h
      exact ⟨x, stmt hx, y, ih hy, rfl⟩
  have block : ∀ {S : Scope} {result : Ty} (b : Block) {locals : List Ty} {errors : Nat}
      {x : TBlock}, elabBlock S false result b locals errors = some x →
        elabBlock S true result b locals errors = some x := by
    intro S result b
    induction b with
    | ret body e =>
      intro locals errors x h
      simp only [elabBlock, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨y, hy, h⟩ := h
      exact ⟨y, stmts body hy, h⟩
    | raise body r =>
      intro locals errors x h
      simp only [elabBlock, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨y, hy, h⟩ := h
      exact ⟨y, stmts body hy, h⟩
    | handle body f args first ok err ihok iherr =>
      intro locals errors x h
      simp only [elabBlock, Option.bind_eq_some_iff] at h ⊢
      obtain ⟨y, hy, h⟩ := h
      refine ⟨y, stmts body hy, ?_⟩
      split at h
      · contradiction
      · split at h
        · split at h
          · rename_i hc
            simp only [Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
            obtain ⟨xs, hxs, a, ha, b, hb, rfl⟩ := h
            simp only [hc, ↓reduceIte, hxs, ihok ha, iherr hb, Option.bind_some, Option.map_some]
          · contradiction
        · contradiction
  have functions : ∀ {sigs : List Sig} (p : List Function) {tp : List TFunction},
      elabFunctions false w sigs p = some tp → elabFunctions true w sigs p = some tp := by
    intro sigs p
    induction p with
    | nil => exact fun h => h
    | cons f rest ih =>
      intro tp h
      simp only [elabFunctions, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h ⊢
      obtain ⟨x, hx, xs, hxs, rfl⟩ := h
      refine ⟨x, ?_, xs, ih hxs, rfl⟩
      simp only [elabFunction] at hx ⊢
      split at hx
      · obtain ⟨b, hb, rfl⟩ := Option.map_eq_some_iff.mp hx
        simp only [*, ↓reduceIte, block f.body hb, Option.map_some]
      · contradiction
  simp only [check, checkWith] at h ⊢
  split at h
  · contradiction
  · rename_i hs
    simp only [hs, ↓reduceIte]
    simp only [Option.bind_eq_some_iff] at h ⊢
    obtain ⟨tp', he, h⟩ := h
    exact ⟨tp', functions p he, h⟩

/-! ## The effect rule of `QCore.FloatTypes` -/

/-- What the abstract effect rule reads of a typed function. -/
def sites (f : TFunction) : FloatTypes.Fn :=
  ⟨[Effect.partialEq, .partialOrd].filter f.row.compares,
    f.body.compares.map .floatCmp ++ f.body.calls.map .call⟩

/-- **An accepted program is admitted by the abstract effect rule**, so its theorems
hold of accepted programs: no undeclared float comparison is reached. -/
theorem accepted_is_admitted {w : World} {p : List Function} {tp : List TFunction}
    (h : check w p = some tp) : FloatTypes.Admitted (tp.map sites) := by
  obtain ⟨_, _, _, _, _, ⟨C, hc⟩, _⟩ := check_sound h
  have at_ : ∀ {i : Nat} {g : FloatTypes.Fn}, (tp.map sites)[i]? = some g →
      ∃ tf, tp[i]? = some tf ∧ sites tf = g := by
    intro i g hg
    simpa [List.getElem?_map, Option.map_eq_some_iff] using hg
  have derived : ∀ {i : Nat} {e : Effect}, FloatTypes.Reaches (tp.map sites) i e →
      C e i = true := by
    intro i e r
    induction r with
    | here hf hs =>
      obtain ⟨tf, htf, rfl⟩ := at_ hf
      refine (hc _ _ tf htf).1 (List.contains_iff_mem.mpr ?_)
      simpa [sites] using hs
    | through hf hs _ ih =>
      obtain ⟨tf, htf, rfl⟩ := at_ hf
      exact (hc _ _ tf htf).2.1 _ (by simpa [sites] using hs) ih
  have declared : ∀ {i : Nat} {tf : TFunction} {e : Effect}, tp[i]? = some tf → C e i = true →
      e ∈ (sites tf).declared := by
    intro i tf e htf hC
    have := (hc e i tf htf).2.2 hC
    cases e <;> simp [sites, this]
  intro i g hg
  obtain ⟨tf, htf, rfl⟩ := at_ hg
  refine ⟨fun e he => declared htf (derived (.here hg he)), fun j e hj hr => ?_⟩
  exact declared htf (derived (.through hg hj hr))

/-! ## The rules are needed, and the statements are not vacuous -/

def f32 : Ty := .scalar .f32
def f64 : Ty := .scalar .f64

/-- `1.5`, `0.1`, `0.0`, `1e39` as spelled. -/
def onePointFive : Expr := .float [49, 46, 53]
def tenth : Expr := .float [48, 46, 49]
def zero : Expr := .float [48, 46, 48]
def huge : Expr := .float [49, 101, 51, 57]

def comparing (eq ord : Bool) : Row := .listed false false false eq ord

/-- `div` divides, `same` compares a value with itself, `cut` converts, `show` prints
in `hex`. -/
def floats : List Function :=
  [.fn [f64, f64] f64 [] (some (.binary .div (.slot 0) (.slot 1))),
   ⟨comparing true false, [f64], boolTy, .ret [] (some (.compare .eq (.slot 0) (.slot 0)))⟩,
   .fn [f64] i32 [] (some (.convert (.slot 0) .i32)),
   .fn [] f32 [] (some (.convert tenth .f32)),
   .fn [f32] .unit [.line (.print .hex) (.slot 0)] none]

/-- A float division by zero is no fault: `1/0` is an infinity and `0/0` a NaN, which
differs from itself. A conversion to an integer truncates, and fails for a value
outside it and for a NaN. `0.1 as f32` rounds once, and `hex` prints it. -/
theorem floats_run :
    let run := fun entry arguments => observeFloats ⟨none, [], floats, entry, arguments⟩
    run 0 [0x3FF0000000000000, 0] = ⟨.value 0x7FF0000000000000, []⟩ ∧
      run 0 [0, 0x8000000000000000] = ⟨.value 0x7FF8000000000000, []⟩ ∧
      run 1 [0x3FF0000000000000] = ⟨.value 1, []⟩ ∧
      run 1 [0xFFF8000000000001] = ⟨.value 0, []⟩ ∧
      run 2 [0xC005666666666666] = ⟨.value (-2), []⟩ ∧
      run 2 [0x41E0000000000000] = ⟨.fault .outOfRange, []⟩ ∧
      run 2 [0x7FF8000000000000] = ⟨.fault .outOfRange, []⟩ ∧
      run 3 [] = ⟨.value 0x3DCCCCCD, []⟩ ∧
      run 4 [0x3FC00000] = ⟨.unit, [.text none [48, 120, 49, 46, 56, 112, 43, 48]]⟩ := by
  decide +kernel

/-- A `dec` line of a float is outside the fragment and not refused by the compiler's
rules; its `hex` line, and the same line with a defect of its own, are decided. -/
theorem dec_lines_are_outside :
    let one := fun (s : Stmt) => observeFloats ⟨none, [], [.fn [f64] .unit [s] none], 0, [0]⟩
    one (.line (.print .dec) (.slot 0)) = ⟨.outside, []⟩ ∧
      one (.line (.print .dec) onePointFive) = ⟨.outside, []⟩ ∧
      one (.line (.print .hex) (.slot 0)) = ⟨.unit, [.text none [48, 120, 48, 112, 43, 48]]⟩ ∧
      one (.line (.print .dec) (.binary .add (.slot 0) (.int 1))) = ⟨.refused, []⟩ := by
  decide +kernel

/-- One refused program per rule: an integer literal at a float type, a float literal at
an integer type, mixed literals, mixed operands, `%`, an overflowing literal, a `bool`
converted to a float, a constant conversion out of range, a comparison without its
effect, with the other effect, or in a callee whose caller declares none. -/
theorem defective_floats_are_refused :
    let eq := fun (row : Row) => (⟨row, [f64], boolTy,
      .ret [] (some (.compare .eq (.slot 0) onePointFive))⟩ : Function)
    ([ [.fn [] f64 [] (some (.int 1))],
       [.fn [] i32 [] (some onePointFive)],
       [.fn [] f64 [] (some (.binary .add onePointFive (.int 1)))],
       [.fn [f32, f64] f64 [] (some (.binary .add (.slot 0) (.slot 1)))],
       [.fn [f64] f64 [] (some (.binary .rem (.slot 0) onePointFive))],
       [.fn [] f32 [] (some huge)],
       [.fn [boolTy] f64 [] (some (.convert (.slot 0) .f64))],
       [.fn [] i32 [] (some (.convert huge .i32))],
       [eq .absent], [eq (comparing false false)], [eq (comparing false true)],
       [⟨comparing false true, [f64], boolTy, .ret [] (some (.call 1 (.cons (.slot 0) .nil)))⟩,
         eq (comparing true false)] ] : List (List Function)).all
      (fun p => (check bare p).isNone && (checkWith true bare p).isNone) = true ∧
      (check bare [eq (comparing true false)]).isSome = true := by decide +kernel

/-- A float comparison under a row that omits its effect is `stuck`, in the function
itself or in a callee, and so is an absent row. An integer comparison needs none. A
`dec` line of a float is `stuck` as well: it has no text here. -/
theorem a_forbidden_comparison_gets_stuck :
    let run := fun (tp : List TFunction) => outcome (run bare tp 0 [] .unlimited)
    let body := fun (s : Scalar) => (.ret [] (some (.compare .lt s (.int s 0) (.int s 0))) : TBlock)
    let f := fun (row : Row) (b : TBlock) => (⟨⟨[], boolTy, false⟩, row, b⟩ : TFunction)
    let through : TBlock := .ret [] (some (.call 1 .nil))
    run [f (comparing false true) (body .f64)] = .value 0 ∧
      run [f .absent (body .f64)] = .stuck ∧
      run [f (comparing true false) (body .f64)] = .stuck ∧
      run [f .absent (body .i32)] = .value 0 ∧
      run [f (comparing false true) through, f (comparing false true) (body .f32)] = .value 0 ∧
      run [f .absent through, f (comparing false true) (body .f32)] = .stuck ∧
      run [⟨⟨[], .unit, false⟩, .absent, .ret [.line (.print .dec) (.int .f64 0)] none⟩] = .stuck := by
  decide +kernel

end QCore.ScalarCallsFloatPrograms

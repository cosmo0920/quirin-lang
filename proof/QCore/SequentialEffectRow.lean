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
# Sequential cleanup route effect-row validation (card W48-SEQUENTIAL-UNREAD-EFFECT-NAMES)

The sequential cleanup route (`SequentialCleanupV1`) models the qualitative
effects of `QCore.TypedErrors.Effect`: `io`, `alloc`, `mut`, `unsafe`, and
`throws<Error>`. Before this card, the sequential route never validated a
function's `effects { ... }` row against the effects it models, admitting
unmodeled names such as `partial_eq` or arbitrary/repeated names such as
`effects { banana, banana }` unread.

This module models the sequential effect-row checker
(`qcore_frontend::declaration_clauses::check_sequential_declared_effects`,
invoked from `crates/qcore-verification/src/driver/source_routes.rs`):

1. **Modeled vocabulary** (`isModeled`): only `io`, `alloc`, `mut`, `unsafe`,
   and `throws<Error>` are modeled by the sequential route.
2. **Row validation** (`checkRow`): a row is admitted if and only if every
   entry is modeled and no entry appears more than once (`List.Nodup`).
3. **Fail-closed composition** (`validateSequential`): running the checker
   after sequential lowering preserves every prior refusal and refuses any
   module with an unmodeled or duplicate effect at `Q020`.
4. **Concrete witnesses**: `effects { banana, banana }`,
   `effects { partial_eq }`, and `effects { io, io }` are refused; the empty
   row and a duplicate-free modeled row are admitted.
-/

namespace QCore.SequentialEffectRow

/-- One parsed entry of a function's `effects { ... }` row. -/
inductive RawEffect where
  | word (name : String)
  | throws (error : String)
  deriving DecidableEq, Repr

/-- Single-word qualitative effects modeled by the sequential cleanup route
    (`QCore.TypedErrors.Effect`: `io`, `alloc`, `mut`, `unsafe`). -/
def isModeledWord (name : String) : Bool :=
  name == "io" || name == "alloc" || name == "mut" || name == "unsafe"

/-- Whether a parsed effect entry is modeled by the sequential cleanup route. -/
def isModeled : RawEffect → Bool
  | .word name => isModeledWord name
  | .throws _ => true

/-- Left-to-right duplicate- and vocabulary-checking accumulator matching
    `validate_effects_tokens_against` in Rust. -/
def checkRowGo (seen : List RawEffect) : List RawEffect → Bool
  | [] => true
  | e :: rest =>
    if !isModeled e then
      false
    else if e ∈ seen then
      false
    else
      checkRowGo (e :: seen) rest

/-- Sequential effect-row validator for one function declaration. -/
def checkRow (row : List RawEffect) : Bool :=
  checkRowGo [] row

/-- Diagnostic code emitted when the sequential route refuses an unmodeled or
    duplicate effect entry. -/
def refusalCode : String := "Q020"

private theorem checkRowGo_modeled_and_disjoint_nodup :
    ∀ (row seen : List RawEffect),
      checkRowGo seen row = true →
      (∀ e ∈ row, isModeled e = true) ∧
      (∀ e ∈ row, e ∉ seen) ∧
      row.Nodup
  | [], _, _ => by
    refine ⟨?_, ?_, List.nodup_nil⟩
    · intro _ h; cases h
    · intro _ h; cases h
  | e :: rest, seen, h => by
    simp only [checkRowGo] at h
    split at h
    · contradiction
    · rename_i hmod
      have hmod' : isModeled e = true := by
        cases hm : isModeled e <;> simp_all
      split at h
      · contradiction
      · rename_i hnotseen
        have ih := checkRowGo_modeled_and_disjoint_nodup rest (e :: seen) h
        rcases ih with ⟨hrest_mod, hrest_disj, hrest_nodup⟩
        refine ⟨?_, ?_, ?_⟩
        · intro x hx
          rcases List.mem_cons.mp hx with rfl | hx'
          · exact hmod'
          · exact hrest_mod x hx'
        · intro x hx
          rcases List.mem_cons.mp hx with rfl | hx'
          · exact hnotseen
          · intro hxs
            exact hrest_disj x hx' (List.mem_cons_of_mem e hxs)
        · refine List.nodup_cons.mpr ⟨?_, hrest_nodup⟩
          intro herest
          exact hrest_disj e herest (List.mem_cons_self ..)

private theorem checkRowGo_of_modeled_and_disjoint_nodup :
    ∀ (row seen : List RawEffect),
      (∀ e ∈ row, isModeled e = true) →
      (∀ e ∈ row, e ∉ seen) →
      row.Nodup →
      checkRowGo seen row = true
  | [], _, _, _, _ => rfl
  | e :: rest, seen, hmod, hdisj, hnodup => by
    have he_mod : isModeled e = true := hmod e (List.mem_cons_self ..)
    have he_notseen : e ∉ seen := hdisj e (List.mem_cons_self ..)
    rcases List.nodup_cons.mp hnodup with ⟨he_notrest, hrest_nodup⟩
    simp only [checkRowGo, he_mod, Bool.not_true, Bool.false_eq_true, ↓reduceIte,
      he_notseen]
    apply checkRowGo_of_modeled_and_disjoint_nodup rest (e :: seen)
    · intro x hx
      exact hmod x (List.mem_cons_of_mem e hx)
    · intro x hx hxs
      rcases List.mem_cons.mp hxs with rfl | hxs'
      · exact he_notrest hx
      · exact hdisj x (List.mem_cons_of_mem e hx) hxs'
    · exact hrest_nodup

/-- Soundness: every admitted effect row has only modeled effect names. -/
theorem checkRow_admits_only_modeled {row : List RawEffect}
    (h : checkRow row = true) : ∀ e ∈ row, isModeled e = true :=
  (checkRowGo_modeled_and_disjoint_nodup row [] h).1

/-- Soundness: every admitted effect row has no duplicate effect names. -/
theorem checkRow_admits_nodup {row : List RawEffect}
    (h : checkRow row = true) : row.Nodup :=
  (checkRowGo_modeled_and_disjoint_nodup row [] h).2.2

/-- Exact characterization of `checkRow`. -/
theorem checkRow_iff (row : List RawEffect) :
    checkRow row = true ↔ (∀ e ∈ row, isModeled e = true) ∧ row.Nodup := by
  constructor
  · intro h
    exact ⟨checkRow_admits_only_modeled h, checkRow_admits_nodup h⟩
  · rintro ⟨hmod, hnodup⟩
    exact checkRowGo_of_modeled_and_disjoint_nodup row [] hmod
      (fun _ _ h => nomatch h) hnodup

/-- Any unknown or unmodeled effect name in a row is refused fail-closed. -/
theorem unknown_effect_refused {row : List RawEffect} {e : RawEffect}
    (hmem : e ∈ row) (hunmodeled : isModeled e = false) :
    checkRow row = false := by
  cases hc : checkRow row with
  | false => rfl
  | true =>
    have hm := checkRow_admits_only_modeled hc e hmem
    rw [hunmodeled] at hm
    contradiction

/-- Any row with a duplicate effect name is refused fail-closed. -/
theorem duplicate_effect_refused {row : List RawEffect}
    (hdup : ¬ row.Nodup) : checkRow row = false := by
  cases hc : checkRow row with
  | false => rfl
  | true => exact False.elim (hdup (checkRow_admits_nodup hc))

/-- An empty `effects {}` row is admitted. -/
theorem empty_row_admitted : checkRow [] = true := rfl

/-- Route outcome: either refused with a diagnostic code or admitted. -/
inductive Outcome (α : Type) where
  | refused (code : String)
  | admitted (result : α)
  deriving DecidableEq, Repr

/-- Sequential route composition: validate every function's effect row after
    lowering, refusing any module with an invalid row at `Q020`. -/
def validateSequential {α : Type}
    (lower : List (List RawEffect) → Outcome α)
    (rows : List (List RawEffect)) : Outcome α :=
  match lower rows with
  | .refused code => .refused code
  | .admitted result =>
    if rows.all checkRow then .admitted result else .refused refusalCode

/-- Fail-closed monotonicity: `validateSequential` never admits a module that
    `lower` refused, and every admitted module has only modeled, duplicate-free
    effect rows. -/
theorem validateSequential_fail_closed {α : Type}
    (lower : List (List RawEffect) → Outcome α)
    {rows : List (List RawEffect)} {result : α}
    (h : validateSequential lower rows = .admitted result) :
    lower rows = .admitted result ∧
      ∀ row ∈ rows, (∀ e ∈ row, isModeled e = true) ∧ row.Nodup := by
  unfold validateSequential at h
  cases hl : lower rows with
  | refused code =>
    simp [hl] at h
  | admitted r =>
    simp only [hl] at h
    split at h
    · rename_i hall
      cases h
      refine ⟨rfl, ?_⟩
      intro row hmem
      have hrow : checkRow row = true := List.all_eq_true.mp hall row hmem
      exact (checkRow_iff row).mp hrow
    · contradiction

/-- Any module containing a function with a refused effect row is never
    admitted by `validateSequential`. -/
theorem validateSequential_refuses_invalid_row {α : Type}
    (lower : List (List RawEffect) → Outcome α)
    {rows : List (List RawEffect)} {row : List RawEffect}
    (hmem : row ∈ rows) (hbad : checkRow row = false) (result : α) :
    validateSequential lower rows ≠ .admitted result := by
  intro hadm
  have ⟨_, hvalid⟩ := validateSequential_fail_closed lower hadm
  have hok : checkRow row = true := (checkRow_iff row).mpr (hvalid row hmem)
  rw [hbad] at hok
  contradiction

/-- Concrete witness: `effects { banana, banana }` is refused. -/
theorem banana_banana_refused :
    checkRow [.word "banana", .word "banana"] = false := by
  decide

/-- Concrete witness: unmodeled `effects { partial_eq }` is refused on the
    sequential route. -/
theorem partial_eq_refused :
    checkRow [.word "partial_eq"] = false := by
  decide

/-- Concrete witness: duplicate valid effect `effects { io, io }` is refused. -/
theorem duplicate_io_refused :
    checkRow [.word "io", .word "io"] = false := by
  decide

/-- Concrete witness: valid duplicate-free modeled effect row is admitted. -/
theorem modeled_row_admitted :
    checkRow [.word "io", .word "alloc", .word "mut", .word "unsafe", .throws "Failure"] = true := by
  decide

end QCore.SequentialEffectRow

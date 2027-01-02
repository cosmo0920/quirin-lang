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

namespace QCore.ContractViewErrorResetEquiv

/-! Card `CONTRACT-VIEW-ERROR-RESET-RENAMED-EQUIVALENT`: formal model of the
four-word renaming bijection and load-bearing protected-set equivalence between
`chunkio/error_state.qv` (`evaluate_chunk_frame_contract`) and
`chunkio/error_frame.qv` (`evaluate_boolean_frame_contract`) for
`cio_error_reset`.

This module establishes:
1. The four-word renaming map (`Chunk -> cio_chunk`,
   `chunk_is_live -> object_is_live`,
   `exclusive_chunk_access -> exclusive_object_access`,
   `lock_is_preserved -> modeled_fields_are_preserved`) is a bijection between
   its four-word domain and codomain, and lifts to an invertible token-stream
   map on streams disjoint from the opposite vocabulary.
2. The concrete token streams of `chunkio/error_state.qv` and
   `chunkio/error_frame.qv` map into each other under the forward and inverse
   renamings, and are distinct (so each evaluator refuses the other's
   vocabulary).
3. The two frame evaluators (`chunkEvalAccepts` and `booleanEvalAccepts`)
   accept the exact same write vectors whenever the protected set `P` contains
   `"lock"` and is disjoint from the declared write footprint `declared`.
4. Every hypothesis of that equivalence is load-bearing: covering `"error_n"`
   in `P`, omitting `"lock"` from `P` when `"lock"` is declared, or supplying
   an empty protected set `P = []` separates the two evaluators.
5. Both real imported protected sets (`["lock"]` and `["busy", "lock"]`)
   satisfy the condition for `cio_error_reset`, and `FrameHelperSourceTask`'s
   subset check (`["lock"] ⊆ imported`) is equivalent to `"lock" ∈ imported`. -/

/-! ### 1. The four-word renaming bijection -/

/-- The four Chunk-flavour words (`chunkio/error_state.qv`) renamed to the
generic Boolean-record vocabulary (`chunkio/error_frame.qv`). -/
def sourceVocab : List String :=
  ["Chunk", "chunk_is_live", "exclusive_chunk_access", "lock_is_preserved"]

/-- The four generic Boolean-record words (`chunkio/error_frame.qv`). -/
def targetVocab : List String :=
  ["cio_chunk", "object_is_live", "exclusive_object_access", "modeled_fields_are_preserved"]

/-- Forward four-word renaming (`error_state.qv` → `error_frame.qv`). -/
def renameWord (w : String) : String :=
  if w = "Chunk" then "cio_chunk"
  else if w = "chunk_is_live" then "object_is_live"
  else if w = "exclusive_chunk_access" then "exclusive_object_access"
  else if w = "lock_is_preserved" then "modeled_fields_are_preserved"
  else w

/-- Inverse four-word renaming (`error_frame.qv` → `error_state.qv`). -/
def unrenameWord (w : String) : String :=
  if w = "cio_chunk" then "Chunk"
  else if w = "object_is_live" then "chunk_is_live"
  else if w = "exclusive_object_access" then "exclusive_chunk_access"
  else if w = "modeled_fields_are_preserved" then "lock_is_preserved"
  else w

theorem vocabularies_are_disjoint :
    ∀ w ∈ sourceVocab, w ∉ targetVocab := by
  decide

theorem renameWord_maps_source_to_target :
    sourceVocab.map renameWord = targetVocab := by
  decide

theorem unrenameWord_maps_target_to_source :
    targetVocab.map unrenameWord = sourceVocab := by
  decide

/-- Left inverse on every word outside the target vocabulary. -/
theorem unrenameWord_renameWord_of_not_target (w : String) (h : w ∉ targetVocab) :
    unrenameWord (renameWord w) = w := by
  simp only [targetVocab, List.mem_cons, List.not_mem_nil, or_false, not_or] at h
  obtain ⟨h1, h2, h3, h4⟩ := h
  unfold renameWord
  split
  · next heq => subst heq; decide
  · split
    · next heq => subst heq; decide
    · split
      · next heq => subst heq; decide
      · split
        · next heq => subst heq; decide
        · unfold unrenameWord
          simp [h1, h2, h3, h4]

/-- Right inverse on every word outside the source vocabulary. -/
theorem renameWord_unrenameWord_of_not_source (w : String) (h : w ∉ sourceVocab) :
    renameWord (unrenameWord w) = w := by
  simp only [sourceVocab, List.mem_cons, List.not_mem_nil, or_false, not_or] at h
  obtain ⟨h1, h2, h3, h4⟩ := h
  unfold unrenameWord
  split
  · next heq => subst heq; decide
  · split
    · next heq => subst heq; decide
    · split
      · next heq => subst heq; decide
      · split
        · next heq => subst heq; decide
        · unfold renameWord
          simp [h1, h2, h3, h4]

/-- Bijection on the four-word domain and codomain. -/
theorem four_word_renaming_is_bijection :
    (∀ w ∈ sourceVocab, unrenameWord (renameWord w) = w) ∧
    (∀ w ∈ targetVocab, renameWord (unrenameWord w) = w) := by
  decide

/-- Injectivity of `renameWord` on words outside `targetVocab`. -/
theorem renameWord_injective_outside_target (w1 w2 : String)
    (h1 : w1 ∉ targetVocab) (h2 : w2 ∉ targetVocab)
    (heq : renameWord w1 = renameWord w2) : w1 = w2 := by
  have := congrArg unrenameWord heq
  rw [unrenameWord_renameWord_of_not_target w1 h1,
      unrenameWord_renameWord_of_not_target w2 h2] at this
  exact this

/-! ### 2. Token-stream lifting and `cio_error_reset` declarations -/

inductive Tok where
  | word (text : String)
  | sym (text : String)
  | intLit (value : Int)
  deriving DecidableEq, Repr

def renameTok : Tok → Tok
  | .word w => .word (renameWord w)
  | .sym s => .sym s
  | .intLit n => .intLit n

def unrenameTok : Tok → Tok
  | .word w => .word (unrenameWord w)
  | .sym s => .sym s
  | .intLit n => .intLit n

def renameTokens (ts : List Tok) : List Tok := ts.map renameTok

def unrenameTokens (ts : List Tok) : List Tok := ts.map unrenameTok

theorem unrenameTokens_renameTokens (ts : List Tok)
    (h : ∀ w, Tok.word w ∈ ts → w ∉ targetVocab) :
    unrenameTokens (renameTokens ts) = ts := by
  induction ts with
  | nil => rfl
  | cons t rest ih =>
    simp only [renameTokens, unrenameTokens, List.map_cons]
    have hrest : ∀ w, Tok.word w ∈ rest → w ∉ targetVocab :=
      fun w hw => h w (List.mem_cons_of_mem t hw)
    rw [← renameTokens, ← unrenameTokens, ih hrest]
    cases t with
    | word w =>
      have hw : w ∉ targetVocab := h w List.mem_cons_self
      simp [renameTok, unrenameTok, unrenameWord_renameWord_of_not_target w hw]
    | sym s => rfl
    | intLit n => rfl

theorem renameTokens_unrenameTokens (ts : List Tok)
    (h : ∀ w, Tok.word w ∈ ts → w ∉ sourceVocab) :
    renameTokens (unrenameTokens ts) = ts := by
  induction ts with
  | nil => rfl
  | cons t rest ih =>
    simp only [renameTokens, unrenameTokens, List.map_cons]
    have hrest : ∀ w, Tok.word w ∈ rest → w ∉ sourceVocab :=
      fun w hw => h w (List.mem_cons_of_mem t hw)
    rw [← unrenameTokens, ← renameTokens, ih hrest]
    cases t with
    | word w =>
      have hw : w ∉ sourceVocab := h w List.mem_cons_self
      simp [renameTok, unrenameTok, renameWord_unrenameWord_of_not_source w hw]
    | sym s => rfl
    | intLit n => rfl

/-- Token stream of `cio_error_reset` in `chunkio/error_state.qv`. -/
def errorStateTokens : List Tok :=
  [ .word "extern", .word "fn", .word "cio_error_reset",
    .sym "(", .word "chunk", .sym ":", .word "borrow", .sym "<",
    .sym "'", .word "call", .sym ",", .word "mut", .sym ",", .word "Chunk",
    .sym ">", .word "use", .word "one", .sym ")", .sym "->", .word "unit",
    .word "contract", .sym "{",
    .word "requires", .word "chunk_is_live", .sym ";",
    .word "requires", .word "exclusive_chunk_access", .sym ";",
    .word "ensures", .word "normal", .word "field_error_n", .sym "==", .intLit 0, .sym ";",
    .word "ensures", .word "normal", .word "writes_only_declared_fields", .sym ";",
    .word "ensures", .word "normal", .word "lock_is_preserved", .sym ";",
    .sym "}", .sym ";" ]

/-- Token stream of `cio_error_reset` in `chunkio/error_frame.qv`. -/
def errorFrameTokens : List Tok :=
  [ .word "extern", .word "fn", .word "cio_error_reset",
    .sym "(", .word "chunk", .sym ":", .word "borrow", .sym "<",
    .sym "'", .word "call", .sym ",", .word "mut", .sym ",", .word "cio_chunk",
    .sym ">", .word "use", .word "one", .sym ")", .sym "->", .word "unit",
    .word "contract", .sym "{",
    .word "requires", .word "object_is_live", .sym ";",
    .word "requires", .word "exclusive_object_access", .sym ";",
    .word "ensures", .word "normal", .word "field_error_n", .sym "==", .intLit 0, .sym ";",
    .word "ensures", .word "normal", .word "writes_only_declared_fields", .sym ";",
    .word "ensures", .word "normal", .word "modeled_fields_are_preserved", .sym ";",
    .sym "}", .sym ";" ]

theorem error_state_renames_to_error_frame :
    renameTokens errorStateTokens = errorFrameTokens := by
  decide

theorem error_frame_unrenames_to_error_state :
    unrenameTokens errorFrameTokens = errorStateTokens := by
  decide

theorem error_state_and_error_frame_are_distinct :
    errorStateTokens ≠ errorFrameTokens := by
  decide

/-! ### 3. Frame evaluator semantics and protected-set equivalence -/

abbrev Writes := List (String × Int)

/-- Last write wins in `evaluate_frame_contract`'s `facts` map insertion loop:
`for (field, value) in summary.writes { facts.insert(format!("field_{field}"), *value); }`. -/
def lastWrite (field : String) : Writes → Option Int
  | [] => none
  | (f, v) :: rest =>
      match lastWrite field rest with
      | some v' => some v'
      | none => if f == field then some v else none

/-- The concrete postcondition of `cio_error_reset`: `field_error_n == 0`.
Because `field_error_n` is only populated by a write, empty writes yield `none`
and fail closed. -/
def errorResetPost (ws : Writes) : Prop :=
  lastWrite "error_n" ws = some 0

/-- Acceptance condition of `evaluate_chunk_frame_contract`:
- every write is to a declared footprint field,
- no write is to `"lock"` (the pinned protected set `{"lock"}`),
- the write vector is nonempty (required for `field_*` facts on `cio_error_reset`),
- the postconditions hold. -/
def chunkEvalAccepts (declared : List String) (post : Writes → Prop) (ws : Writes) : Prop :=
  ws ≠ [] ∧ (∀ w ∈ ws, w.1 ∈ declared) ∧ (∀ w ∈ ws, w.1 ≠ "lock") ∧ post ws

/-- Acceptance condition of `evaluate_boolean_frame_contract` over protected
set `P`:
- `P` is nonempty,
- the write vector is nonempty,
- no write touches any field in `P`,
- every write is to a declared footprint field,
- the postconditions hold. -/
def booleanEvalAccepts (P declared : List String) (post : Writes → Prop) (ws : Writes) : Prop :=
  P ≠ [] ∧ ws ≠ [] ∧ (∀ w ∈ ws, w.1 ∉ P) ∧ (∀ w ∈ ws, w.1 ∈ declared) ∧ post ws

/-- Protected-set equivalence condition: `P` contains `"lock"` (which also
implies `P ≠ []`) and excludes every declared footprint field. -/
def protectedSetAdmissible (P declared : List String) : Prop :=
  "lock" ∈ P ∧ ∀ d ∈ declared, d ∉ P

theorem protectedSetAdmissible_nonempty (P declared : List String)
    (h : protectedSetAdmissible P declared) : P ≠ [] := by
  intro hemp
  rw [hemp] at h
  exact List.not_mem_nil h.1

/-- General equivalence theorem: whenever `P` contains `"lock"` and is disjoint
from `declared`, `evaluate_chunk_frame_contract` and
`evaluate_boolean_frame_contract` accept the exact same write vectors. -/
theorem evaluators_agree_under_protected_set_condition
    (P declared : List String) (post : Writes → Prop) (ws : Writes)
    (hadm : protectedSetAdmissible P declared) :
    chunkEvalAccepts declared post ws ↔ booleanEvalAccepts P declared post ws := by
  have hneP : P ≠ [] := protectedSetAdmissible_nonempty P declared hadm
  obtain ⟨hlock, hdisjoint⟩ := hadm
  constructor
  · rintro ⟨hne, hdecl, -, hpost⟩
    exact ⟨hneP, hne, fun w hw => hdisjoint w.1 (hdecl w hw), hdecl, hpost⟩
  · rintro ⟨-, hne, hprot, hdecl, hpost⟩
    refine ⟨hne, hdecl, fun w hw hl => hprot w hw ?_, hpost⟩
    rw [hl]
    exact hlock

/-- Specialized equivalence for `cio_error_reset` (declared footprint
`["error_n"]`, postcondition `field_error_n == 0`): for any protected set `P`
containing `"lock"` and excluding `"error_n"`, the two evaluators agree on
every write vector `ws`. -/
theorem error_reset_evaluators_agree (P : List String) (ws : Writes)
    (hlock : "lock" ∈ P) (hnoErr : "error_n" ∉ P) :
    chunkEvalAccepts ["error_n"] errorResetPost ws ↔
      booleanEvalAccepts P ["error_n"] errorResetPost ws := by
  apply evaluators_agree_under_protected_set_condition
  refine ⟨hlock, ?_⟩
  intro d hd
  simp only [List.mem_singleton] at hd
  rw [hd]
  exact hnoErr

/-- Both real imported protected sets (`["lock"]` and `["busy", "lock"]`)
satisfy the admissibility condition for `cio_error_reset`. -/
theorem real_protected_sets_are_admissible :
    protectedSetAdmissible ["lock"] ["error_n"] ∧
    protectedSetAdmissible ["busy", "lock"] ["error_n"] := by
  constructor
  · refine ⟨by decide, ?_⟩
    intro d hd
    simp only [List.mem_singleton] at hd
    rw [hd]
    decide
  · refine ⟨by decide, ?_⟩
    intro d hd
    simp only [List.mem_singleton] at hd
    rw [hd]
    decide

/-- Non-vacuity: the canonical `cio_error_reset` write `[("error_n", 0)]` is
accepted by both evaluators under both real protected sets. -/
theorem canonical_error_reset_write_is_accepted :
    chunkEvalAccepts ["error_n"] errorResetPost [("error_n", 0)] ∧
    booleanEvalAccepts ["lock"] ["error_n"] errorResetPost [("error_n", 0)] ∧
    booleanEvalAccepts ["busy", "lock"] ["error_n"] errorResetPost [("error_n", 0)] := by
  refine ⟨?_, ?_, ?_⟩
  · refine ⟨by decide, ?_, ?_, rfl⟩
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide
  · refine ⟨by decide, by decide, ?_, ?_, rfl⟩
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide
  · refine ⟨by decide, by decide, ?_, ?_, rfl⟩
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide
    · intro w hw
      simp only [List.mem_singleton] at hw
      rw [hw]
      decide

/-! ### 4. Load-bearing boundary controls (separation & fail-closed refusals) -/

/-- Load-bearing control 1: if `P` covers the written field `"error_n"`, the
evaluators disagree on `[("error_n", 0)]`. -/
theorem protected_set_covering_error_n_separates_evaluators :
    chunkEvalAccepts ["error_n"] errorResetPost [("error_n", 0)] ∧
    ¬ booleanEvalAccepts ["error_n", "lock"] ["error_n"] errorResetPost [("error_n", 0)] := by
  refine ⟨canonical_error_reset_write_is_accepted.1, ?_⟩
  rintro ⟨-, -, hprot, -, -⟩
  exact hprot ("error_n", 0) (by decide) (by decide)

/-- Load-bearing control 2: if `P` omits `"lock"` and `"lock"` is in the
declared footprint, the evaluators disagree on `[("lock", 0)]`. -/
theorem protected_set_omitting_lock_separates_evaluators :
    booleanEvalAccepts ["busy"] ["lock"] (fun _ => True) [("lock", 0)] ∧
    ¬ chunkEvalAccepts ["lock"] (fun _ => True) [("lock", 0)] := by
  refine ⟨⟨by decide, by decide, ?_, ?_, trivial⟩, ?_⟩
  · intro w hw
    simp only [List.mem_singleton] at hw
    rw [hw]
    decide
  · intro w hw
    simp only [List.mem_singleton] at hw
    rw [hw]
    decide
  · rintro ⟨-, -, hnolock, -⟩
    exact hnolock ("lock", 0) (by decide) rfl

/-- Load-bearing control 3: an empty protected set `P = []` is rejected by
`booleanEvalAccepts`, separating it from `chunkEvalAccepts`. -/
theorem empty_protected_set_separates_evaluators :
    chunkEvalAccepts ["error_n"] errorResetPost [("error_n", 0)] ∧
    ¬ booleanEvalAccepts [] ["error_n"] errorResetPost [("error_n", 0)] := by
  refine ⟨canonical_error_reset_write_is_accepted.1, ?_⟩
  rintro ⟨hneP, -, -, -, -⟩
  exact hneP rfl

/-- Fail-closed control: empty write vectors are rejected by both evaluators. -/
theorem empty_writes_rejected_by_both (P : List String) :
    ¬ chunkEvalAccepts ["error_n"] errorResetPost [] ∧
    ¬ booleanEvalAccepts P ["error_n"] errorResetPost [] := by
  exact ⟨fun h => h.1 rfl, fun h => h.2.1 rfl⟩

/-- Fail-closed control: writing a nonzero value to `error_n` is rejected by
both evaluators. -/
theorem nonzero_error_n_rejected_by_both (P : List String) :
    ¬ chunkEvalAccepts ["error_n"] errorResetPost [("error_n", 1)] ∧
    ¬ booleanEvalAccepts P ["error_n"] errorResetPost [("error_n", 1)] := by
  constructor
  · rintro ⟨-, -, -, hpost⟩
    simp [errorResetPost, lastWrite] at hpost
  · rintro ⟨-, -, -, -, hpost⟩
    simp [errorResetPost, lastWrite] at hpost

/-- Fail-closed control: writing `"lock"` (even alongside `error_n = 0`) is
rejected by both evaluators whenever `"lock" ∈ P`. -/
theorem write_to_lock_rejected_by_both (P : List String) (hlock : "lock" ∈ P) :
    ¬ chunkEvalAccepts ["error_n"] errorResetPost [("error_n", 0), ("lock", 0)] ∧
    ¬ booleanEvalAccepts P ["error_n"] errorResetPost [("error_n", 0), ("lock", 0)] := by
  constructor
  · rintro ⟨-, -, hnolock, -⟩
    exact hnolock ("lock", 0) (by decide) rfl
  · rintro ⟨-, -, hprot, -, -⟩
    exact hprot ("lock", 0) (by decide) hlock

/-! ### 5. `FrameHelperSourceTask::derive` subset discipline -/

/-- `FrameHelperSourceTask::derive` enforces `evaluated ⊆ imported` fail-closed.
For `FrameContractFlavour::Chunk` (`evaluated = ["lock"]`), this subset check
holds if and only if `"lock" ∈ imported`. -/
theorem chunk_flavour_subset_check_iff_lock_protected (imported : List String) :
    (∀ f ∈ (["lock"] : List String), f ∈ imported) ↔ "lock" ∈ imported := by
  constructor
  · intro h
    exact h "lock" (by decide)
  · intro h f hf
    simp only [List.mem_singleton] at hf
    rw [hf]
    exact h

end QCore.ContractViewErrorResetEquiv

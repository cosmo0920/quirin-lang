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

import QCore.MemberPrepassRoutes

/-!
# Member pre-pass canonical path normalization (card MEMBER-PREPASS-MIXED-SPELLING)

Gateway rule 12n, amended in place. Abstract rule theorems, not an extraction
of the Rust analyzer (`crates/qcore-audit/src/member_prepass.rs`,
`crates/qcore-audit/src/input_paths.rs`).

When the route's `source_root` is canonicalized while `compile_commands.json`
spells paths through a symlinked checkout or relative `..` segments, the
pre-pass previously mixed raw spellings in `TokensAbsent` evidence sets and
matched scope fragments on raw spellings. After normalization:

* **Unit identity and exclusion matching are spelling-invariant**: two
  spellings that locate to the same canonical path match the same scope
  exclusion (`located_matching_preserves_exclusion`), and an escaping symlink
  whose located path matches no fragment is never falsely excluded
  (`escaping_symlink_not_falsely_excluded`).
* **Evidence-file deduplication and ordering by located path**: deduplicating
  and sorting by located path eliminates duplicate reads
  (`dedupe_located_keys_nodup`), yields a strictly ordered sequence of located
  paths (`dedupe_located_keys_sorted`) determined solely by the set of located
  files (`mixed_spelling_same_located_sequence`), so both the first file cited
  in a dropped-exclusion reason (`first_citing_located_file_invariant`) and the
  re-check outcome (`recheck_invariant_under_mixed_spelling`) are invariant
  across canonical, symlinked, and relative spellings.
* **Fail-closed refusal on escaping or uncanonicalizable paths**: any
  generator source or link-line path that escapes its declared root
  (`escaping_source_drops_exclusion`), is unrelated to the root
  (`unrelated_source_drops_exclusion`), or cannot be canonicalized/resolved
  (`unresolved_path_drops_exclusion`) drops the exclusion, and a dropped
  exclusion whose unit is unread keeps every member open
  (`refused_path_never_closes_member`).
-/

namespace QCore.MemberPrepassMixedSpelling

open QCore.OpCallbacks (Closure UnitReading)
open QCore.MemberPrepassRoutes (Exclusion recheck prepassClosure)

/-! ## Path location and placement -/

/-- Where a spelled path lies on disk (`input_paths::Location`). -/
inductive Location where
  | resolved (canon : String)
  | unresolved (fallback : String)
  deriving DecidableEq, Repr

/-- The located path carried by a `Location` (`Location::path`). -/
def Location.path : Location → String
  | .resolved p => p
  | .unresolved p => p

/-- Whether the path canonicalized (`Location::is_resolved`). -/
def Location.isResolved : Location → Bool
  | .resolved _ => true
  | .unresolved _ => false

/-- How a spelled path stands against a declared root (`input_paths::Placement`). -/
inductive Placement where
  | inside (rel : String)
  | escapes
  | unrelated
  deriving DecidableEq, Repr

/-- Only a path located inside the declared root is admitted. -/
def admitsPlacement : Placement → Bool
  | .inside _ => true
  | .escapes => false
  | .unrelated => false

/-! ## Unit identity and exclusion matching -/

/-- Two spellings identify the same unit when their located paths agree. -/
def sameLocated (locate : String → Location) (p₁ p₂ : String) : Prop :=
  (locate p₁).path = (locate p₂).path

/-- Scope exclusion matching by located path (`member_prepass::matching_outside_index`). -/
def matchExclusion (locate : String → Location)
    (matchFragment : String → Option Nat) (spelled : String) : Option Nat :=
  matchFragment (locate spelled).path

/-- **Spelling-invariant exclusion matching**: symlinked, relative, and
canonical spellings that locate to the same path always produce the same
scope exclusion match. -/
theorem located_matching_preserves_exclusion (locate : String → Location)
    (matchFragment : String → Option Nat) {p₁ p₂ : String}
    (h : sameLocated locate p₁ p₂) :
    matchExclusion locate matchFragment p₁ = matchExclusion locate matchFragment p₂ := by
  unfold matchExclusion sameLocated at *
  rw [h]

/-- **An escaping symlink is never falsely excluded**: when a path's located
target matches no scope fragment, its raw spelling cannot trigger an exclusion. -/
theorem escaping_symlink_not_falsely_excluded (locate : String → Location)
    (matchFragment : String → Option Nat) {spelled : String}
    (h : matchFragment (locate spelled).path = none) :
    matchExclusion locate matchFragment spelled = none :=
  h

/-! ## Evidence-file deduplication and canonical ordering -/

/-- One evidence file pairing its located path (deduplication/sort key) with
its spelled path (for publication), mirroring `member_prepass::EvidenceFile`. -/
structure EvidenceFile where
  located : String
  spelled : String
  deriving DecidableEq, Repr

/-- Lexicographic order on strings via their character lists (independent of
`String`'s internal `LT` representation across Lean 4 toolchains). -/
def strLt (a b : String) : Prop := List.lt a.toList b.toList

instance (a b : String) : Decidable (strLt a b) :=
  inferInstanceAs (Decidable (List.lt a.toList b.toList))

/-- Insert `f` into a list ordered strictly by `located`, keeping the existing
entry (and its spelled path) when `f.located` is already present. -/
def insertByLocated (f : EvidenceFile) : List EvidenceFile → List EvidenceFile
  | [] => [f]
  | x :: xs =>
    if strLt f.located x.located then
      f :: x :: xs
    else if f.located = x.located then
      x :: xs
    else
      x :: insertByLocated f xs

/-- Deduplicate and order raw spelled paths by located path, keeping the first
spelled path encountered for each located path (`member_prepass::dedupe_evidence_files`). -/
def dedupeByLocated (locate : String → Location) (raw : List String) : List EvidenceFile :=
  raw.foldl (fun acc spelled =>
    insertByLocated { located := (locate spelled).path, spelled := spelled } acc) []

private theorem string_lt_irrefl (a : String) : ¬ strLt a a := by
  intro h
  exact List.lt_irrefl a.toList h

private theorem string_lt_trans {a b c : String} (hab : strLt a b) (hbc : strLt b c) : strLt a c :=
  List.lt_trans hab hbc

private theorem list_char_lt_trichotomy :
    ∀ (l₁ l₂ : List Char), List.lt l₁ l₂ ∨ l₁ = l₂ ∨ List.lt l₂ l₁
  | [], [] => Or.inr (Or.inl rfl)
  | [], _ :: _ => Or.inl List.Lex.nil
  | _ :: _, [] => Or.inr (Or.inr List.Lex.nil)
  | a :: as, b :: bs => by
    rcases Nat.lt_trichotomy a.val.toNat b.val.toNat with h | h | h
    · exact Or.inl (List.Lex.rel h)
    · have hab : a = b := Char.ext (UInt32.toNat_inj.mp h)
      subst hab
      rcases list_char_lt_trichotomy as bs with h' | h' | h'
      · exact Or.inl (List.Lex.cons h')
      · exact Or.inr (Or.inl (congrArg (a :: ·) h'))
      · exact Or.inr (Or.inr (List.Lex.cons h'))
    · exact Or.inr (Or.inr (List.Lex.rel h))

private theorem string_lt_trichotomy (a b : String) : strLt a b ∨ a = b ∨ strLt b a := by
  rcases list_char_lt_trichotomy a.toList b.toList with h | h | h
  · exact Or.inl h
  · exact Or.inr (Or.inl (String.ext h))
  · exact Or.inr (Or.inr h)

private theorem insertByLocated_mem_located (f : EvidenceFile) (acc : List EvidenceFile)
    (k : String) :
    k ∈ (insertByLocated f acc).map (·.located) ↔
      k = f.located ∨ k ∈ acc.map (·.located) := by
  induction acc with
  | nil => simp [insertByLocated]
  | cons x xs ih =>
    unfold insertByLocated
    by_cases hlt : strLt f.located x.located
    · simp [hlt]
    · simp only [hlt, ↓reduceIte]
      by_cases heq : f.located = x.located
      · simp only [heq, ↓reduceIte, List.map_cons, List.mem_cons]
        constructor
        · intro h; exact Or.inr h
        · rintro (rfl | h)
          · exact Or.inl rfl
          · exact h
      · simp only [heq, ↓reduceIte, List.map_cons, List.mem_cons, ih]
        constructor
        · rintro (h | h | h)
          · exact Or.inr (Or.inl h)
          · exact Or.inl h
          · exact Or.inr (Or.inr h)
        · rintro (h | h | h)
          · exact Or.inr (Or.inl h)
          · exact Or.inl h
          · exact Or.inr (Or.inr h)

private theorem insertByLocated_pairwise (f : EvidenceFile) (acc : List EvidenceFile)
    (hacc : (acc.map (·.located)).Pairwise strLt) :
    ((insertByLocated f acc).map (·.located)).Pairwise strLt := by
  induction acc with
  | nil => simp [insertByLocated]
  | cons x xs ih =>
    rw [List.map_cons, List.pairwise_cons] at hacc
    obtain ⟨hxlt, hxs⟩ := hacc
    unfold insertByLocated
    by_cases hlt : strLt f.located x.located
    · simp only [hlt, ↓reduceIte, List.map_cons, List.pairwise_cons]
      refine ⟨?_, hxlt, hxs⟩
      intro y hy
      rcases List.mem_cons.mp hy with rfl | hy'
      · exact hlt
      · exact string_lt_trans hlt (hxlt y hy')
    · simp only [hlt, ↓reduceIte]
      by_cases heq : f.located = x.located
      · simp only [heq, ↓reduceIte, List.map_cons, List.pairwise_cons]
        exact ⟨hxlt, hxs⟩
      · have hgt : strLt x.located f.located := by
          rcases string_lt_trichotomy f.located x.located with h | h | h
          · exact absurd h hlt
          · exact absurd h heq
          · exact h
        simp only [heq, ↓reduceIte, List.map_cons, List.pairwise_cons]
        refine ⟨?_, ih hxs⟩
        intro y hy
        rw [insertByLocated_mem_located] at hy
        rcases hy with rfl | hy'
        · exact hgt
        · exact hxlt y hy'

private theorem foldl_insertByLocated_mem (locate : String → Location)
    (raw : List String) (acc : List EvidenceFile) (k : String) :
    k ∈ (raw.foldl (fun a s =>
      insertByLocated { located := (locate s).path, spelled := s } a) acc).map (·.located) ↔
      k ∈ acc.map (·.located) ∨ ∃ s ∈ raw, (locate s).path = k := by
  induction raw generalizing acc with
  | nil => simp
  | cons s ss ih =>
    simp only [List.foldl_cons, ih, insertByLocated_mem_located, List.mem_cons]
    constructor
    · rintro ((rfl | hacc) | ⟨t, ht, rfl⟩)
      · exact Or.inr ⟨s, Or.inl rfl, rfl⟩
      · exact Or.inl hacc
      · exact Or.inr ⟨t, Or.inr ht, rfl⟩
    · rintro (hacc | ⟨t, rfl | ht, rfl⟩)
      · exact Or.inl (Or.inr hacc)
      · exact Or.inl (Or.inl rfl)
      · exact Or.inr ⟨t, ht, rfl⟩

private theorem foldl_insertByLocated_pairwise (locate : String → Location)
    (raw : List String) (acc : List EvidenceFile)
    (hacc : (acc.map (·.located)).Pairwise strLt) :
    ((raw.foldl (fun a s =>
      insertByLocated { located := (locate s).path, spelled := s } a) acc).map (·.located)).Pairwise strLt := by
  induction raw generalizing acc with
  | nil => exact hacc
  | cons s ss ih =>
    simp only [List.foldl_cons]
    exact ih _ (insertByLocated_pairwise _ acc hacc)

/-- **Membership**: a located path appears in `dedupeByLocated locate raw`
exactly when some raw spelling locates to it. -/
theorem dedupe_located_keys_mem (locate : String → Location) (raw : List String) (k : String) :
    k ∈ (dedupeByLocated locate raw).map (·.located) ↔ ∃ s ∈ raw, (locate s).path = k := by
  unfold dedupeByLocated
  rw [foldl_insertByLocated_mem]
  simp

/-- **Canonical ordering**: the located keys of `dedupeByLocated` are strictly
increasing. -/
theorem dedupe_located_keys_sorted (locate : String → Location) (raw : List String) :
    ((dedupeByLocated locate raw).map (·.located)).Pairwise strLt :=
  foldl_insertByLocated_pairwise locate raw [] List.Pairwise.nil

/-- **No duplicate reads**: every physical file appears at most once in the
deduplicated evidence list. -/
theorem dedupe_located_keys_nodup (locate : String → Location) (raw : List String) :
    ((dedupeByLocated locate raw).map (·.located)).Nodup := by
  unfold List.Nodup
  exact (dedupe_located_keys_sorted locate raw).imp
    (fun {a b} (hab : strLt a b) (heq : a = b) => string_lt_irrefl a (heq ▸ hab))

private theorem pairwise_lt_eq_of_mem_iff {l₁ l₂ : List String}
    (h₁ : l₁.Pairwise strLt) (h₂ : l₂.Pairwise strLt)
    (hmem : ∀ x, x ∈ l₁ ↔ x ∈ l₂) : l₁ = l₂ := by
  induction l₁ generalizing l₂ with
  | nil =>
    cases l₂ with
    | nil => rfl
    | cons y ys =>
      have : y ∈ ([] : List String) := (hmem y).mpr (List.mem_cons_self ..)
      simp at this
  | cons x xs ih =>
    cases l₂ with
    | nil =>
      have : x ∈ ([] : List String) := (hmem x).mp (List.mem_cons_self ..)
      simp at this
    | cons y ys =>
      rw [List.pairwise_cons] at h₁ h₂
      have hxy : x = y := by
        have hx_in : x ∈ y :: ys := (hmem x).mp (List.mem_cons_self ..)
        have hy_in : y ∈ x :: xs := (hmem y).mpr (List.mem_cons_self ..)
        rcases List.mem_cons.mp hx_in with rfl | hx_ys
        · rfl
        · rcases List.mem_cons.mp hy_in with rfl | hy_xs
          · rfl
          · exact absurd (string_lt_trans (h₁.1 y hy_xs) (h₂.1 x hx_ys)) (string_lt_irrefl x)
      subst hxy
      congr 1
      apply ih h₁.2 h₂.2
      intro z
      constructor
      · intro hz
        have hzx : strLt x z := h₁.1 z hz
        have hne : z ≠ x := fun heq => string_lt_irrefl x (heq ▸ hzx)
        rcases List.mem_cons.mp ((hmem z).mp (List.mem_cons_of_mem x hz)) with rfl | hz'
        · exact absurd rfl hne
        · exact hz'
      · intro hz
        have hzx : strLt x z := h₂.1 z hz
        have hne : z ≠ x := fun heq => string_lt_irrefl x (heq ▸ hzx)
        rcases List.mem_cons.mp ((hmem z).mpr (List.mem_cons_of_mem x hz)) with rfl | hz'
        · exact absurd rfl hne
        · exact hz'

/-- **Mixed-spelling invariance**: two raw evidence lists covering the same set
of located files (e.g. canonical checkout vs symlinked/relative compile
database mixed with canonical `source_root`) produce the exact same ordered
sequence of located paths. -/
theorem mixed_spelling_same_located_sequence (locate : String → Location)
    {raw₁ raw₂ : List String}
    (hsame : ∀ k, (∃ s ∈ raw₁, (locate s).path = k) ↔ (∃ s ∈ raw₂, (locate s).path = k)) :
    (dedupeByLocated locate raw₁).map (·.located) =
      (dedupeByLocated locate raw₂).map (·.located) := by
  apply pairwise_lt_eq_of_mem_iff
    (dedupe_located_keys_sorted locate raw₁)
    (dedupe_located_keys_sorted locate raw₂)
  intro k
  rw [dedupe_located_keys_mem, dedupe_located_keys_mem]
  exact hsame k

/-- **First-cited file invariance**: the first physical file naming a pre-pass
token is identical across mixed spellings. -/
theorem first_citing_located_file_invariant (locate : String → Location)
    (namesToken : String → Bool) {raw₁ raw₂ : List String}
    (hsame : ∀ k, (∃ s ∈ raw₁, (locate s).path = k) ↔ (∃ s ∈ raw₂, (locate s).path = k)) :
    ((dedupeByLocated locate raw₁).map (·.located)).find? namesToken =
      ((dedupeByLocated locate raw₂).map (·.located)).find? namesToken := by
  rw [mixed_spelling_same_located_sequence locate hsame]

/-- **Re-check invariance**: the scope re-check decision over deduplicated
evidence files is identical across mixed spellings. -/
theorem recheck_invariant_under_mixed_spelling (locate : String → Location)
    (ok : Bool) (namesToken : String → Bool) {raw₁ raw₂ : List String}
    (hsame : ∀ k, (∃ s ∈ raw₁, (locate s).path = k) ↔ (∃ s ∈ raw₂, (locate s).path = k)) :
    recheck ok ((dedupeByLocated locate raw₁).map (fun f => namesToken f.located)) =
      recheck ok ((dedupeByLocated locate raw₂).map (fun f => namesToken f.located)) := by
  have hmap : ∀ xs : List EvidenceFile,
      xs.map (fun f => namesToken f.located) = (xs.map (·.located)).map namesToken := by
    intro xs; simp [List.map_map, Function.comp_def]
  rw [hmap, hmap, mixed_spelling_same_located_sequence locate hsame]

/-! ## Fail-closed refusal on escaping or uncanonicalizable paths -/

/-- Root-containment and resolution gate for exclusion evidence paths
(`exclusion_evidence` checking `input_paths::place` and resolution). -/
def evidenceGate (placements : List Placement) (allResolved : Bool) : Bool :=
  allResolved && placements.all admitsPlacement

/-- **Escaping path drops the exclusion**: a generator source or link-line path
that resolves outside its declared root (`Placement.escapes`) fails closed. -/
theorem escaping_source_drops_exclusion {ps : List Placement} {allResolved : Bool}
    (h : Placement.escapes ∈ ps) (namesToken : List Bool) :
    recheck (evidenceGate ps allResolved) namesToken = false := by
  have hgate : evidenceGate ps allResolved = false := by
    unfold evidenceGate
    cases allResolved with
    | false => rfl
    | true =>
      simp only [Bool.true_and, List.all_eq_false]
      exact ⟨Placement.escapes, h, by decide⟩
  rw [hgate]
  rfl

/-- **Unrelated path drops the exclusion**: a path lying outside the declared
root (`Placement.unrelated`, e.g. absolute path or `..` traversal) fails closed. -/
theorem unrelated_source_drops_exclusion {ps : List Placement} {allResolved : Bool}
    (h : Placement.unrelated ∈ ps) (namesToken : List Bool) :
    recheck (evidenceGate ps allResolved) namesToken = false := by
  have hgate : evidenceGate ps allResolved = false := by
    unfold evidenceGate
    cases allResolved with
    | false => rfl
    | true =>
      simp only [Bool.true_and, List.all_eq_false]
      exact ⟨Placement.unrelated, h, by decide⟩
  rw [hgate]
  rfl

/-- **Uncanonicalizable / unresolved path drops the exclusion**: when a
required evidence path cannot be canonicalized (`allResolved = false`), the
gate fails closed. -/
theorem unresolved_path_drops_exclusion (ps : List Placement) (namesToken : List Bool) :
    recheck (evidenceGate ps false) namesToken = false := rfl

/-- **Refused path never closes a member**: an exclusion dropped because a path
escaped or could not be canonicalized, whose unit is unread, keeps the run's
member closure open. -/
theorem refused_path_never_closes_member {units : List UnitReading}
    {excluded : List Exclusion} {e : Exclusion}
    {ps : List Placement} {allResolved : Bool} {namesToken : List Bool}
    (he : e ∈ excluded)
    (hholds : e.holds = recheck (evidenceGate ps allResolved) namesToken)
    (hfail : allResolved = false ∨ Placement.escapes ∈ ps ∨ Placement.unrelated ∈ ps)
    (hr : e.reading = none) :
    prepassClosure units excluded = .opened := by
  have hfalse : e.holds = false := by
    rw [hholds]
    rcases hfail with rfl | hesc | hunrel
    · exact unresolved_path_drops_exclusion ps namesToken
    · exact escaping_source_drops_exclusion hesc namesToken
    · exact unrelated_source_drops_exclusion hunrel namesToken
  exact _root_.QCore.MemberPrepassRoutes.a_stale_exclusion_never_closes_a_member he hfalse hr

end QCore.MemberPrepassMixedSpelling

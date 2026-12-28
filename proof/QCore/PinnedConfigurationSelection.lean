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
# Declared configuration selection on the pinned route (`QCore.PinnedConfigurationSelection`)

Card CONF-07 (`CONF-PINNED-ROUTE-CONFIGURATION`,
`crates/qcore-audit/src/pinned_route/configurations.rs`). A compile database can
record one C file under several configurations (working directory and complete
command). The pinned Cycle 19 route used to keep the first record of such a
file, a choice made by database order. It now analyses a file with several
configurations only under the one configuration its declaration selects, and
refuses otherwise.

* `decideConfiguration` is the per-file decision the Rust route takes, bound to
  it by `crates/qcore-audit/tests/vectors/pinned_configuration_selection.vectors.json`.
  `selects_iff` states exactly when it selects: one configuration and no
  declaration, or a declaration matching exactly one configuration; every
  other case refuses (`undeclared_many_refuses`, `stale_declaration_refuses`).
* `choose` is the list model of the same rule: the configurations of one file in
  database order and an optional declaration (a predicate). It returns a
  configuration exactly when one configuration is admissible
  (`choose_eq_some_iff`), so the result never depends on database order
  (`choose_perm`) and an undeclared file with two distinct configurations is
  refused (`undeclared_two_configurations_refuse`).
* `recordsDeclaration` and `recordOf` are the run's record of its choices (card
  CONF-PINNED-ROUTE-CONFIGURATION-RECORD). A file analysed without a record had
  one configuration and no declaration (`unrecorded_selection_iff`), a refused
  file leaves none (`recorded_is_selected`), and a record carries the digest of
  the configuration analysed (`record_names_the_choice`), in any database order
  (`record_perm`). That distinct commands have distinct digests is the premise
  `hinj` of `record_identifies_the_choice`, not a theorem.
-/

namespace QCore.PinnedConfigurationSelection

/-- How many distinct configurations the database records for one file. -/
inductive Distinct where
  | one
  | many
  deriving DecidableEq, Repr

/-- What the file's declaration selects among those configurations. -/
inductive Declaration where
  | absent
  | matchesNone
  | matchesOne
  | matchesMany
  deriving DecidableEq, Repr

/-- The route's decision for one file. -/
inductive Decision where
  | keepOnly
  | keepDeclared
  | refuseUndeclared
  | refuseUnmatched
  | refuseAmbiguous
  deriving DecidableEq, Repr

def decideConfiguration : Distinct → Declaration → Decision
  | .one, .absent => .keepOnly
  | .many, .absent => .refuseUndeclared
  | _, .matchesNone => .refuseUnmatched
  | _, .matchesOne => .keepDeclared
  | _, .matchesMany => .refuseAmbiguous

/-- A decision that analyses the file. -/
def Decision.selects : Decision → Bool
  | .keepOnly => true
  | .keepDeclared => true
  | _ => false

/-- The decision selects exactly for one undeclared configuration or one
declared match. -/
theorem selects_iff (d : Distinct) (c : Declaration) :
    (decideConfiguration d c).selects = true ↔
      (d = .one ∧ c = .absent) ∨ c = .matchesOne := by
  cases d <;> cases c <;> decide

/-- Several configurations without a declaration are refused. -/
theorem undeclared_many_refuses :
    decideConfiguration .many .absent = .refuseUndeclared := rfl

/-- A declaration selecting nothing is refused, however many configurations
there are: a stale declaration never falls back to the database order. -/
theorem stale_declaration_refuses (d : Distinct) :
    decideConfiguration d .matchesNone = .refuseUnmatched := by
  cases d <;> rfl

/-- A declaration selecting several configurations is refused. -/
theorem ambiguous_declaration_refuses (d : Distinct) :
    decideConfiguration d .matchesMany = .refuseAmbiguous := by
  cases d <;> rfl

/-- Parity: a file with one configuration and no declaration keeps what the
selection mode kept before the card. -/
theorem single_undeclared_is_kept :
    decideConfiguration .one .absent = .keepOnly := rfl

/-- The decisions whose declaration the run's assumptions record. -/
def Decision.records : Decision → Bool
  | .keepDeclared => true
  | _ => false

/-- Whether one file's declaration is recorded. -/
def recordsDeclaration (d : Distinct) (c : Declaration) : Bool :=
  (decideConfiguration d c).records

/-- Only an analysed file is recorded: a refused choice leaves no record. -/
theorem recorded_is_selected (d : Distinct) (c : Declaration)
    (h : recordsDeclaration d c = true) :
    (decideConfiguration d c).selects = true := by
  cases d <;> cases c <;> first | rfl | cases h

/-- A file is analysed without a record exactly when it has one configuration
and no declaration, so no choice among configurations goes unrecorded. -/
theorem unrecorded_selection_iff (d : Distinct) (c : Declaration) :
    ((decideConfiguration d c).selects = true ∧ recordsDeclaration d c = false) ↔
      (d = .one ∧ c = .absent) := by
  cases d <;> cases c <;> decide

/-- A file with several configurations is analysed only with a record. -/
theorem many_selected_is_recorded (c : Declaration)
    (h : (decideConfiguration .many c).selects = true) :
    recordsDeclaration .many c = true := by
  cases c <;> first | rfl | cases h

section ListModel

variable {α : Type} [DecidableEq α]

/-- A configuration the declaration admits; with no declaration every one is. -/
def admissible (declared : Option (α → Bool)) (c : α) : Bool :=
  match declared with
  | none => true
  | some p => p c

/-- The selection: the admissible configurations, which must all be one. -/
def choose (cs : List α) (declared : Option (α → Bool)) : Option α :=
  match cs.filter (admissible declared) with
  | [] => none
  | c :: rest => if rest.all (· == c) then some c else none

omit [DecidableEq α] in
/-- Membership in the admissible configurations. -/
theorem mem_admissible (cs : List α) (declared : Option (α → Bool)) (x : α) :
    x ∈ cs.filter (admissible declared) ↔ x ∈ cs ∧ admissible declared x = true :=
  List.mem_filter

/-- The chosen configuration is the unique admissible one of the file. -/
theorem choose_eq_some_iff (cs : List α) (declared : Option (α → Bool)) (c : α) :
    choose cs declared = some c ↔
      (c ∈ cs ∧ admissible declared c = true) ∧
        ∀ c' ∈ cs, admissible declared c' = true → c' = c := by
  have hmem := mem_admissible cs declared
  unfold choose
  generalize cs.filter (admissible declared) = fs at hmem ⊢
  cases fs with
  | nil =>
    constructor
    · intro h
      cases h
    · rintro ⟨⟨hc, hadm⟩, _⟩
      cases (hmem c).mpr ⟨hc, hadm⟩
  | cons head rest =>
    have hh := (hmem head).mp List.mem_cons_self
    by_cases hall : (rest.all (· == head)) = true
    · simp only [hall, ↓reduceIte]
      constructor
      · intro h
        cases h
        refine ⟨hh, ?_⟩
        intro c' hc' hadm
        rcases List.mem_cons.mp ((hmem c').mpr ⟨hc', hadm⟩) with heq | hrest
        · exact heq
        · have := List.all_eq_true.mp hall c' hrest
          exact beq_iff_eq.mp this
      · rintro ⟨_, huniq⟩
        rw [huniq head hh.1 hh.2]
    · simp only [hall]
      constructor
      · intro h
        cases h
      · rintro ⟨_, huniq⟩
        exfalso
        apply hall
        apply List.all_eq_true.mpr
        intro x hx
        have hx' := (hmem x).mp (List.mem_cons_of_mem _ hx)
        apply beq_iff_eq.mpr
        rw [huniq x hx'.1 hx'.2, huniq head hh.1 hh.2]

/-- Database order never decides: permuted records choose the same
configuration. -/
theorem choose_perm (cs cs' : List α) (declared : Option (α → Bool))
    (hperm : cs.Perm cs') : choose cs declared = choose cs' declared := by
  cases h : choose cs' declared with
  | none =>
    cases h' : choose cs declared with
    | none => rfl
    | some c =>
      have := (choose_eq_some_iff cs declared c).mp h'
      have hc : choose cs' declared = some c := by
        apply (choose_eq_some_iff cs' declared c).mpr
        refine ⟨⟨hperm.mem_iff.mp this.1.1, this.1.2⟩, ?_⟩
        intro c' hc' hadm
        exact this.2 c' (hperm.mem_iff.mpr hc') hadm
      rw [h] at hc
      cases hc
  | some c =>
    apply (choose_eq_some_iff cs declared c).mpr
    have := (choose_eq_some_iff cs' declared c).mp h
    refine ⟨⟨hperm.mem_iff.mpr this.1.1, this.1.2⟩, ?_⟩
    intro c' hc' hadm
    exact this.2 c' (hperm.mem_iff.mp hc') hadm

/-- Two distinct configurations and no declaration: refused, in either order
(the pinned route's former first-record choice). -/
theorem undeclared_two_configurations_refuse (a b : α) (hab : a ≠ b) :
    choose [a, b] none = none := by
  cases h : choose [a, b] none with
  | none => rfl
  | some c =>
    have := (choose_eq_some_iff [a, b] none c).mp h
    have ha : a = c := this.2 a (by simp) rfl
    have hb : b = c := this.2 b (by simp) rfl
    exact absurd (ha.trans hb.symm) hab

/-- A declaration admitting exactly one of two configurations chooses it, in
either order. -/
theorem declared_one_of_two_is_chosen (a b : α) (p : α → Bool)
    (ha : p a = true) (hb : p b = false) :
    choose [a, b] (some p) = some a ∧ choose [b, a] (some p) = some a := by
  have key : ∀ cs : List α, cs.Perm [a, b] → choose cs (some p) = some a := by
    intro cs hperm
    apply (choose_eq_some_iff cs (some p) a).mpr
    refine ⟨⟨hperm.mem_iff.mpr (by simp), ha⟩, ?_⟩
    intro c' hc' hadm
    have : c' ∈ [a, b] := hperm.mem_iff.mp hc'
    simp only [List.mem_cons, List.not_mem_nil, or_false] at this
    rcases this with h | h
    · exact h
    · subst h; simp [admissible, hb] at hadm
  exact ⟨key _ (List.Perm.refl _), key _ (List.Perm.swap a b [])⟩

/-- The record of one declared file: the digest of the configuration chosen. -/
def recordOf {δ : Type} (digest : α → δ) (cs : List α) (p : α → Bool) : Option δ :=
  (choose cs (some p)).map digest

/-- A record exists exactly when a configuration is chosen, and carries that
configuration's digest. -/
theorem record_names_the_choice {δ : Type} (digest : α → δ) (cs : List α)
    (p : α → Bool) (r : δ) :
    recordOf digest cs p = some r ↔
      ∃ c, choose cs (some p) = some c ∧ digest c = r := by
  simp [recordOf]

/-- The record never depends on database order. -/
theorem record_perm {δ : Type} (digest : α → δ) (cs cs' : List α) (p : α → Bool)
    (hperm : cs.Perm cs') : recordOf digest cs p = recordOf digest cs' p := by
  unfold recordOf
  rw [choose_perm cs cs' (some p) hperm]

/-- Where the digest separates the file's configurations, a configuration of
the file with the recorded digest is the one analysed. -/
theorem record_identifies_the_choice {δ : Type} (digest : α → δ) (cs : List α)
    (p : α → Bool) (c c' : α)
    (hinj : ∀ a ∈ cs, ∀ b ∈ cs, digest a = digest b → a = b)
    (hchosen : choose cs (some p) = some c) (hmem : c' ∈ cs)
    (hrecord : recordOf digest cs p = some (digest c')) : c' = c := by
  obtain ⟨d, hd, heq⟩ := (record_names_the_choice digest cs p _).mp hrecord
  rw [hchosen] at hd
  cases hd
  exact (hinj c ((choose_eq_some_iff cs (some p) c).mp hchosen).1.1 c' hmem heq).symm

end ListModel

end QCore.PinnedConfigurationSelection

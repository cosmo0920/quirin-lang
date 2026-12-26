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

namespace QCore.CrossModulePointerLink

/-! Soundness model for cross-module fragment linking and pointer-place linking:
- Card 3 (`FRAGMENT-PARTIAL-LINK`): obligation lifecycle, final-verdict gating,
  and commutative/associative conflict-preserving definition merges.
- Card 4 (`CROSS-MODULE-POINTER-PLACE-IDENTITY`): place identity refusal guards
  for unions, bit-fields, casts, layout mismatches, and target mismatches.
- Card 5 (`CROSS-MODULE-POINTER-USE-SUMMARY`): commutative/associative per-place
  use-summary algebra with an absorbing `openUnknown` element.
- Card 6 (`CROSS-MODULE-POINTER-LINK`): closed-world single-owner/single-releaser
  discharge rule and irreversibility of fail-closed `unknown` states under
  additional unit merges. -/

/-! ## Card 3: `FRAGMENT-PARTIAL-LINK` -/

/-- Lifecycle state of a waiting fragment-link obligation. -/
inductive ObState where
  | undef
  | resolved
  | discharged
  | refused
  deriving DecidableEq, Repr

/-- Returns `true` iff every obligation in the list is `discharged`. -/
def allDischarged : List ObState → Bool
  | [] => true
  | .discharged :: rest => allDischarged rest
  | _ :: _ => false

theorem allDischarged_iff (obs : List ObState) :
    allDischarged obs = true ↔ ∀ o ∈ obs, o = .discharged := by
  induction obs with
  | nil =>
    simp [allDischarged]
  | cons hd tl ih =>
    cases hd <;> simp [allDischarged, ih]

theorem allDischarged_false_of_mem_ne (obs : List ObState) (o : ObState)
    (hmem : o ∈ obs) (hne : o ≠ .discharged) :
    allDischarged obs = false := by
  cases h : allDischarged obs with
  | false => rfl
  | true =>
    exfalso
    exact hne ((allDischarged_iff obs).mp h o hmem)

/-- Final linked safety predicate: `true` iff the base analysis is safe and
every waiting obligation has been discharged. -/
def finalVerdict (baseSafe : Bool) (obs : List ObState) : Bool :=
  baseSafe && allDischarged obs

theorem finalVerdict_true_iff (baseSafe : Bool) (obs : List ObState) :
    finalVerdict baseSafe obs = true ↔
      baseSafe = true ∧ allDischarged obs = true := by
  cases baseSafe <;> simp [finalVerdict]

theorem linked_safe_requires_all_discharged (baseSafe : Bool) (obs : List ObState)
    (h : finalVerdict baseSafe obs = true) :
    baseSafe = true ∧ ∀ o ∈ obs, o = .discharged := by
  have ⟨hb, hall⟩ := (finalVerdict_true_iff baseSafe obs).mp h
  exact ⟨hb, (allDischarged_iff obs).mp hall⟩

theorem waiting_obligation_prevents_safe (baseSafe : Bool) (obs : List ObState)
    (o : ObState) (hmem : o ∈ obs) (hwait : o = .undef ∨ o = .resolved) :
    finalVerdict baseSafe obs = false := by
  have hne : o ≠ .discharged := by
    rcases hwait with rfl | rfl <;> decide
  have hfalse := allDischarged_false_of_mem_ne obs o hmem hne
  simp [finalVerdict, hfalse]

theorem refused_obligation_prevents_safe (baseSafe : Bool) (obs : List ObState)
    (hmem : ObState.refused ∈ obs) :
    finalVerdict baseSafe obs = false := by
  have hfalse := allDischarged_false_of_mem_ne obs .refused hmem (by decide)
  simp [finalVerdict, hfalse]

theorem base_not_safe_prevents_linked_safe (baseSafe : Bool) (obs : List ObState)
    (h : baseSafe = false) :
    finalVerdict baseSafe obs = false := by
  subst h
  rfl

/-- Definition resolution state for a symbol across partial links. -/
inductive DefState where
  | none
  | unique (id : Nat)
  | conflict
  deriving DecidableEq, Repr

/-- Order-independent merge of symbol definition states; two definitions for the
same symbol always conflict. -/
def mergeDef : DefState → DefState → DefState
  | .none, d => d
  | d, .none => d
  | .conflict, _ => .conflict
  | _, .conflict => .conflict
  | .unique _, .unique _ => .conflict

theorem mergeDef_comm (a b : DefState) :
    mergeDef a b = mergeDef b a := by
  cases a <;> cases b <;> rfl

theorem mergeDef_assoc (a b c : DefState) :
    mergeDef (mergeDef a b) c = mergeDef a (mergeDef b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem duplicate_def_conflicts (id1 id2 : Nat) :
    mergeDef (.unique id1) (.unique id2) = .conflict :=
  rfl

/-! ## Card 4: `CROSS-MODULE-POINTER-PLACE-IDENTITY` -/

/-- Admission predicate for cross-module pointer-place identity.
Refuses unions, bit-fields, record casts, layout mismatches, and target mismatches. -/
def PlaceValid (isUnion isBitfield isCast layoutMatch targetMatch : Bool) : Bool :=
  !isUnion && !isBitfield && !isCast && layoutMatch && targetMatch

theorem union_refuses (isUnion isBitfield isCast layoutMatch targetMatch : Bool)
    (h : isUnion = true) :
    PlaceValid isUnion isBitfield isCast layoutMatch targetMatch = false := by
  subst h
  rfl

theorem bitfield_refuses (isUnion isBitfield isCast layoutMatch targetMatch : Bool)
    (h : isBitfield = true) :
    PlaceValid isUnion isBitfield isCast layoutMatch targetMatch = false := by
  subst h
  cases isUnion <;> rfl

theorem cast_refuses (isUnion isBitfield isCast layoutMatch targetMatch : Bool)
    (h : isCast = true) :
    PlaceValid isUnion isBitfield isCast layoutMatch targetMatch = false := by
  subst h
  cases isUnion <;> cases isBitfield <;> rfl

theorem layout_mismatch_refuses (isUnion isBitfield isCast layoutMatch targetMatch : Bool)
    (h : layoutMatch = false) :
    PlaceValid isUnion isBitfield isCast layoutMatch targetMatch = false := by
  subst h
  cases isUnion <;> cases isBitfield <;> cases isCast <;> rfl

theorem target_mismatch_refuses (isUnion isBitfield isCast layoutMatch targetMatch : Bool)
    (h : targetMatch = false) :
    PlaceValid isUnion isBitfield isCast layoutMatch targetMatch = false := by
  subst h
  cases isUnion <;> cases isBitfield <;> cases isCast <;> cases layoutMatch <;> rfl

theorem placeValid_iff (u b c l t : Bool) :
    PlaceValid u b c l t = true ↔
      u = false ∧ b = false ∧ c = false ∧ l = true ∧ t = true := by
  cases u <;> cases b <;> cases c <;> cases l <;> cases t <;> decide

/-! ## Card 5: `CROSS-MODULE-POINTER-USE-SUMMARY` -/

/-- Per-place use summary across translation units: either closed counts of
owning stores, releases, and escapes, or an absorbing `openUnknown` mark. -/
inductive SummaryState where
  | closed (stores releases escapes : Nat)
  | openUnknown
  deriving DecidableEq, Repr

/-- Fail-closed merge of per-place use summaries (`openUnknown` is absorbing). -/
def mergeSummary : SummaryState → SummaryState → SummaryState
  | .openUnknown, _ => .openUnknown
  | _, .openUnknown => .openUnknown
  | .closed s1 r1 e1, .closed s2 r2 e2 => .closed (s1 + s2) (r1 + r2) (e1 + e2)

theorem mergeSummary_comm (a b : SummaryState) :
    mergeSummary a b = mergeSummary b a := by
  cases a <;> cases b <;> simp [mergeSummary, Nat.add_comm]

theorem mergeSummary_assoc (a b c : SummaryState) :
    mergeSummary (mergeSummary a b) c = mergeSummary a (mergeSummary b c) := by
  cases a <;> cases b <;> cases c <;> simp [mergeSummary, Nat.add_assoc]

theorem open_absorbing_left (s : SummaryState) :
    mergeSummary .openUnknown s = .openUnknown :=
  rfl

theorem open_absorbing_right (s : SummaryState) :
    mergeSummary s .openUnknown = .openUnknown := by
  cases s <;> rfl

/-! ## Card 6: `CROSS-MODULE-POINTER-LINK` -/

/-- Cross-module pointer-place link decision. -/
inductive LinkDecision where
  | discharged
  | unknown
  deriving DecidableEq, Repr

/-- Decides a cross-module pointer place over the merged summary.
Discharges iff the program is closed (`!dlopen`, `!missingUnit`) and the merged
summary shows exactly one storing owner, one releaser, and zero escapes. -/
def decidePlace (dlopen missingUnit : Bool) (merged : SummaryState) : LinkDecision :=
  if !dlopen && !missingUnit && merged == .closed 1 1 0 then
    .discharged
  else
    .unknown

theorem dlopen_keeps_unknown (missingUnit : Bool) (merged : SummaryState) :
    decidePlace true missingUnit merged = .unknown :=
  rfl

theorem missing_unit_keeps_unknown (dlopen : Bool) (merged : SummaryState) :
    decidePlace dlopen true merged = .unknown := by
  cases dlopen <;> rfl

theorem open_summary_keeps_unknown (dlopen missingUnit : Bool) :
    decidePlace dlopen missingUnit .openUnknown = .unknown := by
  cases dlopen <;> cases missingUnit <;> rfl

theorem escape_keeps_unknown (dlopen missingUnit : Bool) (s r e : Nat) (he : e > 0) :
    decidePlace dlopen missingUnit (.closed s r e) = .unknown := by
  have hne : SummaryState.closed s r e ≠ .closed 1 1 0 := by
    intro h
    injection h with _ _ heq
    omega
  cases dlopen <;> cases missingUnit <;> simp [decidePlace, hne]

theorem discharged_iff_closed_single_owner_single_releaser
    (dlopen missingUnit : Bool) (merged : SummaryState) :
    decidePlace dlopen missingUnit merged = .discharged ↔
      dlopen = false ∧ missingUnit = false ∧ merged = .closed 1 1 0 := by
  cases dlopen <;> cases missingUnit <;> simp [decidePlace]

/-- Conditions under which a place is irreversibly `unknown` and cannot be
discharged by merging any additional translation unit. -/
def IrreversiblyUnknown (dlopen missingUnit : Bool) (merged : SummaryState) : Prop :=
  dlopen = true ∨
  missingUnit = true ∨
  merged = .openUnknown ∨
  ∃ s r e, merged = .closed s r e ∧ (e > 0 ∨ s > 1 ∨ r > 1)

theorem adding_unit_never_turns_unknown_into_safe
    (dlopen missingUnit : Bool) (merged extra : SummaryState)
    (h : IrreversiblyUnknown dlopen missingUnit merged) :
    decidePlace dlopen missingUnit (mergeSummary merged extra) = .unknown := by
  rcases h with rfl | rfl | rfl | ⟨s, r, e, rfl, hbad⟩
  · exact dlopen_keeps_unknown missingUnit _
  · exact missing_unit_keeps_unknown dlopen _
  · rw [open_absorbing_left]
    exact open_summary_keeps_unknown dlopen missingUnit
  · cases extra with
    | openUnknown =>
      rw [open_absorbing_right]
      exact open_summary_keeps_unknown dlopen missingUnit
    | closed s2 r2 e2 =>
      have hne : SummaryState.closed (s + s2) (r + r2) (e + e2) ≠ .closed 1 1 0 := by
        intro heq
        injection heq with hs hr he
        omega
      cases hdec : decidePlace dlopen missingUnit (mergeSummary (.closed s r e) (.closed s2 r2 e2)) with
      | unknown => rfl
      | discharged =>
        exfalso
        have ⟨_, _, hclosed⟩ :=
          (discharged_iff_closed_single_owner_single_releaser dlopen missingUnit _).mp hdec
        exact hne hclosed

end QCore.CrossModulePointerLink

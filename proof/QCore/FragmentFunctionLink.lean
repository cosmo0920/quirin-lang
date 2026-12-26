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

namespace QCore.FragmentFunctionLink

/-! Soundness model for `--function-linker` per-unit fact folding
(`LINKER-RUN-MEMBER-FACTS`, `LINKER-SYNC-CENSUS`), Rule 40 per-caller link
standing (`LINKER-LINK-STANDING`), and Rule 110 Stage 1 floor preservation. -/

/-- Four-value verdict lattice ordered by `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Numeric rank embedding the four-value verdict chain. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Partial order on the four-value verdict lattice (`safe < pending < unknown < unsafe_`). -/
def Verdict.le (a b : Verdict) : Prop :=
  a.rank ≤ b.rank

/-- Lattice join (maximum) on the four-value verdict chain. -/
def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≤ b.rank then b else a

/-- Rule 110 Stage 1 floor composition: linking may only preserve or worsen the Stage 1 verdict. -/
def floor (stage1 linked : Verdict) : Verdict :=
  Verdict.join stage1 linked

theorem Verdict.rank_join (a b : Verdict) :
    (Verdict.join a b).rank = max a.rank b.rank := by
  unfold Verdict.join
  split <;> omega

theorem link_respects_stage1_floor (stage1 linked : Verdict) :
    Verdict.le stage1 (floor stage1 linked) := by
  unfold Verdict.le floor
  rw [Verdict.rank_join]
  exact Nat.le_max_left _ _

theorem floor_monotone {s1 s1' l l' : Verdict}
    (hs : Verdict.le s1 s1') (hl : Verdict.le l l') :
    Verdict.le (floor s1 l) (floor s1' l') := by
  unfold Verdict.le floor at *
  rw [Verdict.rank_join, Verdict.rank_join]
  omega

theorem stage1_unknown_not_safe (linked : Verdict) :
    floor .unknown linked ≠ .safe := by
  cases linked <;> decide

theorem floor_preserves_unsafe (linked : Verdict) :
    floor .unsafe_ linked = .unsafe_ := by
  cases linked <;> rfl

/-- Per-unit member-fact state: either a closed list of observed target IDs
or an absorbing `openUnknown` state when a unit cannot be closed. -/
inductive UnitMemberState where
  | closed (targets : List Nat)
  | openUnknown
  deriving DecidableEq, Repr

/-- Fail-closed merge of per-unit member facts (`openUnknown` is absorbing). -/
def mergeMember : UnitMemberState → UnitMemberState → UnitMemberState
  | .openUnknown, _ => .openUnknown
  | _, .openUnknown => .openUnknown
  | .closed ts1, .closed ts2 => .closed (ts1 ++ ts2)

theorem mergeMember_open_left (s : UnitMemberState) :
    mergeMember .openUnknown s = .openUnknown :=
  rfl

theorem mergeMember_open_right (s : UnitMemberState) :
    mergeMember s .openUnknown = .openUnknown := by
  cases s <;> rfl

theorem mergeMember_assoc (a b c : UnitMemberState) :
    mergeMember (mergeMember a b) c = mergeMember a (mergeMember b c) := by
  cases a <;> cases b <;> cases c <;> simp [mergeMember, List.append_assoc]

/-- Left fold of per-unit member facts across a translation-unit census. -/
def foldUnitFacts (init : UnitMemberState) (units : List UnitMemberState) : UnitMemberState :=
  units.foldl mergeMember init

theorem foldUnitFacts_open_init (units : List UnitMemberState) :
    foldUnitFacts .openUnknown units = .openUnknown := by
  induction units with
  | nil => rfl
  | cons u us ih =>
    simp only [foldUnitFacts, List.foldl, mergeMember_open_left] at ih ⊢
    exact ih

theorem foldUnitFacts_open_mem (init : UnitMemberState) (units : List UnitMemberState)
    (h : UnitMemberState.openUnknown ∈ units) :
    foldUnitFacts init units = .openUnknown := by
  induction units generalizing init with
  | nil => cases h
  | cons u us ih =>
    simp only [List.mem_cons] at h
    rcases h with rfl | hmem
    · simp only [foldUnitFacts, List.foldl, mergeMember_open_right]
      exact foldUnitFacts_open_init us
    · exact ih (mergeMember init u) hmem

/-- Rule 40 per-caller link-standing admission predicate (`LINKER-LINK-STANDING`).
A cross-TU link is admitted iff the import is premised, has external linkage,
matches configuration, and matches signature. -/
def LinkStandingAdmitted (premised externalLinkage configMatch sigMatch : Bool) : Bool :=
  premised && externalLinkage && configMatch && sigMatch

theorem static_import_refuses (premised externalLinkage configMatch sigMatch : Bool)
    (h : externalLinkage = false) :
    LinkStandingAdmitted premised externalLinkage configMatch sigMatch = false := by
  subst h
  cases premised <;> rfl

theorem signature_mismatch_refuses (premised externalLinkage configMatch sigMatch : Bool)
    (h : sigMatch = false) :
    LinkStandingAdmitted premised externalLinkage configMatch sigMatch = false := by
  subst h
  cases premised <;> cases externalLinkage <;> cases configMatch <;> rfl

theorem config_mismatch_refuses (premised externalLinkage configMatch sigMatch : Bool)
    (h : configMatch = false) :
    LinkStandingAdmitted premised externalLinkage configMatch sigMatch = false := by
  subst h
  cases premised <;> cases externalLinkage <;> rfl

theorem unpremised_import_refuses (premised externalLinkage configMatch sigMatch : Bool)
    (h : premised = false) :
    LinkStandingAdmitted premised externalLinkage configMatch sigMatch = false := by
  subst h
  rfl

theorem admitted_iff_all_four (p e c s : Bool) :
    LinkStandingAdmitted p e c s = true ↔
      p = true ∧ e = true ∧ c = true ∧ s = true := by
  cases p <;> cases e <;> cases c <;> cases s <;> decide

end QCore.FragmentFunctionLink

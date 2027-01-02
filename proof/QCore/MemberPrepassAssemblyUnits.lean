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

import QCore.MemberNonCUnits

/-!
# Assembly units in the member pre-pass (card MEMBER-PREPASS-ASSEMBLY-UNITS)

Gateway rule 12n, amended in place. Previously, the member-facts pre-pass
skipped every non-C unit whose `-E` text named no watched token, under C's
premise that a unit reaches a member only through its record's definition and
a function only through its name. That premise holds for C and whole-text C++,
not for assembly (`.S`, `.s`), which writes through offsets and symbols no
record names (and whose `-E` output for `.s` is empty).

This module formalises the fail-closed decision function
`crates/qcore-audit/src/member_prepass.rs::non_c_prepass_action`:

* Every non-C unit that is not a whole-text C++ unit (assembly `.S`/`.s`,
  other non-C/non-C++ units, or non-textual C++ units) maps to `unreadOpenAll`
  regardless of whether its `-E` text names any watched token
  (`non_whole_text_never_skipped`, `assembly_never_skipped`).
* An assembly unit naming no token (including `.s` with empty `-E` output)
  and an assembly unit naming a watched token both produce `none` (`unread`)
  and open every member (`silent_assembly_unit_opens_every_member`,
  `naming_assembly_unit_opens_every_member`).
* An assembly unit with hidden offset/symbol stores (`stores ≠ []`) that names
  no token can never allow a closed run set
  (`assembly_unit_with_hidden_offset_stores_never_closes`).
* Whole-text C++ units keep the `CALLBACK-MEMBER-NON-C-UNITS` behaviour:
  silent ones are skipped (`whole_text_cxx_silent_keeps_run_set`) and ones
  naming only unrelated checked tokens keep unrelated members closed
  (`whole_text_cxx_naming_other_token_closes_unrelated_member`).
* **Main soundness theorem**
  (`closed_run_covers_every_store_without_assembly_premise`): assuming C/C++'s
  `Reaches` premise *only* for whole-text C++ units (never for assembly or
  other non-whole-text-C++ units), a closed run set covers every store in
  every read unit and every non-C unit.
-/

namespace QCore.MemberPrepassAssemblyUnits

open QCore.OpCallbacks (Closure UnitReading runClosure)
open QCore.MemberNonCUnits (Text Unread opens opensRecorded reading recorded)

/-- Classification of a preprocessed non-C unit in `member_prepass.rs`. -/
inductive UnitKind where
  | wholeTextCxx
  | assembly
  | nonTextualCxx
  | otherNonC
  deriving DecidableEq, Repr

/-- Whether a non-C unit is a whole-text C++ unit (`scoped_cxx == Ok(true)`). -/
def isWholeTextCxx : UnitKind → Bool
  | .wholeTextCxx => true
  | .assembly => false
  | .nonTextualCxx => false
  | .otherNonC => false

/-- Action taken by `member_prepass::run` on a preprocessed non-C unit
(`member_prepass::NonCPrepassAction`). -/
inductive NonCAction where
  | skip
  | unreadScoped
  | unreadOpenAll
  deriving DecidableEq, Repr

/-- Pure decision function mirroring `member_prepass::non_c_prepass_action`. -/
def nonCAction (wholeTextCxx namesAnyToken : Bool) : NonCAction :=
  if !wholeTextCxx then
    .unreadOpenAll
  else if namesAnyToken then
    .unreadScoped
  else
    .skip

/-- A preprocessed non-C unit in the program (not excluded as outside). -/
structure PreprocessedNonC where
  kind : UnitKind
  names : String → Bool
  stores : List String

/-- The member-prepass reading of a preprocessed non-C unit for one member's
closure graph, given the run's final checked token set `checked`. -/
def unitReading (u : PreprocessedNonC) (checked graph : List String) : UnitReading :=
  match nonCAction (isWholeTextCxx u.kind) (checked.any u.names) with
  | .skip => some (.closed [])
  | .unreadScoped => reading ⟨.whole u.names, u.stores⟩ checked graph
  | .unreadOpenAll => reading ⟨.undecided, u.stores⟩ checked graph

/-- C/C++'s token-naming premise, restricted strictly to whole-text C++ units.
No premise is assumed for assembly, non-textual C++, or other non-C units. -/
def WholeTextCxxReaches (u : PreprocessedNonC) (graph : List String) : Prop :=
  u.kind = .wholeTextCxx → u.stores ≠ [] → ∃ t ∈ graph, u.names t = true

/-- Any non-whole-text-C++ unit is never skipped, whether or not it names a
watched token. -/
theorem non_whole_text_never_skipped (namesAnyToken : Bool) :
    nonCAction false namesAnyToken = .unreadOpenAll := by
  cases namesAnyToken <;> rfl

/-- An assembly unit is never skipped, regardless of whether its `-E` text
names any watched token. -/
theorem assembly_never_skipped (namesAnyToken : Bool) :
    nonCAction (isWholeTextCxx .assembly) namesAnyToken = .unreadOpenAll := by
  exact non_whole_text_never_skipped namesAnyToken

/-- Every non-whole-text-C++ unit yields `none` (unread) for every member. -/
theorem non_whole_text_reading_is_unread {u : PreprocessedNonC}
    (hk : isWholeTextCxx u.kind = false) (checked graph : List String) :
    unitReading u checked graph = none := by
  simp [unitReading, hk, nonCAction, reading, opens, opensRecorded]

/-- **An assembly unit whose `-E` text names no token (including `.s` with
empty `-E` output) opens every member.** -/
theorem silent_assembly_unit_opens_every_member (stores : List String)
    (checked graph : List String) (rs : List UnitReading) :
    runClosure (rs ++ [unitReading ⟨.assembly, fun _ => false, stores⟩ checked graph]) =
      .opened := by
  apply QCore.OpCallbacks.an_unread_unit_keeps_the_member_open
  simp [unitReading, isWholeTextCxx, nonCAction, reading, opens, opensRecorded]

/-- **An assembly unit naming a watched token also opens every member.** -/
theorem naming_assembly_unit_opens_every_member (names : String → Bool)
    (stores : List String) (checked graph : List String) (rs : List UnitReading) :
    runClosure (rs ++ [unitReading ⟨.assembly, names, stores⟩ checked graph]) = .opened := by
  apply QCore.OpCallbacks.an_unread_unit_keeps_the_member_open
  simp [unitReading, isWholeTextCxx, nonCAction, reading, opens, opensRecorded]

/-- **An assembly unit that writes through offsets/symbols (`stores ≠ []`)
while naming no token never allows a closed run set.** -/
theorem assembly_unit_with_hidden_offset_stores_never_closes
    (u : PreprocessedNonC) (hk : u.kind = .assembly)
    (checked graph rs : List String) (prefixReads : List UnitReading) :
    runClosure (prefixReads ++ [unitReading u checked graph]) ≠ .closed rs := by
  have hunread : unitReading u checked graph = none := by
    apply non_whole_text_reading_is_unread
    rw [hk]
    rfl
  have hopen : runClosure (prefixReads ++ [unitReading u checked graph]) = .opened := by
    apply QCore.OpCallbacks.an_unread_unit_keeps_the_member_open
    rw [hunread]
    exact List.mem_append.mpr (Or.inr (List.mem_singleton_self none))
  rw [hopen]
  intro h
  cases h

/-- A whole-text C++ unit naming no checked token is skipped and preserves
the run set. -/
theorem whole_text_cxx_silent_keeps_run_set {u : PreprocessedNonC}
    (hk : u.kind = .wholeTextCxx) {checked graph : List String}
    (hsilent : checked.any u.names = false) (rs : List UnitReading) :
    runClosure (unitReading u checked graph :: rs) = runClosure rs := by
  have hread : unitReading u checked graph = some (.closed []) := by
    simp [unitReading, hk, isWholeTextCxx, hsilent, nonCAction]
  rw [hread]
  exact QCore.AppRkCallbacks.skipping_a_silent_unit_keeps_the_run_set rs

/-- A whole-text C++ unit naming a checked token outside `graph` (with all
graph tokens checked) still closes `graph`. -/
theorem whole_text_cxx_naming_other_token_closes_unrelated_member
    {u : PreprocessedNonC} (hk : u.kind = .wholeTextCxx)
    {checked graph : List String}
    (hall : graph.all (fun t => checked.contains t) = true)
    (hnone : graph.any (fun t => (recorded u.names checked).contains t) = false)
    (rs : List UnitReading) :
    runClosure (unitReading u checked graph :: rs) = runClosure rs := by
  cases hany : checked.any u.names with
  | false =>
    exact whole_text_cxx_silent_keeps_run_set hk hany rs
  | true =>
    have ho : opens (.whole u.names) checked graph = false := by
      simp only [opens, opensRecorded, hall, hnone, Bool.not_true, Bool.false_or]
    have hread : unitReading u checked graph = some (.closed []) := by
      simp [unitReading, hk, isWholeTextCxx, hany, nonCAction, reading, ho]
    rw [hread]
    exact QCore.AppRkCallbacks.skipping_a_silent_unit_keeps_the_run_set rs

/-- A closed run set contains no assembly unit (nor any non-whole-text-C++
unit) among its non-C units. -/
theorem closed_run_contains_no_assembly_unit {read : List (List String)}
    {nonC : List PreprocessedNonC} {checked graph rs : List String}
    (h : runClosure (read.map (fun s => some (Closure.closed s)) ++
      nonC.map (fun u => unitReading u checked graph)) = .closed rs) :
    ∀ u ∈ nonC, u.kind = .wholeTextCxx := by
  have hnone := QCore.MemberNonCUnits.a_closed_run_read_every_unit h
  intro u hu
  cases hk : u.kind with
  | wholeTextCxx => rfl
  | assembly =>
    have hmem : none ∈ read.map (fun s => some (Closure.closed s)) ++
        nonC.map (fun u => unitReading u checked graph) := by
      apply List.mem_append.mpr
      right
      refine List.mem_map.mpr ⟨u, hu, ?_⟩
      exact non_whole_text_reading_is_unread (by rw [hk]; rfl) checked graph
    exact absurd hmem hnone
  | nonTextualCxx =>
    have hmem : none ∈ read.map (fun s => some (Closure.closed s)) ++
        nonC.map (fun u => unitReading u checked graph) := by
      apply List.mem_append.mpr
      right
      refine List.mem_map.mpr ⟨u, hu, ?_⟩
      exact non_whole_text_reading_is_unread (by rw [hk]; rfl) checked graph
    exact absurd hmem hnone
  | otherNonC =>
    have hmem : none ∈ read.map (fun s => some (Closure.closed s)) ++
        nonC.map (fun u => unitReading u checked graph) := by
      apply List.mem_append.mpr
      right
      refine List.mem_map.mpr ⟨u, hu, ?_⟩
      exact non_whole_text_reading_is_unread (by rw [hk]; rfl) checked graph
    exact absurd hmem hnone

/-- **Main soundness theorem without an assembly premise.** Assuming C/C++'s
`Reaches` premise only for whole-text C++ units (and nothing at all about
assembly or other non-C units), whenever `runClosure` closes over `rs`, every
store in every read unit and every store in every non-C unit is in `rs`
(and every graph token must have been checked for any whole-text C++ unit
that was skipped). -/
theorem closed_run_covers_every_store_without_assembly_premise
    {read : List (List String)} {nonC : List PreprocessedNonC}
    {checked graph rs : List String}
    (hgraph_checked : ∀ t ∈ graph, t ∈ checked)
    (hr : ∀ u ∈ nonC, WholeTextCxxReaches u graph)
    (h : runClosure (read.map (fun s => some (Closure.closed s)) ++
      nonC.map (fun u => unitReading u checked graph)) = .closed rs) :
    (∀ s ∈ read, ∀ x ∈ s, x ∈ rs) ∧ (∀ u ∈ nonC, ∀ x ∈ u.stores, x ∈ rs) := by
  have hx := QCore.OpCallbacks.the_run_set_is_exactly_the_read_sets h
  have hnone := QCore.MemberNonCUnits.a_closed_run_read_every_unit h
  have hallCxx := closed_run_contains_no_assembly_unit h
  constructor
  · intro s hs x hxs
    exact (hx x).mpr ⟨s, List.mem_append.mpr (Or.inl (List.mem_map.mpr ⟨s, hs, rfl⟩)), hxs⟩
  · intro u hu x hxs
    have hcxx : u.kind = .wholeTextCxx := hallCxx u hu
    have hne : u.stores ≠ [] := by
      intro hemp
      rw [hemp] at hxs
      cases hxs
    obtain ⟨t, htg, htn⟩ := hr u hu hcxx hne
    have htc : t ∈ checked := hgraph_checked t htg
    have hany : checked.any u.names = true :=
      List.any_eq_true.mpr ⟨t, htc, htn⟩
    have ho : opens (.whole u.names) checked graph = true :=
      QCore.MemberNonCUnits.a_named_graph_token_keeps_the_member_open htg htc htn
    have hmem : none ∈ read.map (fun s => some (Closure.closed s)) ++
        nonC.map (fun u => unitReading u checked graph) := by
      apply List.mem_append.mpr
      right
      refine List.mem_map.mpr ⟨u, hu, ?_⟩
      simp [unitReading, hcxx, isWholeTextCxx, hany, nonCAction, reading, ho]
    exact absurd hmem hnone

/-- Decision table matching `member_prepass::non_c_prepass_action`. -/
def actionVectors : List (Bool × Bool × NonCAction) := [
  (false, false, .unreadOpenAll),
  (false, true,  .unreadOpenAll),
  (true,  false, .skip),
  (true,  true,  .unreadScoped)
]

theorem action_decision_table_holds :
    actionVectors.all (fun (w, n, expected) => nonCAction w n == expected) = true := by
  decide

end QCore.MemberPrepassAssemblyUnits

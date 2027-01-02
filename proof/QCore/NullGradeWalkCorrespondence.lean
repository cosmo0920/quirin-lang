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

import QCore.NullDeref
import QCore.NullDerefGrade

/-!
# Soundness correspondence between the walk's `First` abstraction and §L07 `Usage` (card `NULL-GRADE-WALK-CORRESPONDENCE`)

`QCore.NullDerefGrade` proves on the abstract path model that `First` matches
the §L07 `Usage` reading of `quant null-deref #B;`. This module formalizes the
boundary correspondence for the five `First` sites in
`crates/qcore-c-gateway/src/null_deref/walk.rs`:

1. `walkCheck` (`check` dereference mark: `f.dereference()` + `after_dereference`)
2. `walkRefine` (`refine` NULL-test mark: `f.test()` + `core::refine`)
3. `walkWiden` (`widen_all`: inserts `First::Other` and widens nullness to `Maybe`)
4. `walkJoin` (`State::join`: unions `First` sets and joins `Nullness`)
5. `walkExit` (`exit`: extends the exit `First` set on live paths)

Key boundary theorems:
* Every concrete `Usage` dereference without a dominating check is reflected as
  `First.dereferenced` (with `requiresIdentity = true`) and yields a non-`Safe`
  verdict on `Null`/`Maybe` pointers.
* Branch join of `NonNull` with `Null` or `Maybe` stays `Maybe`, so a following
  dereference stays non-`Safe`.
* A dereference of `Null`/`Maybe` before a later NULL check stays non-`Safe`
  (sequencing monotonicity).
* A dominating NULL check before a dereference certifies `Safe` (positive control).
* `walkJoin`, `walkExit`, and `walkSeq` are monotone: they never turn a non-`Safe`
  verdict into `Safe` and never upgrade a non-inferred `First` set into `inferred`.
-/

namespace QCore.NullGradeWalkCorrespondence

open QCore.NullDeref
  (Event Nullness Outcome Proof Source First Verdict
   check discharged afterDereference refine verdict inferred firstIsDeref)
open QCore.NullDerefGrade
  (requiresIdentity pathGrade bodyGrade firstOf firstGrade exitGrade
   pathGrade_lower_pos_iff firstOf_dereferenced_iff firstGrade_requires_iff
   relevant_accepts_body_iff_inferred bodyGrade_none_iff bodyGrade_valid
   bodyGrade_lower_pos_iff relevant_accepts_iff inferred_iff)

/-! ## Abstract walk state matching `crates/qcore-c-gateway/src/null_deref/walk.rs` -/

/-- The walk's per-formal state at a program point. -/
structure WalkState where
  null : Nullness
  firsts : List First
  outcomes : List Outcome
  live : Bool
  deriving DecidableEq, Repr

/-- Walk actions that touch `Nullness`, `First`, or `outcomes`. -/
inductive WalkAction where
  | check (site : Nat) (definite : Bool)
  | refine (nonNullArm : Bool)
  | widen
  deriving DecidableEq, Repr

/-- Site 1 (`walk.rs` `check`): record the dereference check, map `First.deref`
over `firsts`, and advance `null` via `afterDereference`. -/
def walkCheck (s : WalkState) (site : Nat) (definite : Bool) : WalkState :=
  let outcome := if s.live then check s.null definite else .excluded
  let firsts' := if s.live then s.firsts.map First.deref else s.firsts
  let null' := if s.live then afterDereference s.null site else s.null
  { null := null', firsts := firsts', outcomes := s.outcomes ++ [outcome], live := s.live }

/-- Site 2 (`walk.rs` `refine`): map `First.test` over `firsts` on a live arm
and refine `null` via `NullDeref.refine`. -/
def walkRefine (s : WalkState) (nonNullArm : Bool) : WalkState :=
  if !s.live then
    s
  else
    let firsts' := s.firsts.map First.test
    match refine s.null nonNullArm with
    | some null' => { s with null := null', firsts := firsts' }
    | none => { s with firsts := firsts', live := false }

/-- Site 3 (`walk.rs` `widen_all`): widen `null` to `Maybe([.other])` and
insert `First.other` into `firsts`. -/
def walkWiden (s : WalkState) : WalkState :=
  { s with
    null := .maybe [.other],
    firsts := .other :: s.firsts }

/-- Site 4 (`walk.rs` `State::join`): join two reaching states, preserving all
recorded outcomes, joining `Nullness`, and unioning `First` sets. -/
def walkJoin (a b : WalkState) : WalkState :=
  let outcomes := a.outcomes ++ b.outcomes
  if !a.live then
    { b with outcomes := outcomes }
  else if !b.live then
    { a with outcomes := outcomes }
  else
    { null := QCore.NullDeref.join a.null b.null,
      firsts := a.firsts ++ b.firsts,
      outcomes := outcomes,
      live := true }

/-- Site 5 (`walk.rs` `exit`): collect `state.firsts` into `exits` when live. -/
def walkExit (exits : List First) (s : WalkState) : List First :=
  if s.live then exits ++ s.firsts else exits

/-- Sequential execution of walk actions. -/
def walkStep (s : WalkState) : WalkAction → WalkState
  | .check site definite => walkCheck s site definite
  | .refine nonNullArm => walkRefine s nonNullArm
  | .widen => walkWiden s

def walkSeq (s : WalkState) (acts : List WalkAction) : WalkState :=
  acts.foldl walkStep s

/-! ## Verdict monotonicity -/

/-- If a list of outcomes contains any non-discharged outcome, `verdict` is never `Safe`. -/
theorem non_discharged_member_implies_non_safe (os : List Outcome) (r : Bool)
    (o : Outcome) (ho : o ∈ os) (hnd : discharged o = false) :
    verdict os r ≠ .safe := by
  intro hsafe
  have hdis := (QCore.NullDeref.a_safe_function_discharged_every_check os r hsafe).2 o ho
  rw [hnd] at hdis
  cases hdis

/-- Appending outcomes preserves non-`Safe` on the left. -/
theorem verdict_append_left_non_safe (os1 os2 : List Outcome) (r : Bool)
    (h : verdict os1 false ≠ .safe) :
    verdict (os1 ++ os2) r ≠ .safe := by
  intro hsafe
  have hall := (QCore.NullDeref.a_safe_function_discharged_every_check (os1 ++ os2) r hsafe).2
  apply h
  unfold verdict
  have h1 : os1.any (· == .violation true) = false := by
    cases hEq : os1.any (· == .violation true) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_left os2 ho)
        have : o = .violation true := beq_iff_eq.mp hvo
        subst this
        simp [discharged] at hdis
  have h2 : os1.any (fun o => o == .candidate || o == .violation false) = false := by
    cases hEq : os1.any (fun o => o == .candidate || o == .violation false) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_left os2 ho)
        cases o <;> simp [discharged] at hvo hdis
  have h3 : os1.any (· == .held) = false := by
    cases hEq : os1.any (· == .held) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_left os2 ho)
        have : o = .held := beq_iff_eq.mp hvo
        subst this
        simp [discharged] at hdis
  simp [h1, h2, h3]

/-- Appending outcomes preserves non-`Safe` on the right. -/
theorem verdict_append_right_non_safe (os1 os2 : List Outcome) (r : Bool)
    (h : verdict os2 false ≠ .safe) :
    verdict (os1 ++ os2) r ≠ .safe := by
  intro hsafe
  have hall := (QCore.NullDeref.a_safe_function_discharged_every_check (os1 ++ os2) r hsafe).2
  apply h
  unfold verdict
  have h1 : os2.any (· == .violation true) = false := by
    cases hEq : os2.any (· == .violation true) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_right os1 ho)
        have : o = .violation true := beq_iff_eq.mp hvo
        subst this
        simp [discharged] at hdis
  have h2 : os2.any (fun o => o == .candidate || o == .violation false) = false := by
    cases hEq : os2.any (fun o => o == .candidate || o == .violation false) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_right os1 ho)
        cases o <;> simp [discharged] at hvo hdis
  have h3 : os2.any (· == .held) = false := by
    cases hEq : os2.any (· == .held) with
    | false => rfl
    | true =>
        obtain ⟨o, ho, hvo⟩ := List.any_eq_true.mp hEq
        have hdis := hall o (List.mem_append_right os1 ho)
        have : o = .held := beq_iff_eq.mp hvo
        subst this
        simp [discharged] at hdis
  simp [h1, h2, h3]

/-! ## Correspondence between concrete `Usage` dereferences, `First`, and non-`Safe` -/

/-- **Every concrete `Usage` dereference without a dominating check is reflected
in `First` and in §L07 `Usage`.** On any path with `firstIsDeref evs = true`,
its §L07 `pathGrade` demands an existing identity (`1 ≤ lower`), its `First`
abstraction is `.dereferenced` (with `firstGrade = Usage.one`), and checking a
`Null` or `Maybe` pointer produces a non-`Safe` verdict. -/
theorem concrete_deref_reflected_in_first_and_usage (evs : List Event)
    (hfirst : firstIsDeref evs = true)
    (s : WalkState) (hlive : s.live = true)
    (hnull : ∀ ps, s.null ≠ .nonNull ps) (site : Nat) (definite : Bool) (r : Bool) :
    1 ≤ (pathGrade evs).lower ∧
      firstOf evs = .dereferenced ∧
      requiresIdentity (firstGrade (firstOf evs)) = true ∧
      verdict (walkCheck s site definite).outcomes r ≠ .safe := by
  have hpos : 1 ≤ (pathGrade evs).lower := (pathGrade_lower_pos_iff evs).mpr hfirst
  have hfo : firstOf evs = .dereferenced := (firstOf_dereferenced_iff evs).mpr hfirst
  refine ⟨hpos, hfo, ?_, ?_⟩
  · rw [hfo]; rfl
  · have hnd : discharged (check s.null definite) = false := by
      cases hn : s.null with
      | nonNull ps => exact absurd hn (hnull ps)
      | null => rfl
      | maybe srcs => rfl
    have hmem : check s.null definite ∈ (walkCheck s site definite).outcomes := by
      simp [walkCheck, hlive]
    exact non_discharged_member_implies_non_safe _ r _ hmem hnd

theorem exitGrade_none_iff : ∀ fs : List First, exitGrade fs = none ↔ fs = []
  | [] => by simp [exitGrade]
  | _ :: fs => by
      simp only [exitGrade]
      cases exitGrade fs <;> simp

/-- **Exit-grade correspondence**: for any non-empty list of paths, `exitGrade`
of the walk's `First` list requires an identity iff `bodyGrade` does, and iff
`inferred` holds. -/
theorem exitGrade_lower_pos_iff : ∀ (fs : List First) (g : Usage),
    exitGrade fs = some g → (1 ≤ g.lower ↔ ∀ f ∈ fs, f = .dereferenced)
  | [], _, h => by simp [exitGrade] at h
  | f :: fs, g, h => by
      simp only [exitGrade] at h
      cases hfs : exitGrade fs with
      | none =>
          rw [hfs] at h; cases h
          have hempty : fs = [] := (exitGrade_none_iff fs).mp hfs
          subst hempty
          cases f <;> simp [firstGrade, Usage.one, Usage.zero]
      | some g' =>
          rw [hfs] at h; cases h
          rw [QCore.NullDerefGrade.join_lower, Nat.le_min, exitGrade_lower_pos_iff fs g' hfs]
          cases f <;> simp [firstGrade, Usage.one, Usage.zero]

theorem firstSet_usage_correspondence (paths : List (List Event)) (hne : paths ≠ []) :
    ∃ gb gf, bodyGrade paths = some gb ∧
      exitGrade (paths.map firstOf) = some gf ∧
      requiresIdentity gf = requiresIdentity gb ∧
      (requiresIdentity gf = true ↔ inferred (paths.map firstOf) = true) := by
  cases hgb : bodyGrade paths with
  | none => exact absurd ((bodyGrade_none_iff paths).mp hgb) hne
  | some gb =>
      cases hgf : exitGrade (paths.map firstOf) with
      | none =>
          have hm : paths.map firstOf = [] := (exitGrade_none_iff _).mp hgf
          exact absurd (List.map_eq_nil_iff.mp hm) hne
      | some gf =>
          refine ⟨gb, gf, rfl, rfl, ?_, ?_⟩
          · apply Bool.eq_iff_iff.mpr
            rw [QCore.NullDerefGrade.requiresIdentity_iff,
              QCore.NullDerefGrade.requiresIdentity_iff,
              exitGrade_lower_pos_iff _ gf hgf,
              bodyGrade_lower_pos_iff paths gb hgb]
            constructor
            · intro h p hp
              exact (firstOf_dereferenced_iff p).mp (h _ (List.mem_map_of_mem hp))
            · intro h f hf
              obtain ⟨p, hp, rfl⟩ := List.mem_map.mp hf
              exact (firstOf_dereferenced_iff p).mpr (h p hp)
          · rw [QCore.NullDerefGrade.requiresIdentity_iff,
              exitGrade_lower_pos_iff _ gf hgf, inferred_iff]
            have hmne : paths.map firstOf ≠ [] := by simpa using hne
            exact ⟨fun h => ⟨hmne, h⟩, fun h => h.2⟩

/-! ## Walk site soundness properties -/

/-- Site 1 (`walkCheck`): a dereference never upgrades `First.other` to
`First.dereferenced`, so a formal already tested/widened stays non-inferred. -/
theorem walkCheck_preserves_other (s : WalkState) (site : Nat) (definite : Bool)
    (hlive : s.live = true) (hother : First.other ∈ s.firsts) :
    First.other ∈ (walkCheck s site definite).firsts ∧
      inferred (walkCheck s site definite).firsts = false := by
  have hmem : First.other ∈ (walkCheck s site definite).firsts := by
    simp only [walkCheck, hlive, ↓reduceIte]
    exact List.mem_map.mpr ⟨.other, hother, rfl⟩
  refine ⟨hmem, ?_⟩
  cases hi : inferred (walkCheck s site definite).firsts with
  | false => rfl
  | true =>
      have hall := (inferred_iff _).mp hi
      have := hall.2 .other hmem
      cases this

/-- Site 2 (`walkRefine`): a later NULL test never erases an earlier
`First.dereferenced`. -/
theorem walkRefine_preserves_dereferenced (s : WalkState) (arm : Bool)
    (hlive : s.live = true) (hderef : First.dereferenced ∈ s.firsts) :
    First.dereferenced ∈ (walkRefine s arm).firsts := by
  simp only [walkRefine, hlive, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  cases refine s.null arm with
  | some _ => exact List.mem_map.mpr ⟨.dereferenced, hderef, rfl⟩
  | none => exact List.mem_map.mpr ⟨.dereferenced, hderef, rfl⟩

/-- Site 3 (`walkWiden`): widening inserts `First.other`, forcing `inferred = false`
and `exitGrade` lower bound `0`, and any subsequent dereference stays non-`Safe`. -/
theorem walkWiden_fail_closed (s : WalkState) (site : Nat) (definite : Bool)
    (hlive : s.live = true) (r : Bool) :
    inferred (walkWiden s).firsts = false ∧
      (∀ g, exitGrade (walkWiden s).firsts = some g → g.lower = 0) ∧
      verdict (walkCheck (walkWiden s) site definite).outcomes r ≠ .safe := by
  have hmem : First.other ∈ (walkWiden s).firsts := by simp [walkWiden]
  have hni : inferred (walkWiden s).firsts = false := by
    cases hi : inferred (walkWiden s).firsts with
    | false => rfl
    | true =>
        have := ((inferred_iff _).mp hi).2 .other hmem
        cases this
  refine ⟨hni, ?_, ?_⟩
  · intro g hg
    have hlt : ¬ 1 ≤ g.lower := by
      intro hle
      have := (exitGrade_lower_pos_iff _ g hg).mp hle .other hmem
      cases this
    omega
  · have hnd : discharged (check (walkWiden s).null definite) = false := rfl
    have hcmem : check (walkWiden s).null definite ∈
        (walkCheck (walkWiden s) site definite).outcomes := by
      simp [walkCheck, walkWiden, hlive]
    exact non_discharged_member_implies_non_safe _ r _ hcmem hnd

/-! ## Join and sequencing monotonicity -/

/-- Site 4 (`walkJoin`): joining two states preserves any non-`Safe` verdict
from either branch. -/
theorem walkJoin_preserves_non_safe_left (a b : WalkState) (r : Bool)
    (h : verdict a.outcomes false ≠ .safe) :
    verdict (walkJoin a b).outcomes r ≠ .safe := by
  unfold walkJoin
  split
  · exact verdict_append_left_non_safe a.outcomes b.outcomes r h
  · split
    · exact verdict_append_left_non_safe a.outcomes b.outcomes r h
    · exact verdict_append_left_non_safe a.outcomes b.outcomes r h

theorem walkJoin_preserves_non_safe_right (a b : WalkState) (r : Bool)
    (h : verdict b.outcomes false ≠ .safe) :
    verdict (walkJoin a b).outcomes r ≠ .safe := by
  unfold walkJoin
  split
  · exact verdict_append_right_non_safe a.outcomes b.outcomes r h
  · split
    · exact verdict_append_right_non_safe a.outcomes b.outcomes r h
    · exact verdict_append_right_non_safe a.outcomes b.outcomes r h

/-- **Negative control (branch join)**: joining a `NonNull` branch with a `Null`
or `Maybe` branch produces `Maybe` (never `NonNull`), so a subsequent dereference
stays non-`Safe`. -/
theorem walkJoin_nonnull_with_null_or_maybe_deref_non_safe
    (a b : WalkState) (ha : a.live = true) (hb : b.live = true)
    (ps : List Proof) (hann : a.null = .nonNull ps)
    (hbn : ∀ qs, b.null ≠ .nonNull qs)
    (site : Nat) (definite : Bool) (r : Bool) :
    (∃ srcs, (walkJoin a b).null = .maybe srcs) ∧
      verdict (walkCheck (walkJoin a b) site definite).outcomes r ≠ .safe := by
  have hjlive : (walkJoin a b).live = true := by simp [walkJoin, ha, hb]
  have hmaybe : ∃ srcs, (walkJoin a b).null = .maybe srcs := by
    simp only [walkJoin, ha, hb, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hann]
    cases hbn' : b.null with
    | nonNull qs => exact absurd hbn' (hbn qs)
    | null => exact ⟨[.nullLiteral], rfl⟩
    | maybe srcs => exact ⟨srcs, rfl⟩
  obtain ⟨srcs, hsrcs⟩ := hmaybe
  refine ⟨⟨srcs, hsrcs⟩, ?_⟩
  have hcmem : Outcome.candidate ∈ (walkCheck (walkJoin a b) site definite).outcomes := by
    simp [walkCheck, hjlive, hsrcs, check]
  exact non_discharged_member_implies_non_safe _ r .candidate hcmem rfl

private theorem walkCheck_outcomes (s : WalkState) (site : Nat) (definite : Bool) :
    (walkCheck s site definite).outcomes =
      s.outcomes ++ [if s.live then check s.null definite else .excluded] := rfl

private theorem walkRefine_outcomes (s : WalkState) (arm : Bool) :
    (walkRefine s arm).outcomes = s.outcomes := by
  unfold walkRefine
  split
  · rfl
  · cases refine s.null arm <;> rfl

/-- **Negative control (dereference before a later NULL check)**: a dereference
of a `Null` or `Maybe` pointer followed by a later `walkRefine` (and any further
checks) stays non-`Safe`. -/
theorem deref_before_later_null_check_stays_non_safe
    (s : WalkState) (hlive : s.live = true)
    (hnull : ∀ ps, s.null ≠ .nonNull ps)
    (site1 site2 : Nat) (definite : Bool) (arm : Bool) (r : Bool) :
    verdict (walkRefine (walkCheck s site1 definite) arm).outcomes r ≠ .safe ∧
      verdict (walkCheck (walkRefine (walkCheck s site1 definite) arm) site2 false).outcomes r ≠ .safe := by
  have hnd : discharged (check s.null definite) = false := by
    cases hn : s.null with
    | nonNull ps => exact absurd hn (hnull ps)
    | null => rfl
    | maybe _ => rfl
  have h1 : verdict (walkCheck s site1 definite).outcomes false ≠ .safe := by
    have hmem : check s.null definite ∈ (walkCheck s site1 definite).outcomes := by
      simp [walkCheck, hlive]
    exact non_discharged_member_implies_non_safe _ false _ hmem hnd
  refine ⟨?_, ?_⟩
  · rw [walkRefine_outcomes]
    have h' := verdict_append_left_non_safe (walkCheck s site1 definite).outcomes [] r h1
    simpa using h'
  · rw [walkCheck_outcomes, walkRefine_outcomes]
    exact verdict_append_left_non_safe _ _ r h1

/-- **Positive control (dominating NULL check before dereference)**: refining a
`Maybe` pointer on its non-null arm produces `NonNull`, so a subsequent
dereference is `proved` (`discharged = true`) and yields `Safe` when no prior
non-discharged check or function reason exists. -/
theorem dominating_null_check_before_deref_certifies_safe
    (srcs : List Source) (fs : List First) (site : Nat) (definite : Bool) :
    let s0 : WalkState := { null := .maybe srcs, firsts := fs, outcomes := [], live := true }
    let s1 := walkRefine s0 true
    let s2 := walkCheck s1 site definite
    s1.live = true ∧ s1.null = .nonNull [.tested] ∧ verdict s2.outcomes false = .safe := by
  simp [walkRefine, walkCheck, refine, check, verdict, QCore.NullDeref.hasMoved]

/-- Site 4 (`walkJoin`): `First` join monotonicity preserves non-inferred status
on live branches. -/
theorem walkJoin_preserves_non_inferred_left (a b : WalkState)
    (ha : a.live = true) (hb : b.live = true)
    (hane : a.firsts ≠ []) (hbne : b.firsts ≠ [])
    (hni : inferred a.firsts = false) :
    inferred (walkJoin a b).firsts = false := by
  simp only [walkJoin, ha, hb, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  rw [QCore.NullDerefGrade.inferred_append a.firsts b.firsts hane hbne, hni]
  rfl

theorem walkJoin_preserves_non_inferred_right (a b : WalkState)
    (ha : a.live = true) (hb : b.live = true)
    (hane : a.firsts ≠ []) (hbne : b.firsts ≠ [])
    (hni : inferred b.firsts = false) :
    inferred (walkJoin a b).firsts = false := by
  simp only [walkJoin, ha, hb, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  rw [QCore.NullDerefGrade.inferred_append a.firsts b.firsts hane hbne, hni]
  simp

/-- Site 5 (`walkExit`): collecting exits is monotone; once a non-inferred exit
is recorded, no later exit can restore `inferred = true`. -/
theorem walkExit_preserves_non_inferred (exits : List First) (s : WalkState)
    (hne : exits ≠ []) (hni : inferred exits = false) :
    inferred (walkExit exits s) = false := by
  unfold walkExit
  split
  · cases hs : s.firsts with
    | nil => simpa using hni
    | cons x xs =>
        rw [QCore.NullDerefGrade.inferred_append exits (x :: xs) hne (by simp), hni]
        rfl
  · exact hni

/-- **Sequencing monotonicity**: once a walk state has a non-`Safe` verdict,
every single `walkStep` preserves non-`Safe`. -/
theorem walkStep_preserves_non_safe (s : WalkState) (act : WalkAction) (r : Bool)
    (h : verdict s.outcomes false ≠ .safe) :
    verdict (walkStep s act).outcomes r ≠ .safe := by
  cases act with
  | check site definite =>
      unfold walkStep walkCheck
      exact verdict_append_left_non_safe s.outcomes _ r h
  | refine arm =>
      show verdict (walkRefine s arm).outcomes r ≠ .safe
      rw [walkRefine_outcomes]
      have := verdict_append_left_non_safe s.outcomes [] r h
      simpa using this
  | widen =>
      unfold walkStep walkWiden
      have := verdict_append_left_non_safe s.outcomes [] r h
      simpa using this

/-- **Sequencing monotonicity over arbitrary action sequences**: `walkSeq`
never turns a non-`Safe` verdict into `Safe`. -/
theorem walkSeq_preserves_non_safe : ∀ (acts : List WalkAction) (s : WalkState) (r : Bool),
    verdict s.outcomes false ≠ .safe → verdict (walkSeq s acts).outcomes r ≠ .safe
  | [], s, r, h => by
      have := verdict_append_left_non_safe s.outcomes [] r h
      simpa [walkSeq] using this
  | act :: rest, s, r, h => by
      simp only [walkSeq, List.foldl]
      exact walkSeq_preserves_non_safe rest (walkStep s act) r
        (walkStep_preserves_non_safe s act false h)

end QCore.NullGradeWalkCorrespondence

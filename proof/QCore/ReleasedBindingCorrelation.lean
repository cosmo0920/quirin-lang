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
# Binding-status correlation for `RELEASED` sites across null-cleared joins

When a pointer `p` is conditionally released and then cleared to `NULL`
(`if (cond) { release(p); p = NULL; }`), the pointwise join of pointer targets
and resource status flags produces `p -> {site}, may_be_null = true` alongside
`resources[site] = LIVE | RELEASED`. Without correlating `p` with `site`'s
`RELEASED` bit, refining `p != NULL` on a subsequent guard (`if (p)` or
`if (key_matches && p)`) leaves `RELEASED` set on `resources[site]`, causing a
false `DoubleRelease`.

This module models the per-`(var, site)` correlation `boundWhileReleased`:
whether any reaching path binds `var` to `site` while `site` is `RELEASED`.

* **Soundness (`reachable_released_is_preserved`):** whenever any reaching path
  binds `var` to `site` while `site` is `RELEASED`, the non-null refinement of
  `var` never strips `RELEASED` from `site`.
* **Precision (`cleared_after_release_strips_released`):** when `site` is
  `LIVE` while bound on one path and `RELEASED` only after `var` is cleared on
  another (non-summary generation), the non-null refinement strips `RELEASED`.
* **Summary-generation safety (`summary_never_strips_released`):** a summary
  generation (`siteIsSummary = true`) never strips `RELEASED`.
* **Exhaustive decision table (`refine_vectors_hold`):** all 16 boolean rows
  match Rust's `legacy_released_binding::REFINE_VECTORS`.

Card LOOP-NULL-STORE-AFTER-RELEASE and card LOOP-NULL-STORE-ESCAPE extend the
module to a release or consumption (escape) through `var` itself
(`legacy_released_binding::release_status`). A release or consumption whose
contract accepts null is a no-op on a path where `var` is null, so a path
double-releases or double-consumes exactly when it binds `var` to `site` while
`site` already carries that action's terminal bit (`RELEASED` for a release,
`ESCAPED` for a consumption; `concreteDoubleRelease`). The action reads the
joined status with its terminal bit stripped under the non-null edge's own
premises, and only for a null-accepting contract through a binding that may be
null (`releaseStrips`).

* **Soundness (`release_accuses_every_reachable_double_release`):** whenever
  some reaching path double-releases or double-consumes, the abstract action
  accuses, whatever the contract, action and nullness.
* **No accusation without a witness (`release_accusation_has_a_witness_path`,
  `escape_accusation_has_a_witness_path`):** for a null-accepting release or
  consumption through a maybe-null binding of a non-summary site that some path
  holds live, an accusation implies a path that binds `var` to `site` while it
  already carries that terminal bit.
* **The loop back edge (`back_edge_null_store_is_not_accused`,
  `back_edge_null_store_escape_is_not_accused`):** the entry path holding
  `site` live and the back-edge path that released or consumed it and stored
  null join to a state the next iteration's null-accepting action does not
  accuse; without the store (`back_edge_without_store_is_accused`,
  `back_edge_escape_without_store_is_accused`) it does.
* **Fail-closed (`non_nullable_release_keeps_released`,
  `non_nullable_escape_keeps_escaped`, `non_null_binding_keeps_released`,
  `summary_release_keeps_released`):** each excluded case reads the status
  whole.
* **Decision table (`release_vectors_hold`):** all 16 rows match Rust's
  `legacy_released_binding::RELEASE_VECTORS`.
-/

namespace QCore.ReleasedBindingCorrelation

/-- One reaching path's concrete relation between a tested variable `var` and a
single resource site `site`. -/
structure PathFact where
  /-- Whether `var` points to `site` on this path (false after `var = NULL`). -/
  bound : Bool
  /-- Whether `site` carries `RELEASED` on this path. -/
  released : Bool
  /-- Whether `site` carries any non-`RELEASED` status bit (e.g. `LIVE`). -/
  otherStatus : Bool
  deriving DecidableEq, Repr

/-- Abstract joined state for `(var, site)` across all reaching paths. -/
structure Abs where
  hasReleased : Bool
  hasOther : Bool
  boundWhileReleased : Bool
  deriving DecidableEq, Repr

/-- Abstraction of a single reaching path. -/
def ofPath (p : PathFact) : Abs :=
  ⟨p.released, p.otherStatus, p.bound && p.released⟩

/-- Empty (bottom) abstract state before joining any path. -/
def bot : Abs :=
  ⟨false, false, false⟩

/-- Pointwise join of two abstract states (pure disjunction / set union). -/
def join (a b : Abs) : Abs :=
  ⟨a.hasReleased || b.hasReleased,
   a.hasOther || b.hasOther,
   a.boundWhileReleased || b.boundWhileReleased⟩

/-- Join of a list of reaching paths. -/
def joinPaths (paths : List PathFact) : Abs :=
  paths.foldl (fun acc p => join acc (ofPath p)) bot

/-- Decision predicate mirroring Rust `legacy_released_binding::strips_released`. -/
def stripsReleased (siteIsSummary hasReleased hasOther boundWhileReleased : Bool) : Bool :=
  !siteIsSummary && !boundWhileReleased && hasReleased && hasOther

/-- Whether `RELEASED` remains on `resources[site]` after taking the non-null
edge of `var -> {site}`. -/
def refinedReleased (siteIsSummary : Bool) (st : Abs) : Bool :=
  st.hasReleased && !stripsReleased siteIsSummary st.hasReleased st.hasOther st.boundWhileReleased

private theorem join_hasReleased_left (a b : Abs) (h : a.hasReleased = true) :
    (join a b).hasReleased = true := by
  simp [join, h]

private theorem join_boundWhileReleased_left (a b : Abs) (h : a.boundWhileReleased = true) :
    (join a b).boundWhileReleased = true := by
  simp [join, h]

private theorem foldl_preserves_released_and_bound
    (paths : List PathFact) (acc : Abs)
    (hr : acc.hasReleased = true) (hb : acc.boundWhileReleased = true) :
    (paths.foldl (fun a p => join a (ofPath p)) acc).hasReleased = true ∧
    (paths.foldl (fun a p => join a (ofPath p)) acc).boundWhileReleased = true := by
  induction paths generalizing acc with
  | nil => exact ⟨hr, hb⟩
  | cons p rest ih =>
      simp only [List.foldl]
      exact ih (join acc (ofPath p))
        (join_hasReleased_left acc (ofPath p) hr)
        (join_boundWhileReleased_left acc (ofPath p) hb)

private theorem foldl_records_bound_released
    (paths : List PathFact) (acc : Abs) (target : PathFact)
    (hmem : target ∈ paths) (hb : target.bound = true) (hr : target.released = true) :
    (paths.foldl (fun a p => join a (ofPath p)) acc).hasReleased = true ∧
    (paths.foldl (fun a p => join a (ofPath p)) acc).boundWhileReleased = true := by
  induction paths generalizing acc with
  | nil => cases hmem
  | cons p rest ih =>
      simp only [List.foldl]
      rcases List.mem_cons.mp hmem with rfl | hrest
      · apply foldl_preserves_released_and_bound
        · simp [join, ofPath, hr]
        · simp [join, ofPath, hb, hr]
      · exact ih (join acc (ofPath p)) hrest

/-- **Soundness:** if any reaching path binds `var` to `site` while `site` is
`RELEASED` (omitted `p = NULL`, partial clear, or un-cleared alias `q`), then
non-null refinement of `var` preserves `RELEASED` on `site`. -/
theorem reachable_released_is_preserved
    (paths : List PathFact) (target : PathFact) (siteIsSummary : Bool)
    (hmem : target ∈ paths) (hb : target.bound = true) (hr : target.released = true) :
    refinedReleased siteIsSummary (joinPaths paths) = true := by
  have h := foldl_records_bound_released paths bot target hmem hb hr
  unfold refinedReleased stripsReleased joinPaths
  simp [h.1, h.2]

/-- **Precision:** when one path has `var` bound to a live `site` and another
path released `site` and cleared `var = NULL`, non-null refinement of `var`
strips `RELEASED` (for a non-summary generation). -/
theorem cleared_after_release_strips_released :
    refinedReleased false
      (joinPaths [⟨true, false, true⟩, ⟨false, true, false⟩]) = false := by
  decide

/-- **Summary-generation safety:** a summary generation never strips
`RELEASED`, regardless of `boundWhileReleased`. -/
theorem summary_never_strips_released (st : Abs) :
    refinedReleased true st = st.hasReleased := by
  cases st with
  | mk hr ho hb =>
      cases hr <;> cases ho <;> cases hb <;> rfl

/-- Exhaustive 16-row decision table shared with Rust
`legacy_released_binding::REFINE_VECTORS`. -/
def refineVectors : List (Bool × Bool × Bool × Bool × Bool) :=
  [ (false, false, false, false, false),
    (false, false, false, true,  false),
    (false, false, true,  false, false),
    (false, false, true,  true,  false),
    (false, true,  false, false, false),
    (false, true,  false, true,  false),
    (false, true,  true,  false, true),
    (false, true,  true,  true,  false),
    (true,  false, false, false, false),
    (true,  false, false, true,  false),
    (true,  false, true,  false, false),
    (true,  false, true,  true,  false),
    (true,  true,  false, false, false),
    (true,  true,  false, true,  false),
    (true,  true,  true,  false, false),
    (true,  true,  true,  true,  false) ]

def refineVectorsAgree : Bool :=
  refineVectors.all fun (s, hr, ho, hb, expected) =>
    stripsReleased s hr ho hb == expected

theorem refine_vectors_hold : refineVectorsAgree = true := by
  decide

/-! ## Release and consumption through the stored name (cards LOOP-NULL-STORE-AFTER-RELEASE and LOOP-NULL-STORE-ESCAPE) -/

/-- Decision predicate mirroring Rust `legacy_released_binding::release_strips`:
the action (release or escape/consumption) is under a contract that accepts
null, through a binding that may be null, and the non-null refinement would
strip the action's terminal bit (`RELEASED` or `ESCAPED`). -/
def releaseStrips (nullable _escape mayBeNull refineStrips : Bool) : Bool :=
  nullable && mayBeNull && refineStrips

/-- Whether the release through `var` accuses a double release of `site`:
the status it reads (after `releaseStrips`) still carries `RELEASED`. -/
def releaseAccuses (nullable escape mayBeNull siteIsSummary : Bool) (st : Abs) : Bool :=
  st.hasReleased &&
    !releaseStrips nullable escape mayBeNull
      (stripsReleased siteIsSummary st.hasReleased st.hasOther st.boundWhileReleased)

/-- The concrete event: some reaching path releases `site` through `var` while
`var` is bound to it and it is already `RELEASED`. A path where `var` is not
bound to `site` (null after the store) releases nothing under a null-accepting
contract. -/
def concreteDoubleRelease (paths : List PathFact) : Bool :=
  paths.any fun p => p.bound && p.released

private theorem foldl_bound_false_of_none
    (paths : List PathFact) (acc : Abs)
    (hacc : acc.boundWhileReleased = false)
    (hnone : ∀ p ∈ paths, (p.bound && p.released) = false) :
    (paths.foldl (fun a p => join a (ofPath p)) acc).boundWhileReleased = false := by
  induction paths generalizing acc with
  | nil => exact hacc
  | cons p rest ih =>
      simp only [List.foldl]
      apply ih
      · have hp := hnone p (List.mem_cons_self ..)
        simp [join, ofPath, hacc, hp]
      · intro q hq
        exact hnone q (List.mem_cons_of_mem _ hq)

/-- **Soundness:** a reaching path that double-releases is always accused,
whatever the contract's nullability, the action and the binding's nullness. -/
theorem release_accuses_every_reachable_double_release
    (paths : List PathFact) (nullable escape mayBeNull siteIsSummary : Bool)
    (h : concreteDoubleRelease paths = true) :
    releaseAccuses nullable escape mayBeNull siteIsSummary (joinPaths paths) = true := by
  unfold concreteDoubleRelease at h
  obtain ⟨target, hmem, hboth⟩ := List.any_eq_true.mp h
  have hb : target.bound = true := by
    cases hbt : target.bound <;> simp_all
  have hr : target.released = true := by
    cases hrt : target.released <;> simp_all
  have h2 := foldl_records_bound_released paths bot target hmem hb hr
  unfold releaseAccuses releaseStrips stripsReleased joinPaths
  simp [h2.1, h2.2]

/-- **No accusation without a witness:** for a null-accepting release through
a maybe-null binding of a non-summary site that some reaching path holds with
another status, an accusation names a reaching path that double-releases. -/
theorem release_accusation_has_a_witness_path
    (paths : List PathFact)
    (hother : (joinPaths paths).hasOther = true)
    (h : releaseAccuses true false true false (joinPaths paths) = true) :
    concreteDoubleRelease paths = true := by
  cases hc : concreteDoubleRelease paths with
  | true => rfl
  | false =>
      exfalso
      have hnone : ∀ p ∈ paths, (p.bound && p.released) = false := by
        intro p hp
        unfold concreteDoubleRelease at hc
        cases hpb : (p.bound && p.released) with
        | false => rfl
        | true =>
            have : paths.any (fun p => p.bound && p.released) = true :=
              List.any_eq_true.mpr ⟨p, hp, hpb⟩
            simp_all
      have hbw : (joinPaths paths).boundWhileReleased = false :=
        foldl_bound_false_of_none paths bot rfl hnone
      unfold releaseAccuses releaseStrips stripsReleased at h
      simp [hother, hbw] at h

/-- **No accusation without a witness (escape):** for a null-accepting
consumption through a maybe-null binding of a non-summary site that some
reaching path holds with another status, an accusation names a reaching path
that consumes an already-escaped site. -/
theorem escape_accusation_has_a_witness_path
    (paths : List PathFact)
    (hother : (joinPaths paths).hasOther = true)
    (h : releaseAccuses true true true false (joinPaths paths) = true) :
    concreteDoubleRelease paths = true := by
  cases hc : concreteDoubleRelease paths with
  | true => rfl
  | false =>
      exfalso
      have hnone : ∀ p ∈ paths, (p.bound && p.released) = false := by
        intro p hp
        unfold concreteDoubleRelease at hc
        cases hpb : (p.bound && p.released) with
        | false => rfl
        | true =>
            have : paths.any (fun p => p.bound && p.released) = true :=
              List.any_eq_true.mpr ⟨p, hp, hpb⟩
            simp_all
      have hbw : (joinPaths paths).boundWhileReleased = false :=
        foldl_bound_false_of_none paths bot rfl hnone
      unfold releaseAccuses releaseStrips stripsReleased at h
      simp [hother, hbw] at h

/-- **The loop back edge (release):** the entry path (`var` bound to a live
`site`) and the back-edge path (`site` released, then `var = NULL`) join to a
state the next iteration's null-accepting release does not accuse. -/
theorem back_edge_null_store_is_not_accused :
    releaseAccuses true false true false
      (joinPaths [⟨true, false, true⟩, ⟨false, true, false⟩]) = false := by
  decide

/-- **Control (release):** without the null store the back-edge path is bound
to the released site, and the release is accused. -/
theorem back_edge_without_store_is_accused :
    releaseAccuses true false true false
      (joinPaths [⟨true, false, true⟩, ⟨true, true, false⟩]) = true := by
  decide

/-- **The loop back edge (escape):** the entry path (`var` bound to a live
`site`) and the back-edge path (`site` escaped/consumed, then `var = NULL`)
join to a state the next iteration's null-accepting consumption does not
accuse. -/
theorem back_edge_null_store_escape_is_not_accused :
    releaseAccuses true true true false
      (joinPaths [⟨true, false, true⟩, ⟨false, true, false⟩]) = false := by
  decide

/-- **Control (escape):** without the null store the back-edge path is bound
to the escaped site, and the consumption is accused. -/
theorem back_edge_escape_without_store_is_accused :
    releaseAccuses true true true false
      (joinPaths [⟨true, false, true⟩, ⟨true, true, false⟩]) = true := by
  decide

/-- **Fail-closed:** a contract that refuses null reads the status whole. -/
theorem non_nullable_release_keeps_released
    (escape mayBeNull siteIsSummary : Bool) (st : Abs) :
    releaseAccuses false escape mayBeNull siteIsSummary st = st.hasReleased := by
  simp [releaseAccuses, releaseStrips]

/-- **Fail-closed (escape):** a non-nullable consumption contract reads the
status whole. -/
theorem non_nullable_escape_keeps_escaped
    (mayBeNull siteIsSummary : Bool) (st : Abs) :
    releaseAccuses false true mayBeNull siteIsSummary st = st.hasReleased := by
  simp [releaseAccuses, releaseStrips]

/-- **Fail-closed:** a binding that is never null reads the status whole. -/
theorem non_null_binding_keeps_released
    (nullable escape siteIsSummary : Bool) (st : Abs) :
    releaseAccuses nullable escape false siteIsSummary st = st.hasReleased := by
  simp [releaseAccuses, releaseStrips]

/-- **Fail-closed:** a summary generation reads the status whole. -/
theorem summary_release_keeps_released
    (nullable escape mayBeNull : Bool) (st : Abs) :
    releaseAccuses nullable escape mayBeNull true st = st.hasReleased := by
  simp [releaseAccuses, releaseStrips, stripsReleased]

/-- 16-row decision table shared with Rust
`legacy_released_binding::RELEASE_VECTORS`:
`(nullable, escape, mayBeNull, refineStrips, strips)`. -/
def releaseVectors : List (Bool × Bool × Bool × Bool × Bool) :=
  [ (false, false, false, false, false),
    (false, false, false, true,  false),
    (false, false, true,  false, false),
    (false, false, true,  true,  false),
    (false, true,  false, false, false),
    (false, true,  false, true,  false),
    (false, true,  true,  false, false),
    (false, true,  true,  true,  false),
    (true,  false, false, false, false),
    (true,  false, false, true,  false),
    (true,  false, true,  false, false),
    (true,  false, true,  true,  true),
    (true,  true,  false, false, false),
    (true,  true,  false, true,  false),
    (true,  true,  true,  false, false),
    (true,  true,  true,  true,  true) ]

def releaseVectorsAgree : Bool :=
  releaseVectors.all fun (n, e, m, r, expected) =>
    releaseStrips n e m r == expected

theorem release_vectors_hold : releaseVectorsAgree = true := by
  decide

end QCore.ReleasedBindingCorrelation

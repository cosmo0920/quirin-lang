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

end QCore.ReleasedBindingCorrelation

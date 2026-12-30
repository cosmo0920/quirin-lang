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

import QCore.RefusedTestAccusation

/-!
# Widened null-guard settlement (card CUSTODY-BREAKAGE-WIDENED-NULL-GUARD)

The abstract rule for `refused_test::candidate_targets` and
`refused_test::settle_absent_edge` over an `unknown` (including widened)
binding in `crates/qcore-c-gateway/src/legacy_refused_test.rs`.

## The defect

Rule 12e (`QCore.RefusedTestAccusation`) settles every site that a refused
null (or validity) test's binding may denote and joined provenance ties to
the tested name on the test's null (invalid) edge. Previously, it read only
`pointer.targets`. When the state join widens a binding past
`MAX_ALIAS_TARGETS` (8) sites, it sets `pointer.unknown = true` and clears
`pointer.targets` to empty. On a null guard such as `if (!tmp) return 0;`
over that widened binding (Fluent Bit `cm_utils_variant_convert` after
`dafdf395f`), `settle_absent_edge` therefore read an empty target set and
settled nothing, accusing every live site `tmp` may hold on the infeasible
null-guard path.

## The repair

When `pointer.unknown = true`, the binding may denote any site tracked in
`state.resources` (plus any retained targets). `settle_absent_edge` still
intersects with joined provenance's `tied_sites(joined, source)`, so:

* **Every tied site of a widened binding is settled on the null edge**
  (`widened_binding_settles_tied_resource`), whereas the old reading settled
  nothing (`old_reading_settles_nothing_on_widened`).
* **Untied sites are never settled** (`settled_sites_are_tied`,
  `widened_binding_keeps_untied_resource`): an unrelated live object or a
  site whose binding was overwritten before the guard keeps its leak claim
  (`widened_untied_leak_survives`).
* **Known bindings are untouched** (`candidate_targets_known_agrees`,
  `known_binding_settles_only_targets`), and unbound names settle nothing
  (`candidate_targets_unbound_empty`).
* **Executions and join preservation**: a tied site owes nothing on the null
  edge (`widened_tied_null_edge_owes_nothing`); an established leak on the
  non-null edge survives the join with the settled null edge
  (`widened_non_null_leak_survives_join`).
* **Never `Safe`**: the refused test keeps its `UnknownAlias` refusal, so a
  function carrying it is never `Safe` (`widened_null_guard_is_never_safe`).
* **Single-source vectors**: `settledSite` agrees with `settledSites`
  (`settled_site_agrees`), and `QCore.Vectors.WidenedNullGuardVectors`
  decides the same JSON rows as the Rust unit test.
-/

namespace QCore.WidenedNullGuard

open QCore.RefusedTestAccusation (Run Tied nullEdge tied_null_edge_owes_nothing
  without_the_tie_a_null_edge_may_owe Site claimed EdgeStep edgeStep apply
  an_established_claim_survives_the_join a_refused_test_is_never_safe)
open QCore.VerdictSemigroup (V fold)

/-- Site identifier in the abstract state. -/
abbrev SiteId := Nat

/-- The tested binding in `before.pointers`: unbound, known (its targets), or
    `unknown` (including a binding the join widened and cleared its targets). -/
inductive Binding where
  | unbound
  | known (targets : List SiteId)
  | unknown (targets : List SiteId)
  deriving DecidableEq, Repr

/-- `refused_test::candidate_targets`: the sites `source` may denote in
    `before`. For `unknown`, every tracked resource site plus any retained
    targets; for `known`, its targets; for `unbound`, empty. -/
def candidateTargets (resources : List SiteId) : Binding → List SiteId
  | .unbound => []
  | .known targets => targets
  | .unknown targets => resources ++ targets

/-- The pre-card reading: `pointer.targets` only, which is empty when widening
    cleared a binding's targets. -/
def oldTargets : Binding → List SiteId
  | .unbound => []
  | .known targets => targets
  | .unknown targets => targets

/-- The sites settled on a refused test's absent edge: candidates tied to the
    tested name by joined provenance. -/
def settledSites (resources : List SiteId) (b : Binding) (tied : SiteId → Bool) : List SiteId :=
  (candidateTargets resources b).filter tied

/-- The pre-card settled sites. -/
def oldSettledSites (b : Binding) (tied : SiteId → Bool) : List SiteId :=
  (oldTargets b).filter tied

theorem candidate_targets_known_agrees (resources targets : List SiteId) :
    candidateTargets resources (.known targets) = oldTargets (.known targets) := rfl

theorem candidate_targets_unbound_empty (resources : List SiteId) :
    candidateTargets resources .unbound = [] := rfl

theorem settled_sites_are_tied (resources : List SiteId) (b : Binding)
    (tied : SiteId → Bool) (x : SiteId) (h : x ∈ settledSites resources b tied) :
    tied x = true := by
  exact (List.mem_filter.mp h).2

theorem known_binding_settles_only_targets (resources targets : List SiteId)
    (tied : SiteId → Bool) (x : SiteId) (h : x ∈ settledSites resources (.known targets) tied) :
    x ∈ targets := by
  exact (List.mem_filter.mp h).1

/-- The repair: for a widened binding (`unknown []`), every resource site tied
    to the tested name is settled on the absent edge. -/
theorem widened_binding_settles_tied_resource (resources : List SiteId)
    (tied : SiteId → Bool) (x : SiteId) (hr : x ∈ resources) (ht : tied x = true) :
    x ∈ settledSites resources (.unknown []) tied := by
  simp [settledSites, candidateTargets, List.mem_filter, hr, ht]

/-- Precision (zero collateral): even for a widened binding, an untied site is
    never settled. -/
theorem widened_binding_keeps_untied_resource (resources targets : List SiteId)
    (tied : SiteId → Bool) (x : SiteId) (ht : tied x = false) :
    x ∉ settledSites resources (.unknown targets) tied := by
  intro h
  have := (List.mem_filter.mp h).2
  simp [ht] at this

/-- The defect: the pre-card reading settled nothing for a widened binding
    whose targets were cleared. -/
theorem old_reading_settles_nothing_on_widened (tied : SiteId → Bool) :
    oldSettledSites (.unknown []) tied = [] := rfl

/-- Under joined provenance's tie, no execution on the null edge owes a
    settled site anything. -/
theorem widened_tied_null_edge_owes_nothing (runs : List Run)
    (wf : ∀ r ∈ runs, r.wf) (tied : Tied runs) :
    ∀ r ∈ nullEdge runs, r.owes = false :=
  tied_null_edge_owes_nothing runs wf tied

/-- Without the tie, the site is kept and retains its leak claim (and an
    execution on the null edge may owe it). -/
theorem widened_untied_leak_survives :
    claimed (apply (edgeStep true true false true) (some ⟨true, false⟩)) = true ∧
    ∃ runs : List Run, (∀ r ∈ runs, r.wf) ∧ ¬ Tied runs ∧
      ∃ r ∈ nullEdge runs, r.owes = true := by
  refine ⟨by decide, QCore.RefusedTestAccusation.overwritten,
    without_the_tie_a_null_edge_may_owe⟩

/-- An established leak on the non-null edge survives the join with the
    settled null edge. -/
theorem widened_non_null_leak_survives_join :
    claimed (QCore.RefusedTestAccusation.join
      (apply (edgeStep true true true true) (some ⟨true, false⟩))
      (apply (edgeStep true false true true) (some ⟨true, false⟩))) = true :=
  an_established_claim_survives_the_join (some ⟨true, false⟩) (some ⟨true, false⟩) rfl

/-- The refused test keeps its `UnknownAlias` leaf, so the function is never
    `Safe`. -/
theorem widened_null_guard_is_never_safe (other : List V) :
    fold (V.unknown :: other) ≠ V.safe :=
  a_refused_test_is_never_safe other

/-! ## Single-source per-site decision (decision vectors) -/

/-- One site against one test edge and one binding. -/
structure SiteQuery where
  refused : Bool
  absent : Bool
  bound : Bool
  unknown : Bool
  inTargets : Bool
  inResources : Bool
  tied : Bool
  deriving DecidableEq, Repr

/-- Whether `settle_absent_edge` settles the site on this edge. -/
def settledSite (q : SiteQuery) : Bool :=
  let targeted :=
    q.bound && ((q.unknown && (q.inResources || q.inTargets)) || (!q.unknown && q.inTargets))
  edgeStep q.refused q.absent q.tied targeted == .settle

/-- The binding a query describes, over one target list. -/
def bindingOf (q : SiteQuery) (targets : List SiteId) : Binding :=
  if !q.bound then .unbound else if q.unknown then .unknown targets else .known targets

/-- `settledSite` agrees with `settledSites` for every site and binding. -/
theorem settled_site_agrees (resources targets : List SiteId) (tied : SiteId → Bool)
    (q : SiteQuery) (x : SiteId)
    (hr : (x ∈ resources) = (q.inResources = true))
    (ht : (x ∈ targets) = (q.inTargets = true))
    (hti : tied x = q.tied) :
    (settledSite q = true) ↔
      (q.refused = true ∧ q.absent = true ∧ x ∈ settledSites resources (bindingOf q targets) tied) := by
  cases hrf : q.refused <;> cases hab : q.absent <;> cases hbd : q.bound <;>
    cases huk : q.unknown <;> cases hin : q.inTargets <;> cases hir : q.inResources <;>
    cases htd : q.tied <;>
    simp_all [settledSite, edgeStep, bindingOf, settledSites, candidateTargets, List.mem_filter]

end QCore.WidenedNullGuard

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
import QCore.WidenedNullGuard

/-!
# Null-guard settlement for multi-branch fresh allocations
(card `FP-PLUG-NULL-GUARD-MULTI-BRANCH-ALLOC`)

The abstract model for `refused_test::tie_addresses_read` and
`refused_test::tie_names` in
`crates/qcore-c-gateway/src/legacy_refused_test.rs`, eliminating false
`Leak` (`Unsafe`) accusations on `if (var == NULL) return -1;` after disjoint
multi-branch allocations in Fluent Bit:

* **C-04** (`src/flb_config.c::flb_config_task_map_resize`): `new_task_map`
  joins `flb_calloc` and `flb_realloc` across `if / else`, and the body later
  takes `&new_task_map[config->task_map_size]` (element address through a
  pointer).
* **C-16** (`src/opentelemetry/flb_opentelemetry_metrics.c::object_to_sds`):
  `value` joins `flb_sds_create*` allocations across `if / else if`, with
  `flb_sds_printf(&value, ...)` (`resource_borrowed` + `resource_slot_moved`).

## Soundness & TP D-6 preservation

* **Non-escaping `&` forms**: `&p->f` (member address), `&p[i]` (element
  address through a pointer, C11 6.5.2.1/6.5.3.2), and `&p` passed as a
  whole actual to a `resource_borrowed` + `resource_slot_moved` parameter
  never escape `p`'s own slot or orphan a live obligation on `p == NULL`.
* **Escaping `&` stays fail-closed**: any other `&p` excludes `p` from
  `tieNames` (`escaping_address_excludes_tie`, `escaping_address_settles_nothing`).
* **Multi-branch fresh allocations settle on `NULL`**: every disjoint fresh
  site tied to `p` is settled on the absent edge (`multi_branch_fresh_settled`),
  and no execution on the null edge owes it (`multi_branch_null_edge_owes_nothing`).
* **TP D-6 (`wrap_rendered_root_array_output`) stays `Unsafe`**: an
  already-live site `s0` overwritten by `p = flb_sds_cat(p, ...)` is not tied
  to `p`, so it is never settled on `p == NULL` (`overwritten_live_site_not_settled`)
  and retains its leak claim (`tp_d6_overwritten_leak_survives`).
* **Genuine non-null leak stays `Unsafe`**: the non-null edge never settles
  (`non_null_edge_never_settles`) and its leak survives the join
  (`non_null_leak_survives_join`).
* **Never `Safe`**: the `UnknownAlias` refusal remains, so the function is
  never promoted to `Safe` (`null_guard_multi_branch_is_never_safe`).
-/

namespace QCore.NullGuardMultiBranchAlloc

open QCore.RefusedTestAccusation (Run Tied nullEdge tied_null_edge_owes_nothing
  without_the_tie_a_null_edge_may_owe Site claimed EdgeStep edgeStep apply
  an_established_claim_survives_the_join a_refused_test_is_never_safe)
open QCore.WidenedNullGuard (SiteId Binding candidateTargets settledSites)
open QCore.VerdictSemigroup (V fold)

/-- Classification of a unary `&` occurrence mentioning a local variable `v`. -/
inductive AddrForm where
  /-- `&v->f`, `&(v)->f`, `&(v->f)`: member of the pointee object. -/
  | memberThroughPtr
  /-- `&v[i]`, `&(v)[i]`, `&(v[i])`: element of the pointee object (C-04). -/
  | elementThroughPtr
  /-- `f(&v)` where `f`'s contract states `resource_borrowed` and
      `resource_slot_moved` at that parameter position (C-16). -/
  | borrowedSlotMove
  /-- Any other `&v` (unmodeled callee, `&v.f`, `&*v`, `(&v)[i]`, etc.). -/
  | escaping
  deriving DecidableEq, Repr

/-- Whether a single `&` occurrence does not escape the local's own slot. -/
def isNonEscaping : AddrForm → Bool
  | .memberThroughPtr => true
  | .elementThroughPtr => true
  | .borrowedSlotMove => true
  | .escaping => false

/-- Whether a unique non-formal automatic local is admitted to `tie_names`:
    every `&` occurrence mentioning it in the body must be non-escaping. -/
def inTieNames (occurrences : List AddrForm) : Bool :=
  occurrences.all isNonEscaping

/-- Effective tie predicate for a variable `v` at a refused null test:
    `site` is tied to `v` iff `v` is in `tie_names` and joined provenance
    records `v` on `site` (i.e., `v` was never overwritten while `site` was
    live). -/
def effectiveTied (occurrences : List AddrForm) (provTied : SiteId → Bool) (s : SiteId) : Bool :=
  inTieNames occurrences && provTied s

theorem member_address_non_escaping :
    inTieNames [.memberThroughPtr] = true := rfl

theorem element_address_non_escaping :
    inTieNames [.elementThroughPtr] = true := rfl

theorem borrowed_slot_move_non_escaping :
    inTieNames [.borrowedSlotMove, .borrowedSlotMove, .borrowedSlotMove] = true := rfl

/-- Fail-closed: a single escaping `&v` anywhere in the body excludes `v`
    from `tie_names`, even alongside non-escaping forms. -/
theorem escaping_address_excludes_tie (occurrences : List AddrForm)
    (h : AddrForm.escaping ∈ occurrences) :
    inTieNames occurrences = false := by
  unfold inTieNames
  rw [List.all_eq_false]
  exact ⟨.escaping, h, by decide⟩

/-- When an escaping `&v` is present, `settle_absent_edge` settles nothing. -/
theorem escaping_address_settles_nothing (resources : List SiteId) (b : Binding)
    (occurrences : List AddrForm) (provTied : SiteId → Bool)
    (h : AddrForm.escaping ∈ occurrences) :
    settledSites resources b (effectiveTied occurrences provTied) = [] := by
  have hexcl := escaping_address_excludes_tie occurrences h
  have hfalse : effectiveTied occurrences provTied = fun _ => false := by
    funext s
    simp [effectiveTied, hexcl]
  rw [hfalse]
  simp [settledSites]

/-- C-04 & C-16: when `v` has only non-escaping `&` occurrences and joined
    provenance ties a fresh site `s` in `v`'s targets to `v`, `s` is settled
    on the `v == NULL` edge. -/
theorem multi_branch_fresh_settled (resources targets : List SiteId)
    (occurrences : List AddrForm) (provTied : SiteId → Bool) (s : SiteId)
    (hne : inTieNames occurrences = true)
    (htarget : s ∈ targets)
    (htied : provTied s = true) :
    s ∈ settledSites resources (.known targets) (effectiveTied occurrences provTied) := by
  simp [settledSites, candidateTargets, effectiveTied, List.mem_filter, hne, htarget, htied]

/-- Under joined provenance's tie, no execution on the null edge owes a
    settled multi-branch site anything. -/
theorem multi_branch_null_edge_owes_nothing (runs : List Run)
    (wf : ∀ r ∈ runs, r.wf) (tied : Tied runs) :
    ∀ r ∈ nullEdge runs, r.owes = false :=
  tied_null_edge_owes_nothing runs wf tied

/-- Critical TP D-6 invariant: a previously live site `s0` whose binding `v`
    was overwritten (so `provTied s0 = false`) is never settled on `v == NULL`,
    even when `v` is in `tie_names` and `s0` is in `resources` or `targets`. -/
theorem overwritten_live_site_not_settled (resources : List SiteId) (b : Binding)
    (occurrences : List AddrForm) (provTied : SiteId → Bool) (s0 : SiteId)
    (huntied : provTied s0 = false) :
    s0 ∉ settledSites resources b (effectiveTied occurrences provTied) := by
  intro hmem
  have h := (List.mem_filter.mp hmem).2
  simp [effectiveTied, huntied] at h

/-- TP D-6 (`wrap_rendered_root_array_output`): an untied overwritten live
    site keeps its `Leak` claim on the null edge, and an execution on the
    null edge may owe it. -/
theorem tp_d6_overwritten_leak_survives :
    claimed (apply (edgeStep true true false true) (some ⟨true, false⟩)) = true ∧
    ∃ runs : List Run, (∀ r ∈ runs, r.wf) ∧ ¬ Tied runs ∧
      ∃ r ∈ nullEdge runs, r.owes = true := by
  refine ⟨by decide, QCore.RefusedTestAccusation.overwritten,
    without_the_tie_a_null_edge_may_owe⟩

/-- The non-null edge (`absent = false`) never settles any site. -/
theorem non_null_edge_never_settles (refused tied targeted : Bool) :
    edgeStep refused false tied targeted = .keep := by
  cases refused <;> cases tied <;> cases targeted <;> rfl

/-- A genuine leak on the non-null branch survives the join with the settled
    null branch. -/
theorem non_null_leak_survives_join :
    claimed (QCore.RefusedTestAccusation.join
      (apply (edgeStep true true true true) (some ⟨true, false⟩))
      (apply (edgeStep true false true true) (some ⟨true, false⟩))) = true :=
  an_established_claim_survives_the_join (some ⟨true, false⟩) (some ⟨true, false⟩) rfl

/-- Fail-closed: the refused null test keeps its `UnknownAlias` leaf, so the
    function verdict is never promoted to `Safe`. -/
theorem null_guard_multi_branch_is_never_safe (other : List V) :
    fold (V.unknown :: other) ≠ V.safe :=
  a_refused_test_is_never_safe other

end QCore.NullGuardMultiBranchAlloc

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

import QCore.SourceReviewObservations

/-! # Defining-unit body check for `resource_written(p)` (card OUT-PARAM-WRITTEN-BODY-CHECK)

In a non-defining translation unit, a declared `ensures normal resource_written(p);`
clause is a reviewed, externally pinned assumption and stands. In a unit that
defines the function, the source review checks the function's own body for each
declared written parameter `p` and **withdraws** the clause fail-closed unless
every normal return path of the body stores through `p` (directly `*p = ...`,
via full-object `memset`/`memcpy`, or by passing `p` to another standing or
confirmed written position).

Rust implementation:
* `crates/qcore-c-gateway/src/index_extent/source_observations.rs`:
  `written_clause_stands`, `written_with_body_check_discharges`,
  `verify_declared_written_bodies`, `walk_declared_written_body`.

Bound mechanically by `tests/vectors/out_param_written_body_check.vectors.json`
(`QCore.Vectors.OutParamWrittenBodyCheckVectors`). -/

namespace QCore.OutParamWrittenBodyCheck

open QCore.SourceReviewObservations (afterOut writtenDischarges)

/-- Whether a declared `resource_written(p)` clause stands in the current
translation unit (Rust `source_observations::written_clause_stands`).
In a non-defining unit (`definedInTu = false`), the external declaration stands;
in a defining unit (`definedInTu = true`), it stands only when the body is
confirmed to store through `p` on every normal return path. -/
def writtenClauseStands (definedInTu bodyWritesAllPaths : Bool) : Bool :=
  !definedInTu || bodyWritesAllPaths

/-- Combined discharge decision for a declared `resource_written(p)` clause
(Rust `source_observations::written_with_body_check_discharges`). -/
def writtenWithBodyCheckDischarges
    (directCallee plainDeclaration arityMatches declaredWritten uncastAddress
      definedInTu bodyWritesAllPaths : Bool) : Bool :=
  writtenClauseStands definedInTu bodyWritesAllPaths &&
    writtenDischarges directCallee plainDeclaration arityMatches declaredWritten uncastAddress

/-- Whether a defining unit's collected normal return paths confirm that every
return path stored through `p`. An empty return list fails closed (`false`). -/
def bodyWritesAllReturnPaths (returns : List Bool) : Bool :=
  !returns.isEmpty && returns.all id

/-- An empty return-path set never admits a `resource_written` clause. -/
theorem empty_returns_fail_closed :
    bodyWritesAllReturnPaths [] = false := by
  decide

/-- If any normal return path skips writing through `p`, the body check
rejects (withdraws) the clause. -/
theorem any_unwritten_return_withdraws (returns : List Bool)
    (h : false ∈ returns) :
    bodyWritesAllReturnPaths returns = false := by
  cases returns with
  | nil => simp at h
  | cons r rs =>
    simp only [bodyWritesAllReturnPaths, List.isEmpty_cons, Bool.not_false, Bool.true_and,
      List.all_eq_false]
    exact ⟨false, h, by decide⟩

/-- Admitting a defining unit's body requires at least one normal return path
and every normal return path to have stored through `p`. -/
theorem admitted_body_requires_every_return_path (returns : List Bool)
    (h : bodyWritesAllReturnPaths returns = true) :
    returns ≠ [] ∧ ∀ w ∈ returns, w = true := by
  cases returns with
  | nil => simp [bodyWritesAllReturnPaths] at h
  | cons r rs =>
    simp only [bodyWritesAllReturnPaths, List.isEmpty_cons, Bool.not_false, Bool.true_and,
      List.all_eq_true, id_eq] at h
    exact ⟨List.cons_ne_nil r rs, h⟩

/-- **Fail-closed withdrawal**: a withdrawn `resource_written(p)` clause in a
defining unit (`definedInTu = true`, `bodyWritesAllPaths = false`) never
discharges a caller's uninitialized out-argument. -/
theorem withdrawn_clause_never_discharges (d p a w u : Bool) :
    afterOut true (writtenWithBodyCheckDischarges d p a w u true false) = true := by
  simp [afterOut, writtenWithBodyCheckDischarges, writtenClauseStands]

/-- Any defining unit with an unwritten normal return path withdraws the clause
and keeps the caller's missing initialization. -/
theorem unwritten_return_path_never_discharges (d p a w u : Bool)
    (returns : List Bool) (h : false ∈ returns) :
    afterOut true
      (writtenWithBodyCheckDischarges d p a w u true (bodyWritesAllReturnPaths returns)) =
      true := by
  rw [any_unwritten_return_withdraws returns h]
  exact withdrawn_clause_never_discharges d p a w u

/-- An admitted `resource_written(p)` discharge in a defining unit requires
every normal return path to store through `p`, as well as all five
`writtenDischarges` facts. -/
theorem admitted_defining_unit_requires_all_paths (d p a w u : Bool)
    (returns : List Bool)
    (h : writtenWithBodyCheckDischarges d p a w u true (bodyWritesAllReturnPaths returns) = true) :
    returns ≠ [] ∧ (∀ r ∈ returns, r = true) ∧
      d = true ∧ p = true ∧ a = true ∧ w = true ∧ u = true := by
  simp only [writtenWithBodyCheckDischarges, writtenClauseStands, Bool.not_true,
    Bool.false_or, Bool.and_eq_true] at h
  obtain ⟨hbody, hwd⟩ := h
  obtain ⟨hne, hall⟩ := admitted_body_requires_every_return_path returns hbody
  obtain ⟨hd, hp, ha, hw, hu⟩ :=
    QCore.SourceReviewObservations.written_discharge_needs_every_fact d p a w u hwd
  exact ⟨hne, hall, hd, hp, ha, hw, hu⟩

/-- In a non-defining unit (`definedInTu = false`), the externally declared
`resource_written(p)` clause is preserved identically to `writtenDischarges`. -/
theorem external_unit_preserves_declaration (d p a w u b : Bool) :
    writtenWithBodyCheckDischarges d p a w u false b = writtenDischarges d p a w u := by
  simp [writtenWithBodyCheckDischarges, writtenClauseStands]

/-- In a defining unit where every normal return path stores through `p` and all
call-site facts hold, the declared write discharges the addressed local. -/
theorem admitted_every_path_writer_discharges :
    afterOut true (writtenWithBodyCheckDischarges true true true true true true true) = false := by
  decide

/-- Monotonicity (fail-closed): adding the defining-unit body check never
discharges a site that `writtenDischarges` did not already discharge. -/
theorem body_check_only_weakens_or_preserves (d p a w u defTu bodyOk : Bool)
    (h : writtenWithBodyCheckDischarges d p a w u defTu bodyOk = true) :
    writtenDischarges d p a w u = true := by
  simp only [writtenWithBodyCheckDischarges, Bool.and_eq_true] at h
  exact h.2

/-! ## Per-path branch join and delegation model -/

/-- Abstract per-path write state for `walk_declared_written_body`. -/
structure BodyState where
  written : Bool
  returned : Bool
  deriving DecidableEq, Repr

/-- Joining two control-flow arms (Rust `WrittenBodyState::join`): when both
arms are still live, `written` survives only when BOTH arms wrote through `p`. -/
def joinBody (a b : BodyState) : BodyState :=
  match a.returned, b.returned with
  | true, true => a
  | true, false => b
  | false, true => a
  | false, false => { written := a.written && b.written, returned := false }

/-- Writing through `p` on only one live branch does not confirm a write after
the join. -/
theorem one_branch_write_not_confirmed :
    (joinBody { written := true, returned := false }
              { written := false, returned := false }).written = false := by
  decide

/-- Writing through `p` on both live branches confirms the write after the join. -/
theorem both_branches_write_confirmed :
    (joinBody { written := true, returned := false }
              { written := true, returned := false }).written = true := by
  decide

/-- Delegating `p` to a callee's declared `resource_written` position marks `p`
written only when the callee's own clause stands (external, or confirmed in the
defining unit). A withdrawn callee never credits a write. -/
def delegationWrites (calleeDefinedInTu calleeBodyConfirmed : Bool) : Bool :=
  writtenClauseStands calleeDefinedInTu calleeBodyConfirmed

theorem withdrawn_callee_delegation_does_not_write :
    delegationWrites true false = false := by
  decide

theorem confirmed_callee_delegation_writes :
    delegationWrites true true = true := by
  decide

theorem external_callee_delegation_writes (b : Bool) :
    delegationWrites false b = true := by
  simp [delegationWrites, writtenClauseStands]

end QCore.OutParamWrittenBodyCheck

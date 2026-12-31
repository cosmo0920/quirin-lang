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

import QCore.ContractDeferredReview

/-!
# Inheriting declaration's own contract-level review marker

Card **W45-REVIEW-INHERIT-OWN-MARKER** (contract spec §C06.1, §C15). Contract
inheritance previously admitted no clause after `contract inherit PARENT;`, so
a child of an undeferred parent could be deferred only by copying its contract
out by hand. This card admits at most one contract-level review marker after
`inherit PARENT`:

```text
contract inherit PARENT requires resource_review_pending("REASON"[, "OWNER"][, rewrite_before_acceptance]);
```

and refuses fail-closed any non-review clause, duplicate review marker, or
malformed/empty reason after `inherit PARENT`.

## What is proved

* **Fail-closed tail admission.** Only a plain `inherit PARENT;` or a single
  valid contract-level review marker elaborates; any non-review clause,
  duplicate review marker, or invalid marker is refused (`none`).
* **Propagation soundness.** A deferred parent always yields a deferred child
  (whether or not the child adds its own marker), and a child with its own
  marker is deferred and withheld even when its parent is undeferred, while the
  parent itself is unchanged.
* **Chain propagation.** A grandchild inheriting from a child that carries its
  own marker is also deferred and withheld.
* **Agreement up to the child's own marker.** The elaborated child's clause
  list is identically the renamed parent's clause list, and its deferral status
  agrees with the parent's modulo only the child's own contract-level marker.

## Rust boundary

* `crates/qcore-frontend/src/contract_inclusion.rs` (`scan_contract_inclusion`)
* `crates/qcore-contract/src/contract_inclusion.rs` (`Elaborator`, `Resolution`)
* `crates/qcore-contract/src/contract_loader.rs` (`review_inherited`,
  `inherited_declarations_agree`)
-/

namespace QCore.ReviewInheritOwnMarker

open QCore.ContractDeferredReview

/-- What appears after `contract inherit PARENT` in source syntax. -/
inductive InheritTail where
  /-- Plain `contract inherit PARENT;`. -/
  | plain
  /-- A single contract-level `requires resource_review_pending(...)`,
  carrying whether the reason/owner syntax passed validation. -/
  | ownReviewMarker (valid : Bool)
  /-- Any non-review clause (`requires ...`, `ensures ...`, `quant ...`, `{ ... }`). -/
  | nonReviewClause
  /-- More than one review marker after `inherit PARENT`. -/
  | duplicateReviewMarker
  deriving DecidableEq, Repr

/-- Whether an inheritance tail is admitted and, if so, whether the child adds
its own contract-level review marker (`Option Bool`: `none` = refused). -/
def admitTail : InheritTail → Option Bool
  | .plain => some false
  | .ownReviewMarker true => some true
  | .ownReviewMarker false => none
  | .nonReviewClause => none
  | .duplicateReviewMarker => none

variable {O : Type}

/-- Elaborate an inheriting declaration with optional own contract-level review
marker. The parent's clauses are renamed unchanged; the child is contract-level
deferred iff the parent is contract-level deferred or the child carries its own
marker (preserving any parent clause-level deferrals unchanged). -/
def inheritWithOwnMarker (rename : Clause O → Clause O)
    (parent : Declaration O) (ownMarker : Bool) : Declaration O :=
  { clauses := parent.clauses.map rename
    contractDeferred := parent.contractDeferred || ownMarker }

/-- Full fail-closed elaboration from a parsed tail and parent declaration. -/
def elaborateInherit (rename : Clause O → Clause O)
    (parent : Declaration O) (tail : InheritTail) : Option (Declaration O) :=
  match admitTail tail with
  | none => none
  | some ownMarker => some (inheritWithOwnMarker rename parent ownMarker)

/-- Agreement between child and parent up to the child's own contract-level
review marker: clauses match after positional renaming, and when `ownMarker` is
`false` the contract-level deferral matches identically; when `ownMarker` is
`true`, the child's contract-level deferral is `true` (preserving parent's
deferral if any, and adding the child's own otherwise). -/
def agreesUpToOwnMarker (rename : Clause O → Clause O)
    (child parent : Declaration O) (ownMarker : Bool) : Prop :=
  child.clauses = parent.clauses.map rename ∧
    child.contractDeferred = (parent.contractDeferred || ownMarker)

/-! ## Fail-closed tail admission -/

/-- Any non-review clause after `contract inherit PARENT` is refused fail-closed. -/
theorem non_review_clause_refused (rename : Clause O → Clause O) (parent : Declaration O) :
    elaborateInherit rename parent .nonReviewClause = none := rfl

/-- Duplicate review markers after `contract inherit PARENT` are refused fail-closed. -/
theorem duplicate_review_marker_refused (rename : Clause O → Clause O) (parent : Declaration O) :
    elaborateInherit rename parent .duplicateReviewMarker = none := rfl

/-- A malformed or empty-reason review marker after `contract inherit PARENT` is
refused fail-closed. -/
theorem invalid_own_marker_refused (rename : Clause O → Clause O) (parent : Declaration O) :
    elaborateInherit rename parent (.ownReviewMarker false) = none := rfl

/-! ## Propagation soundness -/

/-- Exact pending-review predicate for an inheriting declaration with an optional
own contract-level marker: pending iff the parent is pending or the child has
its own marker. -/
theorem pending_iff_parent_or_own (rename : Clause O → Clause O)
    (preserves : ∀ c, (rename c).deferred = c.deferred)
    (parent : Declaration O) (ownMarker : Bool) :
    (inheritWithOwnMarker rename parent ownMarker).pending =
      (parent.pending || ownMarker) := by
  simp only [inheritWithOwnMarker, Declaration.pending, List.any_map, Function.comp_def, preserves]
  cases parent.contractDeferred <;> cases ownMarker <;> cases parent.clauses.any (·.deferred) <;> rfl

/-- **Parent deferred implies child deferred.** A child of a deferred parent is
always deferred and withheld, regardless of whether the child also carries its
own marker; the parent's deferral is never dropped. -/
theorem parent_deferred_implies_child_deferred (rename : Clause O → Clause O)
    (preserves : ∀ c, (rename c).deferred = c.deferred)
    (parent : Declaration O) (ownMarker : Bool)
    (parentPending : parent.pending = true) (o : O) :
    (inheritWithOwnMarker rename parent ownMarker).pending = true ∧
      (inheritWithOwnMarker rename parent ownMarker).applied = none ∧
      (inheritWithOwnMarker rename parent ownMarker).discharges o = false ∧
      (inheritWithOwnMarker rename parent ownMarker).accuses o = false := by
  have childPending : (inheritWithOwnMarker rename parent ownMarker).pending = true := by
    rw [pending_iff_parent_or_own rename preserves, parentPending]
    rfl
  exact ⟨childPending, by simp [Declaration.applied, childPending],
    a_pending_declaration_contributes_nothing _ childPending o⟩

/-- **Child marked implies child deferred and parent unchanged.** When the child
carries its own valid contract-level review marker, the child is deferred and
withheld even if the parent is undeferred, while the parent itself remains
undeferred and applied. -/
theorem child_marked_defers_child_leaving_parent_undeferred (rename : Clause O → Clause O)
    (preserves : ∀ c, (rename c).deferred = c.deferred)
    (parent : Declaration O) (parentClear : parent.pending = false) (o : O) :
    (inheritWithOwnMarker rename parent true).pending = true ∧
      (inheritWithOwnMarker rename parent true).applied = none ∧
      (inheritWithOwnMarker rename parent true).discharges o = false ∧
      (inheritWithOwnMarker rename parent true).accuses o = false ∧
      parent.applied = some parent.clauses := by
  have childPending : (inheritWithOwnMarker rename parent true).pending = true := by
    rw [pending_iff_parent_or_own rename preserves]
    simp
  exact ⟨childPending, by simp [Declaration.applied, childPending],
    (a_pending_declaration_contributes_nothing _ childPending o).1,
    (a_pending_declaration_contributes_nothing _ childPending o).2,
    by simp [Declaration.applied, parentClear]⟩

/-- **Unmarked child preserves exact inheritance.** Without an own marker,
elaboration coincides with `ContractDeferredReview.inherit`. -/
theorem unmarked_child_equals_plain_inherit (rename : Clause O → Clause O)
    (parent : Declaration O) :
    inheritWithOwnMarker rename parent false = inherit rename parent := by
  simp [inheritWithOwnMarker, inherit]

/-- **Chain propagation.** A grandchild inheriting from a child that added its
own review marker is also deferred and withheld. -/
theorem grandchild_inherits_own_marker_deferral (first second : Clause O → Clause O)
    (preservesFirst : ∀ c, (first c).deferred = c.deferred)
    (preservesSecond : ∀ c, (second c).deferred = c.deferred)
    (root : Declaration O) (grandchildOwn : Bool) :
    (inheritWithOwnMarker second (inheritWithOwnMarker first root true) grandchildOwn).pending =
      true := by
  rw [pending_iff_parent_or_own second preservesSecond,
    pending_iff_parent_or_own first preservesFirst]
  simp

/-! ## Agreement up to the child's own marker -/

/-- Every admitted elaboration satisfies the inherited-declaration agreement
relation up to the child's own review marker. -/
theorem admitted_elaboration_agrees_up_to_own_marker (rename : Clause O → Clause O)
    (parent : Declaration O) (tail : InheritTail) (child : Declaration O)
    (admitted : elaborateInherit rename parent tail = some child) :
    ∃ ownMarker, admitTail tail = some ownMarker ∧
      agreesUpToOwnMarker rename child parent ownMarker := by
  unfold elaborateInherit at admitted
  cases h : admitTail tail with
  | none => simp [h] at admitted
  | some ownMarker =>
    simp only [h, Option.some.injEq] at admitted
    subst admitted
    exact ⟨ownMarker, rfl, ⟨rfl, rfl⟩⟩

/-- Agreement preserves every clause's deferral flag clause-by-clause. -/
theorem agreement_preserves_clause_deferrals (rename : Clause O → Clause O)
    (preserves : ∀ c, (rename c).deferred = c.deferred)
    (child parent : Declaration O) (ownMarker : Bool)
    (agrees : agreesUpToOwnMarker rename child parent ownMarker) :
    child.clauses.map (·.deferred) = parent.clauses.map (·.deferred) := by
  rw [agrees.1, List.map_map]
  simp [Function.comp_def, preserves]

end QCore.ReviewInheritOwnMarker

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
import QCore.DerivedNullPremiseAndLiteralFallback

/-!
# Null custody premise residuals and derived/interior alias nullability boundary
(card NULL-CUSTODY-PREMISE-RESIDUALS, gateway rules 14n, 83, 120a)

Formalizes the fail-closed conformance boundary for
`NULL-CUSTODY-PREMISE-RESIDUALS`: derived/interior alias nullability
(`crates/qcore-c-gateway/src/legacy_null_premise.rs` and
`crates/qcore-c-gateway/src/derived_null_premise_literal.rs`) must never
premise a tracked nullable allocation, a null-literal-initialized local, or an
unadmitted/unguarded nullable derived pointer as non-null — dereferencing an
unguarded nullable derived result or passing it to a `nonnull` contract stays
non-`Safe`, while guarding `if (!d) return;` before dereferencing or calling a
`nonnull` contract certifies `Safe` with no residual premise.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_null_premise.rs` (`premised`,
  `base_resolves`, `chain_owner_premised`, `chain_resolves_premised`)
* `crates/qcore-c-gateway/src/derived_null_premise_literal.rs`
  (`PremisedDerivation`, `premised_shape`, `decide_literal_fallback`,
  `admits_transfer`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (`scalar_member_store_base_resolves`, `indirect_scalar_base_resolves`,
  `apply_resource_action`)
* `crates/qcore-c-gateway/src/null_deref/walk.rs` (nullable derived results
  produce `Nullness::maybe(Source::Lookup(_))`)

Key invariants proved:
1. **Never premised:** tracked nullable allocations (`targetsEmpty = false`),
   tracked nullable derived pointers, null-literal-initialized locals
   (`unknown = false`, `nullOnPath = true`), and non-borrowed derived
   (`derivedExact`, `derivedInterior`) or `mixed` bindings are never premised.
2. **State immutability under premise:** consulting `premised` at a scalar
   dereference never clears `mayBeNull` on the binding in the custody state;
   all custody and `nonnull` contract positions still observe `mayBeNull = true`.
3. **Fail-closed negative controls:**
   - Dereferencing an unguarded tracked nullable derived pointer, a
     null-literal-initialized local, or an unadmitted nullable derived pointer
     stays `CustodyVerdict.unknown` (non-`Safe`) with no premise.
   - Passing any unguarded nullable derived pointer to a `nonnull` contract
     stays `CustodyVerdict.unknown` (non-`Safe`) in custody and
     `Outcome.candidate` (undischarged) in `c.null.deref.v1`.
   - Even when a target-free `Derived(Borrowed)` dereference records a custody
     premise under rule 120a, the combined `(custody, c.null.deref.v1)` verdict
     stays non-`Safe` because `c.null.deref.v1` evaluates the unguarded
     nullable derived pointer to `Outcome.candidate`.
4. **Positive controls:** guarding `if (!d) return;` refines `d` to
   `mayBeNull = false` in custody and `Nullness.nonNull [.tested]` in
   `c.null.deref.v1`, certifying `CustodyVerdict.safe` with zero premises and
   `Outcome.proved` (discharged) for both dereference and `nonnull` contract
   calls.
5. **Concrete soundness witness:** a nullable derived result can concretely be
   `NULL`, so an unguarded dereference or `nonnull` call faults; after
   `if (!d) return;`, the surviving arm is strictly non-`NULL`.
-/

namespace QCore.NullCustodyPremiseResiduals

open QCore.NullDeref (Nullness Outcome Proof Source check discharged sound)
open QCore.DerivedNullPremiseAndLiteralFallback
  (DerivationClass PremiseBinding premised)

/-! ## Custody verdict and dereference / contract evaluation -/

/-- Coarse custody verdict for a single function under `c.resource.custody.v1`. -/
inductive CustodyVerdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Direct (unpremised) scalar dereference resolution, mirroring
    `indirect_scalar_base_resolves` / `scalar_member_store_base_resolves` on a
    bound pointer `b` whose tracked site (if any) is live. -/
def directResolves (b : PremiseBinding) : Bool :=
  !b.mayBeNull && b.derivation != .mixed && (!b.targetsEmpty || b.unknown)

/-- Outcome of evaluating a scalar dereference under `legacy_null_premise.rs`:
    returns `(verdict, premiseRecorded, postBinding)`.
    Crucially, `postBinding = b`: consulting `premised` never mutates `b` in
    `state.pointers`. -/
def evalDerefCustody (b : PremiseBinding) : CustodyVerdict × Bool × PremiseBinding :=
  if directResolves b then
    (.safe, false, b)
  else if premised b then
    (.safe, true, b)
  else
    (.unknown, false, b)

/-- Outcome of passing binding `b` to a declared `nonnull` contract position
    (e.g. `resource_owned(p, nonnull)` or `resource_released(p, nonnull)`).
    Custody contract positions NEVER consult `premised`: a possibly-null
    binding always refuses fail-closed. -/
def evalNonNullContractCustody (b : PremiseBinding) : CustodyVerdict :=
  if !b.mayBeNull then .safe else .unknown

/-- Refinement performed on the surviving arm of `if (!d) return;`:
    clears `mayBeNull` and `nullOnPath` without altering derivation or
    target-tracking status. -/
def refineNonNullCustody (b : PremiseBinding) : PremiseBinding :=
  { b with mayBeNull := false, nullOnPath := false }

/-- Refinement performed on the surviving arm of `if (!d) return;` in
    `c.null.deref.v1`. -/
def refineNonNullNullDeref : Nullness :=
  .nonNull [.tested]

/-- Combined `(custody, c.null.deref.v1)` safety gate: `Safe` only when both
    custody is `.safe` and the null-dereference check is discharged. -/
def combinedSafe (custody : CustodyVerdict) (nullOutcome : Outcome) : Bool :=
  (custody == .safe) && discharged nullOutcome

/-! ## Canonical abstract bindings for the card's controls -/

/-- Tracked nullable allocation (e.g., `struct S *p = q_nullable_alloc();`). -/
def trackedNullableAlloc : PremiseBinding :=
  { targetsEmpty := false
    unknown := false
    mayBeNull := true
    derivation := .identity
    widened := false
    nullOnPath := false }

/-- Tracked nullable derived pointer (e.g., `void *owner = q_alloc();
    struct S *d = q_derived_nullable(owner);`). -/
def trackedNullableDerived (d : DerivationClass) : PremiseBinding :=
  { targetsEmpty := false
    unknown := false
    mayBeNull := true
    derivation := d
    widened := false
    nullOnPath := false }

/-- Null-literal-initialized local (e.g., `struct S *p = 0;`). -/
def nullLiteralLocal : PremiseBinding :=
  { targetsEmpty := true
    unknown := false
    mayBeNull := true
    derivation := .identity
    widened := false
    nullOnPath := true }

/-- Target-free nullable derived pointer from an untracked formal owner
    (e.g., `struct S *d = q_derived_nullable(owner);`). -/
def targetFreeNullableDerived (d : DerivationClass) : PremiseBinding :=
  { targetsEmpty := true
    unknown := true
    mayBeNull := true
    derivation := d
    widened := false
    nullOnPath := false }

/-! ## Core boundary theorems -/

/-- Consulting `evalDerefCustody` never mutates the pointer binding in
    `state.pointers`: `mayBeNull` and all other fields are preserved. -/
theorem premise_preserves_pointer_binding (b : PremiseBinding) :
    (evalDerefCustody b).2.2 = b := by
  unfold evalDerefCustody
  split
  · rfl
  · split <;> rfl

/-- A tracked nullable allocation is never premised. -/
theorem tracked_nullable_alloc_never_premised :
    premised trackedNullableAlloc = false := by
  rfl

/-- A tracked nullable derived pointer (of any derivation class) is never premised. -/
theorem tracked_nullable_derived_never_premised (d : DerivationClass) :
    premised (trackedNullableDerived d) = false := by
  cases d <;> rfl

/-- A null-literal-initialized local (`struct S *p = 0;`) is never premised. -/
theorem null_literal_local_never_premised :
    premised nullLiteralLocal = false := by
  rfl

/-- Target-free `Derived(Exact)`, `Derived(Interior)`, and `Mixed` nullable
    bindings are never premised. -/
theorem unadmitted_derived_never_premised (d : DerivationClass)
    (h : d = .derivedExact ∨ d = .derivedInterior ∨ d = .mixed) :
    premised (targetFreeNullableDerived d) = false := by
  rcases h with rfl | rfl | rfl <;> rfl

/-! ## Negative fail-closed controls -/

/-- Dereferencing an unguarded tracked nullable derived pointer stays
    `CustodyVerdict.unknown` (non-`Safe`) with no premise recorded. -/
theorem tracked_nullable_derived_deref_stays_unknown (d : DerivationClass) :
    (evalDerefCustody (trackedNullableDerived d)).1 = .unknown ∧
    (evalDerefCustody (trackedNullableDerived d)).2.1 = false := by
  cases d <;> decide

/-- Dereferencing a null-literal-initialized local (`struct S *p = 0; p->a = 1;`)
    stays `CustodyVerdict.unknown` (non-`Safe`) with no premise recorded, and
    is a violation (not discharged) in `c.null.deref.v1`. -/
theorem null_literal_local_deref_stays_non_safe :
    (evalDerefCustody nullLiteralLocal).1 = .unknown ∧
    (evalDerefCustody nullLiteralLocal).2.1 = false ∧
    discharged (check .null false) = false := by
  decide

/-- Dereferencing an unguarded target-free `Derived(Exact)`, `Derived(Interior)`,
    or `Mixed` nullable pointer stays `CustodyVerdict.unknown` (non-`Safe`)
    with no premise recorded. -/
theorem unadmitted_derived_deref_stays_unknown (d : DerivationClass)
    (h : d = .derivedExact ∨ d = .derivedInterior ∨ d = .mixed) :
    (evalDerefCustody (targetFreeNullableDerived d)).1 = .unknown ∧
    (evalDerefCustody (targetFreeNullableDerived d)).2.1 = false := by
  rcases h with rfl | rfl | rfl <;> decide

/-- Passing any unguarded possibly-null binding (including target-free
    `Derived(Borrowed)`) to a `nonnull` contract position stays
    `CustodyVerdict.unknown` (non-`Safe`). -/
theorem unguarded_nullable_to_nonnull_contract_stays_unknown (b : PremiseBinding)
    (h : b.mayBeNull = true) :
    evalNonNullContractCustody b = .unknown := by
  simp [evalNonNullContractCustody, h]

/-- Even after a premised dereference on a target-free `Derived(Borrowed)`
    binding, the post-dereference binding still fails a `nonnull` contract
    position (`CustodyVerdict.unknown`). -/
theorem premised_deref_does_not_satisfy_nonnull_contract (b : PremiseBinding)
    (h : b.mayBeNull = true) :
    evalNonNullContractCustody (evalDerefCustody b).2.2 = .unknown := by
  rw [premise_preserves_pointer_binding]
  exact unguarded_nullable_to_nonnull_contract_stays_unknown b h

/-- For ANY unguarded nullable derived result (whether tracked or target-free
    `Derived(Borrowed)`), `c.null.deref.v1` evaluates the dereference or
    `nonnull` call precondition on `Nullness.maybe [.lookup]` to
    `Outcome.candidate` (not discharged), so the combined verdict is NEVER
    `Safe`. -/
theorem unguarded_nullable_derived_never_combined_safe (b : PremiseBinding) :
    combinedSafe (evalDerefCustody b).1 (check (.maybe [.lookup]) false) = false ∧
    combinedSafe (evalNonNullContractCustody b) (check (.maybe [.lookup]) false) = false := by
  simp [combinedSafe, check, discharged]

/-! ## Positive controls -/

/-- Guarding `if (!d) return;` before dereferencing a tracked nullable
    `Derived(Borrowed)` pointer certifies `CustodyVerdict.safe` with zero
    premises, `Outcome.proved` in `c.null.deref.v1`, and `combinedSafe = true`. -/
theorem null_checked_tracked_derived_deref_certifies_safe :
    let b' := refineNonNullCustody (trackedNullableDerived .derivedBorrowed)
    (evalDerefCustody b').1 = .safe ∧
    (evalDerefCustody b').2.1 = false ∧
    check refineNonNullNullDeref false = .proved ∧
    combinedSafe (evalDerefCustody b').1 (check refineNonNullNullDeref false) = true := by
  decide

/-- Guarding `if (!d) return;` before dereferencing a target-free nullable
    `Derived(Borrowed)` pointer certifies `CustodyVerdict.safe` with zero
    premises, `Outcome.proved` in `c.null.deref.v1`, and `combinedSafe = true`. -/
theorem null_checked_target_free_derived_deref_certifies_safe :
    let b' := refineNonNullCustody (targetFreeNullableDerived .derivedBorrowed)
    (evalDerefCustody b').1 = .safe ∧
    (evalDerefCustody b').2.1 = false ∧
    check refineNonNullNullDeref false = .proved ∧
    combinedSafe (evalDerefCustody b').1 (check refineNonNullNullDeref false) = true := by
  decide

/-- Guarding `if (!d) return;` before passing `d` to a `nonnull` contract
    position certifies `CustodyVerdict.safe`, `Outcome.proved`, and
    `combinedSafe = true`. -/
theorem null_checked_derived_to_nonnull_contract_certifies_safe (b : PremiseBinding) :
    let b' := refineNonNullCustody b
    evalNonNullContractCustody b' = .safe ∧
    check refineNonNullNullDeref false = .proved ∧
    combinedSafe (evalNonNullContractCustody b') (check refineNonNullNullDeref false) = true := by
  simp [refineNonNullCustody, evalNonNullContractCustody, refineNonNullNullDeref,
        combinedSafe, check, discharged, QCore.NullDeref.hasMoved]

/-! ## Concrete soundness witness -/

/-- A nullable derived result (`Nullness.maybe [.lookup]`) is sound for a
    concrete `NULL` value (`isNull = true`), where an unguarded dereference or
    `nonnull` contract call faults at runtime; after `if (!d) return;`, the
    refined `Nullness.nonNull [.tested]` is sound ONLY for non-`NULL`
    (`isNull = false`). -/
theorem concrete_nullable_derived_witness :
    sound (.maybe [.lookup]) true ∧
    (∀ isNull, sound refineNonNullNullDeref isNull → isNull = false) := by
  refine ⟨trivial, ?_⟩
  intro isNull h
  exact h

end QCore.NullCustodyPremiseResiduals

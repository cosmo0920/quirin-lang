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

import QCore.DerivedNullPremiseAndLiteralFallback

/-!
# Contracted allocator result nullability boundary
(card W47-ALIAS-NONNULL-ALLOCATOR-RESULTS)

Formalizes the fail-closed conformance boundary between contracted allocators
returning a **nullable** owned pointer (`resource_return_owned(nullable)`) and
contracted allocators returning a **nonnull** owned pointer
(`resource_return_owned(nonnull)`), corresponding to:

* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`create_resource`,
  `scalar_member_store_base_resolves`, `indirect_scalar_base_resolves`,
  `resource_action`, `refine_pointer_null`, `finalize_replacement_success`,
  `remove_null_site`, `report_leaks`)
* `crates/qcore-c-gateway/src/legacy_null_premise.rs` (`premised`,
  `base_resolves`)
* `crates/qcore-c-gateway/src/derived_null_premise_literal.rs`
  (`premised_shape`)

Key invariants proved:
1. A tracked allocator result (`targetsEmpty = false`, `unknown = false`) is
   **never** premised non-null by rule 14n / rule 120a (`premised = false`),
   regardless of whether the allocator is `nullable` or `nonnull`.
2. A `resource_return_owned(nullable)` result dereferenced without a NULL test
   (scalar member store `s->a = 1` or indirect scalar read `s->a`) refuses
   (`Unknown`, never `Safe`), even when released by a nullable-accepting
   destructor `q_nullable_free(s)`.
3. Passing an unchecked `resource_return_owned(nullable)` result to a `nonnull`
   releasing callee (`resource_released(p, nonnull)`) refuses (`Unknown`, never
   `Safe`).
4. Leaking an unchecked `resource_return_owned(nullable)` (or `nonnull`) result
   without release reports `Unsafe` (`Leak`), never `Safe`.
5. Positive controls: NULL-checking a `resource_return_owned(nullable)` result
   (`if (!s) return; s->a = 1; q_free(s);`) clears `mayBeNull` and
   `nullableSite` on the non-null arm and removes the live site on the null arm,
   certifying `Safe`; a `resource_return_owned(nonnull)` result
   (`s = q_alloc(); s->a = 1; q_free(s);`) certifies `Safe` directly.
6. Soundness witness: a `nullable` allocator can concretely return `NULL`
   (`none`), so an unguarded dereference faults at runtime, whereas a guarded
   nullable result or a `nonnull` allocator result cannot be `NULL` at the
   dereference.
-/

namespace QCore.AliasNonnullAllocatorResults

open QCore.DerivedNullPremiseAndLiteralFallback (DerivationClass PremiseBinding premised)

/-! ## Contract nullability modes and abstract tracked-site state -/

/-- Nullability mode of `resource_return_owned(nullable|nonnull)`. -/
inductive ReturnNullability where
  | nullable
  | nonnull
  deriving DecidableEq, Repr

/-- Nullability mode of `resource_released(p, nullable|nonnull)`. -/
inductive ReleaseNullability where
  | nullable
  | nonnull
  deriving DecidableEq, Repr

/-- Abstract state of a single allocator-created binding and its tracked site,
    mirroring `AbstractState` + `AbstractPointer` in `legacy_transfer.rs`. -/
structure TrackedSiteState where
  /-- `state.resources.get(&site) == Some(&LIVE)`. -/
  live : Bool
  /-- `state.nullable_sites.contains(&site)`. -/
  nullableSite : Bool
  /-- `pointer.may_be_null`. -/
  mayBeNull : Bool
  /-- `pointer.unknown`. -/
  unknown : Bool
  /-- `pointer.targets.is_empty()`. -/
  targetsEmpty : Bool
  /-- `pointer.derivation.is_identity()`. -/
  isIdentity : Bool
  /-- `state.unresolved_effect_sites.contains(&site)`. -/
  unresolvedEffect : Bool
  /-- `state.widened`. -/
  widened : Bool
  deriving DecidableEq, Repr

/-- `legacy_transfer::create_resource(state, destination, site, nullable)`. -/
def createResource : ReturnNullability → TrackedSiteState
  | .nullable =>
    { live := true
      nullableSite := true
      mayBeNull := true
      unknown := false
      targetsEmpty := false
      isIdentity := true
      unresolvedEffect := false
      widened := false }
  | .nonnull =>
    { live := true
      nullableSite := false
      mayBeNull := false
      unknown := false
      targetsEmpty := false
      isIdentity := true
      unresolvedEffect := false
      widened := false }

/-- Non-null arm of `legacy_transfer::refine_pointer_null`:
    `finalize_replacement_success` removes `site` from `nullable_sites` and
    clears `may_be_null` on every identity alias targeting `site`. -/
def refineNonNull (st : TrackedSiteState) : TrackedSiteState :=
  { st with nullableSite := false, mayBeNull := false }

/-- Null arm of `legacy_transfer::refine_pointer_null`:
    `remove_null_site` removes `site` from `resources` and `nullable_sites`,
    leaving no live site on the null-return path. -/
def refineNull (st : TrackedSiteState) : TrackedSiteState :=
  { st with live := false, nullableSite := false, mayBeNull := true, targetsEmpty := true }

/-! ## Dereference, premise, and release decisions -/

/-- `legacy_transfer::scalar_member_store_base_resolves` for an identity
    pointer (`s->a = 1`). -/
def scalarMemberStoreResolves (st : TrackedSiteState) : Bool :=
  !st.unknown && !st.mayBeNull && !st.targetsEmpty && st.isIdentity &&
    !st.nullableSite && !st.unresolvedEffect && st.live

/-- `legacy_transfer::indirect_scalar_base_resolves` for a tracked pointer
    (`int v = s->a`). -/
def indirectScalarBaseResolves (st : TrackedSiteState) : Bool :=
  !st.mayBeNull && !st.unknown && !st.targetsEmpty &&
    !st.nullableSite && !st.unresolvedEffect && st.live

/-- Projection of `TrackedSiteState` to `PremiseBinding` as passed by
    `legacy_null_premise::premised` to `derived_null_premise_literal::premised_shape`. -/
def toPremiseBinding (st : TrackedSiteState) : PremiseBinding :=
  { targetsEmpty := st.targetsEmpty
    unknown := st.unknown
    mayBeNull := st.mayBeNull
    derivation := if st.isIdentity then .identity else .mixed
    widened := st.widened
    nullOnPath := false }

/-- `legacy_null_premise::base_resolves`: either `indirect_scalar_base_resolves`
    holds, or `premised` holds under rule 14n / rule 120a. -/
def derefBaseResolves (st : TrackedSiteState) : Bool :=
  indirectScalarBaseResolves st || premised (toPremiseBinding st)

/-- Outcome of `legacy_transfer::resource_action` for a release call. -/
inductive ReleaseOutcome where
  | released
  | refusedUnknown
  deriving DecidableEq, Repr

/-- `legacy_transfer::resource_action` (`escape = false`) on `st` with
    contract nullability `rel`. -/
def releaseAction (st : TrackedSiteState) (rel : ReleaseNullability) : ReleaseOutcome :=
  if !st.isIdentity || st.unknown then
    .refusedUnknown
  else
    let unresolved :=
      match rel with
      | .nonnull => st.targetsEmpty || st.mayBeNull
      | .nullable => false
    let unresolvedNullability :=
      match rel with
      | .nonnull => st.nullableSite
      | .nullable => false
    if unresolved || unresolvedNullability then
      .refusedUnknown
    else if st.live && !st.unresolvedEffect then
      .released
    else
      .refusedUnknown

/-! ## Verdict composition and end-to-end pattern verdicts -/

/-- Three-valued custody verdict (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Verdict join (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Exit leak check (`legacy_transfer::report_leaks`): a live site with no
    unresolved effect at function exit accuses `Leak` (`Unsafe`). -/
def exitVerdict (st : TrackedSiteState) : Verdict :=
  if st.live && !st.unresolvedEffect then .unsafe_ else .safe

/-- Apply a release call and compute the combined step + exit verdict. -/
def applyReleaseAndExit (st : TrackedSiteState) (rel : ReleaseNullability) : Verdict :=
  match releaseAction st rel with
  | .released =>
    let st' := { st with live := false }
    exitVerdict st'
  | .refusedUnknown =>
    -- `mark_unresolved_effect` suppresses false-positive `Leak`, keeping `Unknown`.
    .unknown

/-- Pattern 1: `s = alloc(); s->a = 1; release(s);` (unchecked deref + release). -/
def verdictUncheckedDerefAndRelease (alloc : ReturnNullability)
    (rel : ReleaseNullability) : Verdict :=
  let st := createResource alloc
  let derefVerdict :=
    if scalarMemberStoreResolves st && derefBaseResolves st then .safe else .unknown
  joinVerdict derefVerdict (applyReleaseAndExit st rel)

/-- Pattern 2: `s = alloc(); release(s);` (unchecked release only). -/
def verdictUncheckedReleaseOnly (alloc : ReturnNullability)
    (rel : ReleaseNullability) : Verdict :=
  applyReleaseAndExit (createResource alloc) rel

/-- Pattern 3: `s = alloc(); /* no release */` (leaked allocator result). -/
def verdictUncheckedLeak (alloc : ReturnNullability) : Verdict :=
  exitVerdict (createResource alloc)

/-- Pattern 4: `s = alloc(); if (!s) return; s->a = 1; release(s);`
    (NULL-checked deref + release). -/
def verdictNullCheckedDerefAndRelease (alloc : ReturnNullability)
    (rel : ReleaseNullability) : Verdict :=
  let st := createResource alloc
  let nullArm := exitVerdict (refineNull st)
  let nonNullSt := refineNonNull st
  let nonNullDeref :=
    if scalarMemberStoreResolves nonNullSt && derefBaseResolves nonNullSt then
      .safe
    else
      .unknown
  let nonNullArm := joinVerdict nonNullDeref (applyReleaseAndExit nonNullSt rel)
  joinVerdict nullArm nonNullArm

/-! ## Fail-closed theorems (negative controls) -/

/-- A tracked allocator result (`targetsEmpty = false`, `unknown = false`) is
    never premised non-null under rule 14n / rule 120a. -/
theorem tracked_allocator_result_is_never_premised (alloc : ReturnNullability) :
    premised (toPremiseBinding (createResource alloc)) = false := by
  cases alloc <;> rfl

/-- A `resource_return_owned(nullable)` result refuses a scalar member store
    (`s->a = 1`) without a NULL check. -/
theorem nullable_allocator_store_refuses :
    scalarMemberStoreResolves (createResource .nullable) = false := by
  rfl

/-- A `resource_return_owned(nullable)` result refuses an indirect scalar
    dereference (`s->a`) without a NULL check, even with rule 14n / 120a. -/
theorem nullable_allocator_deref_refuses :
    derefBaseResolves (createResource .nullable) = false := by
  rfl

/-- Dereferencing an unchecked `resource_return_owned(nullable)` result stays
    `Unknown` (never `Safe`), regardless of whether the subsequent release
    callee accepts `nullable` or `nonnull`. -/
theorem nullable_allocator_unchecked_deref_is_unknown (rel : ReleaseNullability) :
    verdictUncheckedDerefAndRelease .nullable rel = .unknown := by
  cases rel <;> rfl

/-- Dereferencing an unchecked `resource_return_owned(nullable)` result is
    never `Safe`. -/
theorem nullable_allocator_unchecked_deref_never_safe (rel : ReleaseNullability) :
    verdictUncheckedDerefAndRelease .nullable rel ≠ .safe := by
  rw [nullable_allocator_unchecked_deref_is_unknown]
  decide

/-- Passing an unchecked `resource_return_owned(nullable)` result to a
    `nonnull` releasing callee (`resource_released(p, nonnull)`) refuses. -/
theorem nullable_allocator_to_nonnull_release_refuses :
    releaseAction (createResource .nullable) .nonnull = .refusedUnknown := by
  rfl

/-- `s = q_nullable_alloc(); q_free(s);` stays `Unknown` (never `Safe`). -/
theorem nullable_allocator_unchecked_nonnull_release_is_unknown :
    verdictUncheckedReleaseOnly .nullable .nonnull = .unknown := by
  rfl

/-- Leaking an unchecked `resource_return_owned(nullable)` result is `Unsafe`
    (`Leak`), never `Safe`. -/
theorem nullable_allocator_leak_is_unsafe :
    verdictUncheckedLeak .nullable = .unsafe_ := by
  rfl

/-- Leaking a `resource_return_owned(nonnull)` result is `Unsafe` (`Leak`). -/
theorem nonnull_allocator_leak_is_unsafe :
    verdictUncheckedLeak .nonnull = .unsafe_ := by
  rfl

/-! ## Positive control theorems -/

/-- On the null arm of `if (!s) return;`, `remove_null_site` leaves no live
    resource to leak. -/
theorem null_arm_leaves_no_live_site (alloc : ReturnNullability) :
    (refineNull (createResource alloc)).live = false := by
  cases alloc <;> rfl

/-- On the non-null arm of `if (!s) return;`, `refineNonNull` clears both
    `mayBeNull` and `nullableSite`. -/
theorem nonnull_arm_clears_nullability (alloc : ReturnNullability) :
    (refineNonNull (createResource alloc)).mayBeNull = false ∧
      (refineNonNull (createResource alloc)).nullableSite = false := by
  cases alloc <;> simp [createResource, refineNonNull]

/-- A NULL-checked `resource_return_owned(nullable)` result dereferenced and
    released certifies `Safe` for both `nonnull` and `nullable` releasers. -/
theorem null_checked_nullable_allocator_is_safe (rel : ReleaseNullability) :
    verdictNullCheckedDerefAndRelease .nullable rel = .safe := by
  cases rel <;> rfl

/-- A `resource_return_owned(nonnull)` result dereferenced without a NULL test
    and released certifies `Safe` for both `nonnull` and `nullable` releasers. -/
theorem nonnull_allocator_unchecked_deref_is_safe (rel : ReleaseNullability) :
    verdictUncheckedDerefAndRelease .nonnull rel = .safe := by
  cases rel <;> rfl

/-! ## Soundness witness -/

/-- Concrete pointer value returned by an allocator: `none` is `NULL`,
    `some addr` is a valid non-null allocation address. -/
abbrev ConcretePtr := Option Nat

/-- Whether `p` is a possible return value of an allocator with contract `alloc`. -/
def possibleReturn : ReturnNullability → ConcretePtr → Prop
  | .nullable, _ => True
  | .nonnull, some _ => True
  | .nonnull, none => False

/-- Dereferencing `p` faults iff `p = none` (`NULL`). -/
def derefFaults (p : ConcretePtr) : Prop :=
  p = none

/-- Soundness witness: a `nullable` allocator can return `NULL` (`none`),
    causing an unguarded dereference to fault, whereas a `nonnull` allocator
    never returns `NULL`. -/
theorem concrete_null_deref_witness :
    (∃ p : ConcretePtr, possibleReturn .nullable p ∧ derefFaults p) ∧
      (∀ p : ConcretePtr, possibleReturn .nonnull p → ¬ derefFaults p) := by
  constructor
  · exact ⟨none, trivial, rfl⟩
  · intro p hp hfault
    rw [derefFaults] at hfault
    subst hfault
    exact hp

end QCore.AliasNonnullAllocatorResults

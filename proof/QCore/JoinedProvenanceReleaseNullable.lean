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

import QCore.CGatewayRefinements
import QCore.ReleaseSitePremises

/-!
# Joined-provenance conditional release nullability boundary
(card `JOINED-PROVENANCE-RELEASE-NULLABLE`)

Formalizes the fail-closed conformance boundary for
`JOINED-PROVENANCE-RELEASE-NULLABLE`: in
`crates/qcore-c-gateway/src/legacy_joined_provenance.rs`,
`release_site` refuses to settle a conditional shallow release whenever either:
1. the released pointer binding may still be null (`pointer.may_be_null`), or
2. the target resource site is in `state.nullable_sites`
   (`SitePremise::NullableSite` in `site_premise_blockers`).

Crucially, this refusal is **fail-closed even when the release contract itself
declares `nullable: true`** (`ResourceParameterMode::Released { nullable: true }`),
and even when joined provenance names the released pointer
(`SitePremise::NotNamedByFacts` does not hold).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`
  (`release_site`, `site_premise_blockers`, `SitePremise::NullableSite`,
  `finish_release`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
  (`AbstractState::nullable_sites`, `refine_pointer_null`,
  `require_live_resource`)
* `proof/QCore/ReleaseSitePremises.lean`
  (`SitePremise`, `Gate`, `blockers`, `settles`,
  `naming_alone_cannot_settle_a_nullable_site`)
* `proof/QCore/CGatewayRefinements.lean`
  (`World`, `guarantees`, `null_guard_excludes_a_conditionally_named_site`,
  `certifies`)

Key invariants proved:
1. **Nullable-site refusal (`SitePremise::NullableSite`):** any site in
   `nullable_sites` is refused by `release_site`, regardless of whether the
   release contract allows null or whether joined provenance names the pointer.
2. **Unguarded-pointer refusal (`pointer.may_be_null`):** any pointer binding
   that may be null is refused before the site premises are even discharged.
3. **Necessity of non-nullity on settling:** settling a conditional shallow
   release implies both `!pointer.may_be_null` and `site ∉ nullable_sites`
   (as well as `namedByFacts`, `live`, and single unknown target).
4. **Verdict monotonicity:** a refused conditional release never certifies
   `Safe`, and even a settled unknown-alias conditional release keeps its
   `UnknownAlias` refusal (`CGatewayRefinements.certifies true _ = false`),
   whereas a known, non-null, guarded conditional release certifies `Safe`.
5. **Concrete operational soundness witnesses:** passing a nullable allocation
   (directly or after joining with a borrowed/null pointer) to a non-nullable
   release without a null guard violates the release precondition on the null
   path, whereas guarding with `if (p)` both preserves the precondition and
   discharges the resource on every path.
-/

namespace QCore.JoinedProvenanceReleaseNullable

open QCore.CGatewayRefinements
open QCore.ReleaseSitePremises

/-! ## `release_site` pointer + contract + site-premise gate -/

/-- Full context observed by `legacy_joined_provenance::release_site` at a
    plain shallow `ContractCall` with one `Released { nullable }` parameter. -/
structure ReleaseSiteContext where
  /-- `pointer.unknown` -/
  pointerUnknown : Bool
  /-- `pointer.may_be_null` -/
  pointerMayBeNull : Bool
  /-- `pointer.targets.len() == 1` -/
  singleTarget : Bool
  /-- `ResourceParameterMode::Released { nullable }` on the callee contract. -/
  contractAllowsNull : Bool
  /-- The seven site premises checked by `site_premise_blockers`. -/
  siteGate : Gate
  deriving DecidableEq, Repr

/-- Exact boolean decision of `legacy_joined_provenance::release_site` once the
    instruction shape and plain-name checks pass:
    `pointer.unknown && !pointer.may_be_null && singleTarget && settles siteGate`.
    Notice `contractAllowsNull` intentionally does **not** weaken the gate. -/
def releaseSiteSettles (ctx : ReleaseSiteContext) : Bool :=
  ctx.pointerUnknown && !ctx.pointerMayBeNull && ctx.singleTarget &&
    ReleaseSitePremises.settles ctx.siteGate

/-- **Nullable-site refusal:** whenever `site ∈ state.nullable_sites`
    (`ctx.siteGate.nullable = true`), `release_site` refuses to settle the
    conditional release. -/
theorem nullable_site_refuses_release (ctx : ReleaseSiteContext)
    (hnull : ctx.siteGate.nullable = true) :
    releaseSiteSettles ctx = false := by
  have hgate : ReleaseSitePremises.settles ctx.siteGate = false :=
    each_premise_alone_refuses .nullableSite ctx.siteGate hnull
  simp [releaseSiteSettles, hgate]

/-- **Fail-closed under nullable release contracts:** even when the release
    contract declares `nullable: true`, the pointer is guarded non-null, and
    joined provenance names the released pointer, a site in `nullable_sites`
    still refuses to settle. -/
theorem nullable_site_refuses_even_for_nullable_release_contract
    (ctx : ReleaseSiteContext)
    (hnull : ctx.siteGate.nullable = true) :
    releaseSiteSettles
      { ctx with
        pointerUnknown := true
        pointerMayBeNull := false
        singleTarget := true
        contractAllowsNull := true
        siteGate := { ctx.siteGate with unnamed := false } } = false := by
  exact nullable_site_refuses_release _ hnull

/-- **Unguarded-pointer refusal:** whenever `pointer.may_be_null = true`,
    `release_site` refuses regardless of `contractAllowsNull` or `siteGate`. -/
theorem unguarded_pointer_refuses_release (ctx : ReleaseSiteContext)
    (hmay : ctx.pointerMayBeNull = true) :
    releaseSiteSettles ctx = false := by
  simp [releaseSiteSettles, hmay]

/-- **Contract-nullability invariance:** toggling `contractAllowsNull` on the
    release contract never changes whether `release_site` settles. -/
theorem release_site_independent_of_contract_nullability
    (ctx : ReleaseSiteContext) (b : Bool) :
    releaseSiteSettles { ctx with contractAllowsNull := b } = releaseSiteSettles ctx := rfl

/-- Whenever `site ∈ state.nullable_sites`, `SitePremise.nullableSite` is
    recorded in `site_premise_blockers`. -/
theorem nullable_site_always_in_blockers (ctx : ReleaseSiteContext)
    (hnull : ctx.siteGate.nullable = true) :
    SitePremise.nullableSite ∈ ReleaseSitePremises.blockers ctx.siteGate :=
  (mem_blockers_iff .nullableSite ctx.siteGate).2 hnull

/-- **Necessity of non-nullity on settling:** if `release_site` settles, then
    the pointer is unknown, single-target, and non-null, and the site is live,
    named by joined provenance, and **not** in `nullable_sites`. -/
theorem settling_requires_nonnull_pointer_and_non_nullable_site
    (ctx : ReleaseSiteContext) (hs : releaseSiteSettles ctx = true) :
    ctx.pointerUnknown = true ∧
    ctx.pointerMayBeNull = false ∧
    ctx.singleTarget = true ∧
    ctx.siteGate.nullable = false ∧
    ctx.siteGate.unnamed = false ∧
    ctx.siteGate.notLive = false := by
  simp only [releaseSiteSettles, Bool.and_eq_true, Bool.not_eq_true'] at hs
  rcases hs with ⟨⟨⟨hunk, hnonnull⟩, hsingle⟩, hsettles⟩
  exact ⟨hunk, hnonnull, hsingle,
    settling_passes_every_premise ctx.siteGate hsettles .nullableSite,
    settling_passes_every_premise ctx.siteGate hsettles .notNamedByFacts,
    settling_passes_every_premise ctx.siteGate hsettles .notLive⟩

/-- Positive non-vacuity witness: an unknown single-target guarded non-null
    pointer whose site passes all seven premises (including `nullable = false`)
    settles cleanly. -/
theorem guarded_non_nullable_site_settles (contractAllowsNull : Bool) :
    releaseSiteSettles
      { pointerUnknown := true
        pointerMayBeNull := false
        singleTarget := true
        contractAllowsNull := contractAllowsNull
        siteGate := ⟨false, false, false, false, false, false, false⟩ } = true := rfl

/-! ## Verdict boundary and unknown-identity preservation -/

/-- Coarse custody verdict for a function under `c.resource.custody.v1`. -/
inductive CustodyVerdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- Verdict of a function whose release of a joined-provenance pointer goes
    through `release_site`:
    * if `releaseSiteSettles ctx = false`, the site stays unsettled (either
      `Unsafe` leak accusation or `Unknown` refusal, never `Safe`);
    * if `releaseSiteSettles ctx = true`, `finish_release` settles the leak
      accusation while preserving the `UnknownAlias` diagnostic whenever
      `ctx.pointerUnknown = true` (`CGatewayRefinements.certifies`). -/
def joinedReleaseVerdict (ctx : ReleaseSiteContext) (leakAccused : Bool) : CustodyVerdict :=
  if releaseSiteSettles ctx then
    if CGatewayRefinements.certifies ctx.pointerUnknown true then .safe else .unknown
  else if leakAccused then
    .«unsafe»
  else
    .unknown

/-- **Fail-closed verdict for nullable sites:** a site in `nullable_sites`
    never certifies `Safe`. -/
theorem nullable_site_never_certifies_safe
    (ctx : ReleaseSiteContext) (leakAccused : Bool)
    (hnull : ctx.siteGate.nullable = true) :
    joinedReleaseVerdict ctx leakAccused ≠ .safe := by
  have href := nullable_site_refuses_release ctx hnull
  simp [joinedReleaseVerdict, href]
  cases leakAccused <;> decide

/-- **Fail-closed verdict for unguarded pointers:** an unguarded (`may_be_null`)
    pointer never certifies `Safe`. -/
theorem unguarded_pointer_never_certifies_safe
    (ctx : ReleaseSiteContext) (leakAccused : Bool)
    (hmay : ctx.pointerMayBeNull = true) :
    joinedReleaseVerdict ctx leakAccused ≠ .safe := by
  have href := unguarded_pointer_refuses_release ctx hmay
  simp [joinedReleaseVerdict, href]
  cases leakAccused <;> decide

/-- **Unknown-identity preservation:** because `release_site` only fires on
    `pointerUnknown = true`, even when it settles the site disposition the
    `UnknownAlias` diagnostic prevents certifying `Safe`. -/
theorem settled_unknown_alias_still_not_safe
    (ctx : ReleaseSiteContext) (leakAccused : Bool) :
    joinedReleaseVerdict ctx leakAccused ≠ .safe := by
  cases hs : releaseSiteSettles ctx with
  | false =>
    simp [joinedReleaseVerdict, hs]
    cases leakAccused <;> decide
  | true =>
    have hreq := settling_requires_nonnull_pointer_and_non_nullable_site ctx hs
    simp [joinedReleaseVerdict, hs, hreq.1, CGatewayRefinements.certifies]

/-- Verdict for a **known** (non-unknown) conditional allocation whose release
    is guarded non-null (standard `require_live_resource` path, not an unknown
    alias): certifies `Safe` iff the pointer is non-null and the site is live
    and non-nullable at the release. -/
def knownConditionalReleaseVerdict
    (pointerMayBeNull : Bool) (siteNullable : Bool) (siteLive : Bool) : CustodyVerdict :=
  if !pointerMayBeNull && !siteNullable && siteLive then .safe else .unknown

/-- **Positive control:** a known non-null guarded conditional release
    certifies `Safe`. -/
theorem guarded_known_nonnull_release_certifies_safe :
    knownConditionalReleaseVerdict false false true = .safe := rfl

/-- **Negative control:** a missing null check (`pointerMayBeNull = true` or
    `siteNullable = true`) before a non-nullable release fails closed to
    `Unknown` (never `Safe`). -/
theorem unguarded_known_nullable_release_fails_closed
    (siteLive : Bool) :
    knownConditionalReleaseVerdict true false siteLive = .unknown ∧
    knownConditionalReleaseVerdict false true siteLive = .unknown ∧
    knownConditionalReleaseVerdict true true siteLive = .unknown := by
  cases siteLive <;> decide

/-! ## Concrete operational soundness witnesses -/

/-- Runtime pointer value in the concrete witness model. -/
inductive PtrVal where
  | nullPtr
  | heapObj (site : Nat)
  | externalObj (id : Nat)
  deriving DecidableEq, Repr

/-- Outcome of executing a release statement on a pointer value. -/
structure ReleaseOutcome where
  /-- Whether a non-null release precondition was violated (passing `NULL`). -/
  preconditionViolated : Bool
  /-- Whether the allocated site `0` remains live (leaked) at function exit. -/
  site0Leaked : Bool
  deriving DecidableEq, Repr

/-- Concrete execution of an **unguarded** non-null release on a nullable
    allocation (`void *p = q_alloc_nullable(); q_free_nonnull(p);`). -/
def runUnguardedNullableAlloc (allocSucceeded : Bool) : ReleaseOutcome :=
  let p : PtrVal := if allocSucceeded then .heapObj 0 else .nullPtr
  let violated := (p == .nullPtr)
  let leaked := allocSucceeded && (p != .heapObj 0)
  { preconditionViolated := violated, site0Leaked := leaked }

/-- Concrete execution of an **unguarded** non-null release on a nullable
    allocation joined with a borrowed/null pointer
    (`void *p = init; if (c) { p = q_alloc_nullable(); } q_free_nonnull(p);`). -/
def runUnguardedJoinedNullableAlloc
    (init : PtrVal) (takeBranch : Bool) (allocSucceeded : Bool) : ReleaseOutcome :=
  let p : PtrVal :=
    if takeBranch then
      if allocSucceeded then .heapObj 0 else .nullPtr
    else
      init
  let violated := (p == .nullPtr)
  let leaked := takeBranch && allocSucceeded && (p != .heapObj 0)
  { preconditionViolated := violated, site0Leaked := leaked }

/-- Concrete execution of a **guarded** non-null release on a conditional
    non-null allocation (`void *p = 0; if (c) { p = q_alloc(); } if (p) { q_free_nonnull(p); }`). -/
def runGuardedConditionalNonnullAlloc (takeBranch : Bool) : ReleaseOutcome :=
  let p : PtrVal := if takeBranch then .heapObj 0 else .nullPtr
  match p with
  | .nullPtr => { preconditionViolated := false, site0Leaked := false }
  | .heapObj _ => { preconditionViolated := false, site0Leaked := false }
  | .externalObj _ => { preconditionViolated := false, site0Leaked := takeBranch }

/-- Concrete execution of a **guarded** non-null release on a nullable
    allocation (`void *p = q_alloc_nullable(); if (p) { q_free_nonnull(p); }`). -/
def runGuardedNullableAlloc (allocSucceeded : Bool) : ReleaseOutcome :=
  let p : PtrVal := if allocSucceeded then .heapObj 0 else .nullPtr
  match p with
  | .nullPtr => { preconditionViolated := false, site0Leaked := false }
  | .heapObj _ => { preconditionViolated := false, site0Leaked := false }
  | .externalObj _ => { preconditionViolated := false, site0Leaked := allocSucceeded }

/-- **Concrete soundness witness 1:** calling a non-nullable release on a
    nullable allocation without a null guard violates the precondition when
    allocation fails (`allocSucceeded = false`). -/
theorem nullable_alloc_unguarded_nonnull_free_violates_precondition :
    (runUnguardedNullableAlloc false).preconditionViolated = true := rfl

/-- **Concrete soundness witness 2:** joining a nullable allocation with a
    null or borrowed pointer and calling a non-nullable release without a guard
    violates the precondition on the null path (both when `init = nullPtr` and
    when the branch allocates `nullPtr`). -/
theorem joined_nullable_alloc_unguarded_violates_precondition :
    (runUnguardedJoinedNullableAlloc .nullPtr false false).preconditionViolated = true ∧
    (runUnguardedJoinedNullableAlloc (.externalObj 1) true false).preconditionViolated = true :=
  ⟨rfl, rfl⟩

/-- **Concrete positive witness 1:** guarded conditional release of a non-null
    allocation never violates the non-null precondition and never leaks on any
    branch. -/
theorem guarded_nonnull_alloc_satisfies_precondition_and_no_leak (takeBranch : Bool) :
    (runGuardedConditionalNonnullAlloc takeBranch).preconditionViolated = false ∧
    (runGuardedConditionalNonnullAlloc takeBranch).site0Leaked = false := by
  cases takeBranch <;> exact ⟨rfl, rfl⟩

/-- **Concrete positive witness 2:** guarded release of a nullable allocation
    never violates the non-null precondition and never leaks on any allocation
    outcome. -/
theorem guarded_nullable_alloc_satisfies_precondition_and_no_leak (allocSucceeded : Bool) :
    (runGuardedNullableAlloc allocSucceeded).preconditionViolated = false ∧
    (runGuardedNullableAlloc allocSucceeded).site0Leaked = false := by
  cases allocSucceeded <;> exact ⟨rfl, rfl⟩

end QCore.JoinedProvenanceReleaseNullable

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
# Callback liveness requirement beside a drop or release (`CALLBACK-REQUIREMENT-BESIDE-DROP`)

Formalizes the fail-closed conformance boundary for card
**CALLBACK-REQUIREMENT-BESIDE-DROP** (found by
`OPENSSL-FREE-SESSION-REMOVE-INVOCATION`; contract specification C04.19,
gateway rules 12n, 13u, 74j):

1. **Requirement folding (`foldRequirement`)** mirrors
   `crates/qcore-c-gateway/src/callback_contracts.rs::fold_requirement`.
   * A candidate's `resource_owned(o, nullable)` requirement on a parameter
     actual is never silently dropped:
     - `Borrowed` folds into `Owned { nullable }`.
     - `Owned`, `Consumed`, `Released`, `Stored` preserve their custody mode
       and tighten nullability (`own && nullable`).
     - `ReleasedIfHeap`, `Out`, and `Removed` have no held object to fold the
       requirement into, returning `none` (`callback-requirement-unfolded`),
       which refuses the call fail-closed.
2. **Beside a reference drop (`referenceDropBesideSlot`)**:
   * When a slot candidate requires `resource_owned(o, ...)` on the dropped
     formal of a reference-family object (`resource_borrowed(o)` +
     `resource_reference_dropped(o, ...)` + `resource_callback_slot_invoked`),
     folding `Borrowed` into `Owned` leaves the reference drop undecided
     (`reference-drop-unheld`), so the call refuses fail-closed (`Unknown`,
     never `Safe`), whether the drop is the last or not.
   * A candidate with a member-path effect refuses (`callback-beside-drop`),
     and a releasing candidate refuses (`callback-effectful`), both `Unknown`
     (never `Safe`).
   * Only a closed set of borrowed/identity candidates certifies `Safe` beside
     a reference drop on a held reference.
3. **Beside or after an ownership release (`releaseBesideSlot`,
   `callbackAfterRelease`)**:
   * Folding `resource_owned(o, nonnull)` into `resource_released(o, nullable)`
     strengthens the release to `Released { nullable := false }`; passing a
     null or already-released object stays strictly non-`Safe`.
   * Invoking a callback requiring `resource_owned(o, nonnull)` *after*
     releasing or dropping the object stays strictly non-`Safe`.
4. **Positive control (`borrowedBeforeRelease`)**:
   * Invoking a contracted borrowed helper (`resource_borrowed(o)`) on the live
     object *before* releasing or dropping it discharges all obligations and
     certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/callback_contracts.rs` (`fold_requirement`,
  `REQUIREMENT_UNFOLDED`, `BESIDE_DROP`, `BESIDE_RELEASE`)
* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (callback requirement
  folding and refusal arms)
* `crates/qcore-c-gateway/tests/callback_requirement_beside_drop.rs`
-/

namespace QCore.CallbackRequirementBesideDrop

/-! ## 1. Parameter custody modes and requirement folding -/

/-- Parameter custody modes matching `ResourceParameterMode`. -/
inductive ParamMode where
  | borrowed
  | owned (nullable : Bool)
  | consumed (nullable : Bool)
  | released (nullable : Bool)
  | stored (nullable : Bool)
  | releasedIfHeap
  | out
  | removed
  deriving DecidableEq, Repr

/-- Exact transcription of `callback_contracts::fold_requirement`:
    folds a candidate's `resource_owned(reqNullable)` requirement into the
    call's parameter custody mode, or returns `none` when no held object
    exists at that position (`callback-requirement-unfolded`). -/
def foldRequirement (mode : ParamMode) (reqNullable : Bool) : Option ParamMode :=
  match mode with
  | .borrowed => some (.owned reqNullable)
  | .owned own => some (.owned (own && reqNullable))
  | .consumed own => some (.consumed (own && reqNullable))
  | .released own => some (.released (own && reqNullable))
  | .stored own => some (.stored (own && reqNullable))
  | .releasedIfHeap => none
  | .out => none
  | .removed => none

/-- Whether a custody mode permits a null pointer actual. -/
def ParamMode.allowsNull : ParamMode → Bool
  | .borrowed => true
  | .owned n => n
  | .consumed n => n
  | .released n => n
  | .stored n => n
  | .releasedIfHeap => true
  | .out => true
  | .removed => true

/-! ## 2. Object state, candidate requirements, and verdicts -/

/-- State of the object at the call site. -/
inductive ObjectState where
  /-- Live and held by the caller (reference count ≥ 1 or live heap handle). -/
  | liveHeld
  /-- Already released or dropped (freed / unheld). -/
  | releasedOrDropped
  /-- Null pointer constant or possibly-null unproven pointer. -/
  | maybeNull
  deriving DecidableEq, Repr

/-- What one candidate in a closed callback slot requires or does to the
    object handed to it. -/
inductive CandidateEffect where
  /-- Borrowed identity (`resource_borrowed(o)`): no liveness requirement
      beyond borrowing, no member effect, no release. -/
  | borrowedIdentity
  /-- Requires the object live (`resource_owned(o, nullable)`). -/
  | requiresOwned (nullable : Bool)
  /-- Member-path state or deferred member reading (`callback-beside-drop` /
      `callback-beside-release`). -/
  | memberEffect
  /-- Releases the object (`resource_released(o, ...)` — `callback-effectful`). -/
  | releasesObject
  deriving DecidableEq, Repr

/-- Four-value verdict slice relevant to callback/drop checking (§L21.2). -/
inductive Verdict where
  | safe
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- Non-`Safe` predicate (every non-Safe verdict stays in the denominator). -/
def Verdict.isNonSafe : Verdict → Bool
  | .safe => false
  | .unknown => true
  | .provisionalUnsafe => true

/-- Specific fail-closed refusal or safety decision at a call site. -/
inductive CallOutcome where
  | certifiedSafe
  | refusedReferenceDropUnheld
  | refusedCallbackBesideDrop
  | refusedCallbackBesideRelease
  | refusedCallbackRequirementUnfolded
  | refusedCallbackEffectful
  | refusedNullOrUnheldRequirement
  | diagnosedUseAfterRelease
  deriving DecidableEq, Repr

/-- Map a call outcome to its §L21.2 verdict. -/
def CallOutcome.toVerdict : CallOutcome → Verdict
  | .certifiedSafe => .safe
  | .refusedReferenceDropUnheld => .unknown
  | .refusedCallbackBesideDrop => .unknown
  | .refusedCallbackBesideRelease => .unknown
  | .refusedCallbackRequirementUnfolded => .unknown
  | .refusedCallbackEffectful => .unknown
  | .refusedNullOrUnheldRequirement => .unknown
  | .diagnosedUseAfterRelease => .provisionalUnsafe

/-! ## 3. Folding and evaluating a slot beside a reference drop -/

/-- Aggregate a candidate list's `requiresOwned` nullability (conservative join:
    `nonnull` dominates `nullable`, matching `*all &= nullable` in
    `legacy_callback_route.rs::require`). -/
def joinedOwnedRequirement (cs : List CandidateEffect) : Option Bool :=
  cs.foldl (fun acc c =>
    match c with
    | .requiresOwned n =>
        match acc with
        | none => some n
        | some prev => some (prev && n)
    | _ => acc) none

/-- Evaluate a reference-dropping call (`resource_borrowed(o)` +
    `resource_reference_dropped(o, dropNullable)` +
    `resource_callback_slot_invoked(o, slot, o)`) over a closed candidate list
    `cs`, object state `obj`, and whether this drop is the last (`_lastDrop`,
    which the call does not decide). -/
def evalReferenceDropBesideSlot
    (obj : ObjectState) (_lastDrop : Bool) (dropNullable : Bool)
    (cs : List CandidateEffect) : CallOutcome :=
  if cs.any (· == .releasesObject) then
    .refusedCallbackEffectful
  else if cs.any (· == .memberEffect) then
    .refusedCallbackBesideDrop
  else
    match joinedOwnedRequirement cs with
    | some reqNullable =>
        -- Folding `Borrowed` with `requiresOwned(reqNullable)` rewrites the
        -- parameter custody mode to `Owned { nullable := reqNullable }`.
        -- On a reference-family object, that leaves the reference drop
        -- undecided (`reference-drop-unheld`), fail-closed `Unknown`.
        match foldRequirement .borrowed reqNullable with
        | some (.owned _) => .refusedReferenceDropUnheld
        | some _ => .refusedReferenceDropUnheld
        | none => .refusedCallbackRequirementUnfolded
    | none =>
        match obj with
        | .liveHeld => .certifiedSafe
        | .maybeNull =>
            if dropNullable then .certifiedSafe else .refusedReferenceDropUnheld
        | .releasedOrDropped => .refusedReferenceDropUnheld

/-- Evaluate a releasing call (`resource_released(o, releaseNullable)` +
    `resource_callback_slot_invoked(o, slot, o)`) over a closed candidate list
    `cs` and object state `obj`. -/
def evalReleaseBesideSlot
    (obj : ObjectState) (releaseNullable : Bool)
    (cs : List CandidateEffect) : CallOutcome :=
  if cs.any (· == .releasesObject) then
    .refusedCallbackEffectful
  else if cs.any (· == .memberEffect) then
    .refusedCallbackBesideRelease
  else
    let effectiveMode :=
      match joinedOwnedRequirement cs with
      | some reqNullable => foldRequirement (.released releaseNullable) reqNullable
      | none => some (.released releaseNullable)
    match effectiveMode with
    | none => .refusedCallbackRequirementUnfolded
    | some m =>
        match obj with
        | .liveHeld => .certifiedSafe
        | .maybeNull =>
            if m.allowsNull then .certifiedSafe else .refusedNullOrUnheldRequirement
        | .releasedOrDropped => .diagnosedUseAfterRelease

/-- Evaluate folding a candidate's `requiresOwned` requirement at an arbitrary
    custody parameter mode (e.g. `out`, `removed`, `releasedIfHeap`). -/
def evalRequirementFoldAtPosition (mode : ParamMode) (reqNullable : Bool) : CallOutcome :=
  match foldRequirement mode reqNullable with
  | none => .refusedCallbackRequirementUnfolded
  | some _ => .certifiedSafe

/-- Evaluate a two-step sequence:
    * `invokeBeforeRelease = true`: invoke a contracted borrowed helper on the
      live object *before* releasing/dropping it.
    * `invokeBeforeRelease = false`: release/drop the object first, then invoke
      a callback requiring `resource_owned(o, nonnull)`. -/
def evalSequence (initial : ObjectState) (invokeBeforeRelease : Bool) : CallOutcome :=
  if invokeBeforeRelease then
    match initial with
    | .liveHeld => .certifiedSafe
    | .maybeNull => .refusedNullOrUnheldRequirement
    | .releasedOrDropped => .diagnosedUseAfterRelease
  else
    -- After releasing/dropping the object, its state is `releasedOrDropped`,
    -- so a subsequent callback requiring `resource_owned(o, nonnull)` fails.
    .diagnosedUseAfterRelease

/-! ## 4. Requirement folding theorems -/

/-- `foldRequirement` never silently drops a requirement back to `Borrowed`. -/
theorem fold_requirement_never_drops_to_borrowed (mode : ParamMode) (reqNullable : Bool)
    {folded : ParamMode} (h : foldRequirement mode reqNullable = some folded) :
    folded ≠ .borrowed := by
  cases mode <;> simp [foldRequirement] at h <;> subst h <;> (intro h'; cases h')

/-- When a candidate requires `nonnull` (`reqNullable = false`), any folded mode
    forbids null (`allowsNull = false`). -/
theorem fold_requirement_nonnull_forbids_null (mode : ParamMode)
    {folded : ParamMode} (h : foldRequirement mode false = some folded) :
    folded.allowsNull = false := by
  cases mode <;> simp [foldRequirement] at h <;> subst h <;> simp [ParamMode.allowsNull]

/-- Folding a requirement into `Borrowed` produces `Owned`. -/
theorem fold_requirement_borrowed_becomes_owned (reqNullable : Bool) :
    foldRequirement .borrowed reqNullable = some (.owned reqNullable) := rfl

/-- Folding a non-null requirement into a nullable release strengthens it to
    a non-null release. -/
theorem fold_requirement_released_strengthens_nonnull :
    foldRequirement (.released true) false = some (.released false) := rfl

/-- Positions holding no object (`releasedIfHeap`, `out`, `removed`) refuse
    folding fail-closed (`none`) rather than dropping the requirement. -/
theorem fold_requirement_unfoldable_positions_return_none (reqNullable : Bool) :
    foldRequirement .releasedIfHeap reqNullable = none ∧
      foldRequirement .out reqNullable = none ∧
      foldRequirement .removed reqNullable = none := by
  simp [foldRequirement]

/-- Every unfoldable position yields `refusedCallbackRequirementUnfolded`
    (`Unknown`, never `Safe`). -/
theorem unfoldable_position_refuses_fail_closed (reqNullable : Bool) :
    (evalRequirementFoldAtPosition .out reqNullable).toVerdict = .unknown ∧
      (evalRequirementFoldAtPosition .removed reqNullable).toVerdict = .unknown ∧
      (evalRequirementFoldAtPosition .releasedIfHeap reqNullable).toVerdict = .unknown := by
  simp [evalRequirementFoldAtPosition, foldRequirement, CallOutcome.toVerdict]

/-! ## 5. Fail-closed refusal beside a reference drop -/

private theorem joined_owned_some_of_mem_aux (cs : List CandidateEffect) (init : Option Bool)
    (hinit : init.isSome = true) :
    (cs.foldl (fun acc c =>
      match c with
      | .requiresOwned n =>
          match acc with
          | none => some n
          | some prev => some (prev && n)
      | _ => acc) init).isSome = true := by
  induction cs generalizing init with
  | nil => exact hinit
  | cons c rest ih =>
      simp only [List.foldl_cons]
      cases c with
      | requiresOwned n =>
          cases init with
          | none => simp at hinit
          | some prev => exact ih (some (prev && n)) rfl
      | borrowedIdentity => exact ih init hinit
      | memberEffect => exact ih init hinit
      | releasesObject => exact ih init hinit

private theorem joined_owned_is_some_of_mem {cs : List CandidateEffect} {n : Bool}
    (hmem : CandidateEffect.requiresOwned n ∈ cs) :
    (joinedOwnedRequirement cs).isSome = true := by
  unfold joinedOwnedRequirement
  induction cs with
  | nil => cases hmem
  | cons c rest ih =>
      simp only [List.foldl_cons]
      rcases List.mem_cons.mp hmem with rfl | htail
      · exact joined_owned_some_of_mem_aux rest (some n) rfl
      · cases c with
        | requiresOwned m => exact joined_owned_some_of_mem_aux rest (some m) rfl
        | borrowedIdentity => exact ih htail
        | memberEffect => exact ih htail
        | releasesObject => exact ih htail

/-- Core theorem for `CALLBACK-REQUIREMENT-BESIDE-DROP`:
    if any candidate in a slot beside a reference drop requires the dropped
    object live (`requiresOwned n`), the call refuses fail-closed (`Unknown`,
    never `Safe`), regardless of object state, drop nullability, or whether
    the drop is the last. -/
theorem requirement_beside_reference_drop_refuses_fail_closed
    (obj : ObjectState) (lastDrop : Bool) (dropNullable : Bool)
    (cs : List CandidateEffect) {n : Bool}
    (hmem : CandidateEffect.requiresOwned n ∈ cs) :
    (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict = .unknown ∧
      (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict ≠ .safe ∧
      (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict.isNonSafe = true := by
  have hsome := joined_owned_is_some_of_mem hmem
  unfold evalReferenceDropBesideSlot
  cases hrel : cs.any (· == .releasesObject)
  · cases hmemEff : cs.any (· == .memberEffect)
    · cases hj : joinedOwnedRequirement cs with
      | none => simp [hj] at hsome
      | some reqN =>
          simp [foldRequirement, CallOutcome.toVerdict, Verdict.isNonSafe]
    · simp [CallOutcome.toVerdict, Verdict.isNonSafe]
  · simp [CallOutcome.toVerdict, Verdict.isNonSafe]

/-- Specifically, when no releasing or member-effect candidate is present,
    a `requiresOwned` candidate beside a reference drop refuses with
    `refusedReferenceDropUnheld` (`reference-drop-unheld`). -/
theorem requirement_only_beside_drop_gives_reference_drop_unheld
    (obj : ObjectState) (lastDrop : Bool) (dropNullable : Bool) (n : Bool) :
    evalReferenceDropBesideSlot obj lastDrop dropNullable [.requiresOwned n] =
      .refusedReferenceDropUnheld := by
  cases n <;> rfl

/-- The reading of a reference drop beside a slot does not depend on whether
    the drop is the last. -/
theorem reference_drop_reading_independent_of_last_drop
    (obj : ObjectState) (dropNullable : Bool) (cs : List CandidateEffect) :
    evalReferenceDropBesideSlot obj true dropNullable cs =
      evalReferenceDropBesideSlot obj false dropNullable cs := rfl

/-- A member-effect candidate beside a reference drop refuses fail-closed
    (`Unknown`, never `Safe`). -/
theorem member_effect_beside_drop_refuses_fail_closed
    (obj : ObjectState) (lastDrop : Bool) (dropNullable : Bool)
    (cs : List CandidateEffect) (hmem : CandidateEffect.memberEffect ∈ cs) :
    (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict = .unknown ∧
      (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict ≠ .safe := by
  have ha : cs.any (· == .memberEffect) = true := List.any_eq_true.mpr ⟨_, hmem, by simp⟩
  unfold evalReferenceDropBesideSlot
  cases cs.any (· == .releasesObject) <;> simp [ha, CallOutcome.toVerdict]

/-- A releasing candidate beside a reference drop refuses fail-closed
    (`Unknown`, never `Safe`). -/
theorem releasing_candidate_beside_drop_refuses_fail_closed
    (obj : ObjectState) (lastDrop : Bool) (dropNullable : Bool)
    (cs : List CandidateEffect) (hmem : CandidateEffect.releasesObject ∈ cs) :
    (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict = .unknown ∧
      (evalReferenceDropBesideSlot obj lastDrop dropNullable cs).toVerdict ≠ .safe := by
  have ha : cs.any (· == .releasesObject) = true := List.any_eq_true.mpr ⟨_, hmem, by simp⟩
  simp [evalReferenceDropBesideSlot, ha, CallOutcome.toVerdict]

/-! ## 6. Fail-closed refusal beside or after an ownership release -/

/-- A non-null `requiresOwned` candidate beside a nullable release on a
    possibly-null object refuses fail-closed (`Unknown`, never `Safe`),
    because requirement folding strengthens `Released true` to `Released false`. -/
theorem nonnull_requirement_beside_nullable_release_on_null_refuses :
    evalReleaseBesideSlot .maybeNull true [.requiresOwned false] =
      .refusedNullOrUnheldRequirement ∧
      (evalReleaseBesideSlot .maybeNull true [.requiresOwned false]).toVerdict = .unknown ∧
      (evalReleaseBesideSlot .maybeNull true [.requiresOwned false]).toVerdict ≠ .safe := by
  decide

/-- Invoking a callback requiring the object live *after* releasing/dropping it
    never certifies `Safe`. -/
theorem callback_after_release_never_safe (initial : ObjectState) :
    (evalSequence initial false).toVerdict ≠ .safe ∧
      (evalSequence initial false).toVerdict.isNonSafe = true := by
  simp [evalSequence, CallOutcome.toVerdict, Verdict.isNonSafe]

/-! ## 7. Positive controls: borrowed callbacks certify `Safe` -/

/-- Positive control 1: a slot beside a reference drop whose candidate is a
    contracted borrowed identity certifies `Safe` on a live held reference,
    whether the drop is the last or not. -/
theorem borrowed_identity_beside_drop_certifies_safe (lastDrop : Bool) (dropNullable : Bool) :
    evalReferenceDropBesideSlot .liveHeld lastDrop dropNullable [.borrowedIdentity] =
      .certifiedSafe ∧
      (evalReferenceDropBesideSlot .liveHeld lastDrop dropNullable [.borrowedIdentity]).toVerdict =
        .safe := by
  cases lastDrop <;> cases dropNullable <;> decide

/-- Positive control 2: invoking a contracted borrowed helper on a live held
    object *before* releasing or dropping it certifies `Safe`. -/
theorem borrowed_helper_before_release_certifies_safe :
    evalSequence .liveHeld true = .certifiedSafe ∧
      (evalSequence .liveHeld true).toVerdict = .safe := by
  decide

/-- Positive control 3: a slot beside a release whose candidate is a contracted
    borrowed identity certifies `Safe` on a live held object. -/
theorem borrowed_identity_beside_release_certifies_safe (releaseNullable : Bool) :
    evalReleaseBesideSlot .liveHeld releaseNullable [.borrowedIdentity] = .certifiedSafe ∧
      (evalReleaseBesideSlot .liveHeld releaseNullable [.borrowedIdentity]).toVerdict = .safe := by
  cases releaseNullable <;> decide

end QCore.CallbackRequirementBesideDrop

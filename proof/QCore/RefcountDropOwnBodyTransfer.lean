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
# Declared reference-drop own-body transfer boundary (`REFCOUNT-DROP-OWN-BODY-TRANSFER`)

Formalizes the fail-closed conformance boundary for card
**REFCOUNT-DROP-OWN-BODY-TRANSFER** (recorded by
`REFCOUNT-REFERENCE-RETURNING-DECLARATIONS`; contract specification §C04.17
"The transfer", gateway rules 13b and 13c):

1. **Reference drop decision table (`decideDrop`)** mirrors
   `crates/qcore-c-gateway/src/reference_count.rs::decide_drop`:
   * Dropping an unbound formal (`Binding.unbound`) refuses fail-closed with
     `reference-drop-unheld` (`DropDecision.refuseUnheld`), never certifying
     `Safe`.
   * Dropping a single held reference (`Binding.family (.known 1) false`) is
     possibly final (`DropDecision.finalDrop`) and transitions an acquired
     family to `Binding.freed`.
   * Dropping a multi-held reference (`held ≥ 2`) decrements the count
     (`DropDecision.decrement`).
   * Dropping past an acquired family's final drop (`Binding.freed`) produces
     `DropDecision.overDrop` (`DoubleRelease`, non-`Safe`).

2. **Declared drop's own body (`analyzeDropOwnBody`)**:
   * Route G starts every function body with `EntryCustody::default()`, so a
     declared drop function's parameter enters as `Binding.unbound` (not an
     incoming owned reference).
   * Consequently, analyzing a declared drop's own body **always** fails closed
     (`Verdict.unknown`, strictly non-`Safe`) regardless of whether the body:
     - calls `q_free(obj)` directly on the unbound formal (`directFreeFormal`),
     - forwards `obj` to another declared drop (`forwardDeclaredDrop`),
     - double-drops `obj` (`doubleForwardDrop`),
     - decrements `obj->refcnt` and calls `q_free(obj)` (`derefAndFreeFormal`),
     - or performs any other unmodeled operation (`unmodeledOp`).
   * In particular, an unmodeled or double-freeing drop body is never silently
     certified `Safe`.

3. **Rule 13c body validation gate (`dropBodyValidatesContract`)**:
   * A declared drop body that merely calls `q_free(obj)` without touching a
     refcount member or forwarding to a declared drop fails rule 13c validation
     (`false`), withdrawing the drop declaration (`references_withdrawn`) so
     callers also fail closed (`Unknown`, never `Safe`).
   * A forwarding drop wrapper (`forwardDeclaredDrop`) or refcount-field drop
     (`derefAndFreeFormal`) validates the contract (`true`) for callers, while
     its own body stays fail-closed `Unknown`.

4. **Caller-side discharge (`analyzeCaller`)**:
   * When the drop contract stands (`withdrawn = false`):
     - Acquiring via `obj_new` and releasing once via declared `obj_put`
       certifies `Verdict.safe`.
     - Acquiring via `obj_new`, keeping (+1) via `obj_keep`, and releasing
       twice via declared `obj_put` certifies `Verdict.safe`.
     - Calling `obj_put` twice on a single acquired reference diagnoses
       `DoubleRelease` (`Verdict.provisionalUnsafe`, non-`Safe`).
     - Omitting `obj_put` on an acquired reference (or dropping only once
       after `obj_keep`) diagnoses `Leak` (`Verdict.provisionalUnsafe`,
       non-`Safe`).
   * When the drop contract is withdrawn (`withdrawn = true`), every caller
     invoking the drop refuses with `reference-withdrawn` (`Verdict.unknown`,
     non-`Safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/reference_count.rs` (`Binding`, `Held`,
  `DropDecision`, `decide_drop`, `UNHELD`)
* `crates/qcore-c-gateway/src/legacy_reference_count.rs` (`apply`, `validated`,
  `settle_clauses`)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`EntryCustody::default`)
* `crates/qcore-c-gateway/tests/refcount_drop_own_body_transfer.rs`
-/

namespace QCore.RefcountDropOwnBodyTransfer

/-! ## 1. Reference binding and drop decision table -/

/-- How many references a family holds on one path (`reference_count::Held`). -/
inductive Held where
  | known (count : Nat)
  | undecided
  deriving DecidableEq, Repr

/-- What a reference drop actual denotes on a path (`reference_count::Binding`). -/
inductive Binding where
  /-- An unrebound formal or untracked local. -/
  | unbound
  /-- A name bound to one live reference family. -/
  | family (held : Held) (handed : Bool)
  /-- Invalidated by a possibly-final drop of a borrowed family. -/
  | invalid
  /-- Invalidated by the last drop of an acquired family. -/
  | freed
  /-- Any other binding (other kind, ambiguous, null, derived). -/
  | other
  deriving DecidableEq, Repr

/-- Decision of one reference drop (`reference_count::DropDecision`). -/
inductive DropDecision where
  | decrement
  | finalDrop
  | overDrop
  | refuseUnheld
  | refuseDropped
  | refuseUndecided
  deriving DecidableEq, Repr

/-- Exact transcription of `reference_count::decide_drop`. -/
def decideDrop : Binding → DropDecision
  | .family (.known 0) false => .refuseUnheld
  | .family (.known 1) false => .finalDrop
  | .family (.known (_ + 2)) false => .decrement
  | .family .undecided _ => .refuseUndecided
  | .invalid => .refuseDropped
  | .freed => .overDrop
  | .family _ true => .refuseUnheld
  | .unbound => .refuseUnheld
  | .other => .refuseUnheld

/-! ## 2. Verdicts (§L21.2) -/

/-- Four-value verdict slice relevant to reference-drop checking (§L21.2). -/
inductive Verdict where
  | safe
  | unknown
  | provisionalUnsafe
  deriving DecidableEq, Repr

/-- Every non-`Safe` verdict stays in the denominator. -/
def Verdict.isNonSafe : Verdict → Bool
  | .safe => false
  | .unknown => true
  | .provisionalUnsafe => true

/-! ## 3. Declared drop's own body under unbound-formal entry -/

/-- Representative body shapes of a function declared `resource_reference_dropped(p)`. -/
inductive DropBodyAction where
  /-- Calls a heap release (`q_free(p)`) directly on the formal without
      touching a refcount member or forwarding to a declared drop. -/
  | directFreeFormal
  /-- Forwards the formal to another declared drop (`obj_drop_inner(p)`). -/
  | forwardDeclaredDrop
  /-- Forwards the formal twice (`obj_drop_inner(p); obj_drop_inner(p);`). -/
  | doubleForwardDrop
  /-- Decrements a refcount member and conditionally frees (`if (--p->refcnt == 0) q_free(p)`). -/
  | derefAndFreeFormal
  /-- Any other unmodeled operation on the formal. -/
  | unmodeledOp
  deriving DecidableEq, Repr

/-- Outcome of analyzing a declared drop's own body in route G. -/
inductive OwnBodyOutcome where
  | refusedReferenceDropUnheld
  | refusedUntrackedRelease
  | refusedUnmodeled
  deriving DecidableEq, Repr

/-- Map an own-body outcome to its §L21.2 verdict. Every arm is fail-closed `unknown`. -/
def OwnBodyOutcome.toVerdict : OwnBodyOutcome → Verdict
  | .refusedReferenceDropUnheld => .unknown
  | .refusedUntrackedRelease => .unknown
  | .refusedUnmodeled => .unknown

/-- Analyze a declared drop's own body when route G starts the body with
    `EntryCustody::default()` (the formal is `Binding.unbound`). -/
def analyzeDropOwnBody (action : DropBodyAction) : OwnBodyOutcome :=
  match action with
  | .directFreeFormal => .refusedUntrackedRelease
  | .forwardDeclaredDrop =>
      match decideDrop .unbound with
      | .refuseUnheld => .refusedReferenceDropUnheld
      | _ => .refusedUnmodeled
  | .doubleForwardDrop =>
      match decideDrop .unbound with
      | .refuseUnheld => .refusedReferenceDropUnheld
      | _ => .refusedUnmodeled
  | .derefAndFreeFormal => .refusedUntrackedRelease
  | .unmodeledOp => .refusedUnmodeled

/-- Rule 13c structural body validation gate (`legacy_reference_count::validated`):
    whether the drop's body touches a refcount member or forwards to a declared
    drop so its contract stands for callers (`true`), or is withdrawn (`false`). -/
def dropBodyValidatesContract : DropBodyAction → Bool
  | .directFreeFormal => false
  | .forwardDeclaredDrop => true
  | .doubleForwardDrop => true
  | .derefAndFreeFormal => true
  | .unmodeledOp => false

/-! ## 4. Caller-side discharge through the declared drop contract -/

/-- Caller-side usage patterns of a reference-counted object acquired via `obj_new`. -/
inductive CallerTrace where
  /-- `obj_new()` followed by one `obj_put(o)` (balanced). -/
  | acquireAndSingleDrop
  /-- `obj_new()` followed by two `obj_put(o)` calls (over-drop). -/
  | acquireAndDoubleDrop
  /-- `obj_new()` with no `obj_put(o)` (leak). -/
  | acquireAndOmitDrop
  /-- `obj_new()`, `obj_keep(o)` (+1), and two `obj_put(o)` calls (balanced). -/
  | acquireKeepAndDoubleDrop
  /-- `obj_new()`, `obj_keep(o)` (+1), and only one `obj_put(o)` (leak). -/
  | acquireKeepAndSingleDrop
  deriving DecidableEq, Repr

/-- Outcome of analyzing a caller through the declared drop contract. -/
inductive CallerOutcome where
  | certifiedSafe
  | diagnosedDoubleRelease
  | diagnosedLeak
  | refusedWithdrawn
  deriving DecidableEq, Repr

/-- Map a caller outcome to its §L21.2 verdict. -/
def CallerOutcome.toVerdict : CallerOutcome → Verdict
  | .certifiedSafe => .safe
  | .diagnosedDoubleRelease => .provisionalUnsafe
  | .diagnosedLeak => .provisionalUnsafe
  | .refusedWithdrawn => .unknown

/-- Execute one drop step on a caller's acquired binding when the drop contract
    stands (`withdrawn = false`). -/
def stepAcquiredDrop (b : Binding) : Binding × Option CallerOutcome :=
  match decideDrop b with
  | .decrement =>
      match b with
      | .family (.known (n + 2)) false => (.family (.known (n + 1)) false, none)
      | _ => (b, none)
  | .finalDrop => (.freed, none)
  | .overDrop => (.freed, some .diagnosedDoubleRelease)
  | .refuseUnheld | .refuseDropped | .refuseUndecided => (b, some .refusedWithdrawn)

/-- Analyze a caller trace against a declared drop whose contract is either
    standing (`withdrawn = false`) or withdrawn by rule 13c (`withdrawn = true`). -/
def analyzeCaller (withdrawn : Bool) (trace : CallerTrace) : CallerOutcome :=
  match trace with
  | .acquireAndOmitDrop =>
      -- Drop is never called; the acquired family is still owed at exit.
      .diagnosedLeak
  | .acquireAndSingleDrop =>
      if withdrawn then .refusedWithdrawn
      else
        let (b1, err1) := stepAcquiredDrop (.family (.known 1) false)
        match err1, b1 with
        | some e, _ => e
        | none, .freed => .certifiedSafe
        | none, _ => .diagnosedLeak
  | .acquireAndDoubleDrop =>
      if withdrawn then .refusedWithdrawn
      else
        let (b1, err1) := stepAcquiredDrop (.family (.known 1) false)
        match err1 with
        | some e => e
        | none =>
            let (_, err2) := stepAcquiredDrop b1
            match err2 with
            | some e => e
            | none => .certifiedSafe
  | .acquireKeepAndDoubleDrop =>
      if withdrawn then .refusedWithdrawn
      else
        let (b1, err1) := stepAcquiredDrop (.family (.known 2) false)
        match err1 with
        | some e => e
        | none =>
            let (b2, err2) := stepAcquiredDrop b1
            match err2, b2 with
            | some e, _ => e
            | none, .freed => .certifiedSafe
            | none, _ => .diagnosedLeak
  | .acquireKeepAndSingleDrop =>
      if withdrawn then .refusedWithdrawn
      else
        let (b1, err1) := stepAcquiredDrop (.family (.known 2) false)
        match err1, b1 with
        | some e, _ => e
        | none, .freed => .certifiedSafe
        | none, _ => .diagnosedLeak

/-! ## 5. Boundary theorems -/

theorem decide_drop_unbound_refuses_unheld :
    decideDrop .unbound = .refuseUnheld := rfl

theorem decide_drop_freed_is_overdrop :
    decideDrop .freed = .overDrop := rfl

theorem decide_drop_single_held_is_final :
    decideDrop (.family (.known 1) false) = .finalDrop := rfl

theorem decide_drop_multi_held_decrements (n : Nat) :
    decideDrop (.family (.known (n + 2)) false) = .decrement := rfl

theorem own_body_direct_free_never_safe :
    (analyzeDropOwnBody .directFreeFormal).toVerdict = .unknown ∧
    (analyzeDropOwnBody .directFreeFormal).toVerdict.isNonSafe = true := by
  exact ⟨rfl, rfl⟩

theorem own_body_forward_drop_refuses_unheld :
    analyzeDropOwnBody .forwardDeclaredDrop = .refusedReferenceDropUnheld ∧
    (analyzeDropOwnBody .forwardDeclaredDrop).toVerdict = .unknown := by
  exact ⟨rfl, rfl⟩

theorem own_body_double_drop_never_safe :
    (analyzeDropOwnBody .doubleForwardDrop).toVerdict.isNonSafe = true := rfl

theorem own_body_any_action_unbound_never_safe (action : DropBodyAction) :
    (analyzeDropOwnBody action).toVerdict = .unknown ∧
    (analyzeDropOwnBody action).toVerdict.isNonSafe = true := by
  cases action <;> exact ⟨rfl, rfl⟩

theorem direct_free_body_withdraws_contract :
    dropBodyValidatesContract .directFreeFormal = false := rfl

theorem withdrawn_drop_caller_never_safe (trace : CallerTrace) :
    (analyzeCaller true trace).toVerdict.isNonSafe = true := by
  cases trace <;> rfl

theorem caller_double_drop_never_safe (withdrawn : Bool) :
    (analyzeCaller withdrawn .acquireAndDoubleDrop).toVerdict.isNonSafe = true := by
  cases withdrawn <;> rfl

theorem caller_omitted_drop_never_safe (withdrawn : Bool) :
    (analyzeCaller withdrawn .acquireAndOmitDrop).toVerdict.isNonSafe = true := by
  cases withdrawn <;> rfl

theorem caller_keep_single_drop_never_safe (withdrawn : Bool) :
    (analyzeCaller withdrawn .acquireKeepAndSingleDrop).toVerdict.isNonSafe = true := by
  cases withdrawn <;> rfl

theorem caller_acquire_and_single_drop_certifies_safe :
    analyzeCaller false .acquireAndSingleDrop = .certifiedSafe ∧
    (analyzeCaller false .acquireAndSingleDrop).toVerdict = .safe := by
  exact ⟨rfl, rfl⟩

theorem caller_acquire_keep_and_double_drop_certifies_safe :
    analyzeCaller false .acquireKeepAndDoubleDrop = .certifiedSafe ∧
    (analyzeCaller false .acquireKeepAndDoubleDrop).toVerdict = .safe := by
  exact ⟨rfl, rfl⟩

/-- Core boundary theorem for `REFCOUNT-DROP-OWN-BODY-TRANSFER`:
    A forwarding drop wrapper validates its contract for callers (certifying a
    balanced caller `Safe`), while analyzing its own body under unbound-formal
    entry stays fail-closed `Unknown` (never silently certifying an unmodeled
    or double-freeing drop body as `Safe`). -/
theorem transfer_asymmetry :
    dropBodyValidatesContract .forwardDeclaredDrop = true ∧
    (analyzeCaller (!dropBodyValidatesContract .forwardDeclaredDrop) .acquireAndSingleDrop).toVerdict = .safe ∧
    (analyzeDropOwnBody .forwardDeclaredDrop).toVerdict = .unknown ∧
    (analyzeDropOwnBody .directFreeFormal).toVerdict = .unknown ∧
    (analyzeCaller (!dropBodyValidatesContract .directFreeFormal) .acquireAndSingleDrop).toVerdict = .unknown := by
  exact ⟨rfl, rfl, rfl, rfl, rfl⟩

end QCore.RefcountDropOwnBodyTransfer

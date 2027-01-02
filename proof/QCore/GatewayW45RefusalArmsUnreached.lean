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
# Card `GATEWAY-W45-REFUSAL-ARMS-UNREACHED`: fail-closed completeness of wave-45 gateway refusal arms (10e, 10d, 5l)

Formalizes the fail-closed soundness and completeness of the wave-45 gateway
refusal arms identified in `stability-reeval-5`:

1. **Rule 10e (`crates/qcore-c-gateway/src/legacy_counted_users.rs`)**:
   ten refusal arms — unattributed counted-user operation (effect or exit call),
   exit no clause covers (undecided or nonzero count), position does not apply
   (`call_effect` on a callee with counted-user clauses in a non-applying
   position), recursive call (`derive_body` cycle), verified through itself
   (`verify_declared` cycle), `PATH_BOUND` exceeded (> 512 paths), direct
   counter write (non-step or unresolved record type), `switch` statement,
   jump or label (`goto`/`case`/`default`/`break`/`continue`/label), and
   unbalanced block.
2. **Rule 10d (`crates/qcore-c-gateway/src/legacy_container_publication.rs`
   and borrowed-identity container-effect guards)**:
   - `Entry::Unnamed` ("projection cannot name"): refuses and withdraws every
     tracked object (`mark_unresolved_effect` on universal pointer).
   - `Container::Other` (local container not shown to outlive the call):
     refuses with container-outlives reason (distinct from nullability
     `UnknownAlias`) and hands on the entry so no false leak is accused.
   - Four borrowed-identity container-effect guards
     (`legacy_member_handoff.rs:525`, `legacy_member_handoff.rs:565`,
     `legacy_member_handoff.rs:804`, `legacy_borrowed_path_local.rs:54`):
     any callee with non-empty `container_effects` is rejected as a pure
     borrowed call.
3. **Rule 5l (`crates/qcore-c-gateway/src/legacy_checked_spec.rs`)**:
   - `Withdrawal::Unreadable`: when retained declaring texts or declared
     premises cannot be classified, every affected specification is withdrawn,
     carries zero standing obligations, and fails closed (`Unknown`, never
     `Safe`).

Paired with:
* `crates/qcore-c-gateway/tests/gateway_w45_refusal_arms_unreached.rs`
* `crates/qcore-c-gateway/tests/refused_call_hand_on.rs`
-/

namespace QCore.GatewayW45RefusalArmsUnreached

/-! ## 1. Verdicts and clause outcomes -/

/-- Conservative four-value-compatible function verdict slice (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Per-clause counted-user verdict (`legacy_counted_users::ClauseVerdict`). -/
inductive ClauseVerdict where
  | held
  | undecided
  | refuted
  deriving DecidableEq, Repr

/-- Join on verdicts (`safe` is identity, `unsafe` dominates `unknown`). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem Verdict.join_comm (a b : Verdict) : a.join b = b.join a := by
  cases a <;> cases b <;> rfl

theorem Verdict.join_assoc (a b c : Verdict) : (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem Verdict.join_non_safe_left (a b : Verdict) (ha : a ≠ .safe) :
    a.join b ≠ .safe := by
  cases a <;> cases b <;> simp [Verdict.join] at ha ⊢

theorem Verdict.join_non_safe_right (a b : Verdict) (hb : b ≠ .safe) :
    a.join b ≠ .safe := by
  rw [Verdict.join_comm]
  exact Verdict.join_non_safe_left b a hb

/-! ## 2. Rule 10e: Counted-user refusal arms -/

/-- The ten wave-45 counted-user refusal arms in `legacy_counted_users.rs`. -/
inductive CountedUserRefusalArm where
  /-- Effect or exit call whose actual at the declared position is not a stable formal. -/
  | unattributedOperation
  /-- Exit not covered by any `resource_user_exit` clause: `nonzero = true` when
      the exit leaves a known nonzero count (refuted), `false` when undecided. -/
  | exitNoClauseCovers (nonzero : Bool)
  /-- `call_effect` invoked on a callee declaring counted-user clauses that
      this position (e.g. a loop body) does not apply. -/
  | positionDoesNotApply
  /-- `derive_body` cycle: `recursive call to <callee>`. -/
  | recursiveCall
  /-- `verify_declared` cycle: `<callee> is verified through itself`. -/
  | verifiedThroughItself
  /-- Path enumeration exceeds `PATH_BOUND` (512 paths). -/
  | pathBoundExceeded
  /-- Direct counter write that is non-step, untracked, or has an unresolved record type. -/
  | directCounterWrite
  /-- `Stmt::Unsupported("a switch")`. -/
  | switchStatement
  /-- `Stmt::Unsupported("a jump or label")` (`goto`, `case`, `default`, `break`, `continue`, label). -/
  | jumpOrLabel
  /-- `Stmt::Unsupported("unbalanced block")`. -/
  | unbalancedBlock
  deriving DecidableEq, Repr

/-- Clause verdict produced by each 10e refusal arm. -/
def countedUserClauseVerdict : CountedUserRefusalArm → ClauseVerdict
  | .exitNoClauseCovers true => .refuted
  | _ => .undecided

/-- Function verdict induced by a counted-user clause verdict. -/
def verdictOfClause : ClauseVerdict → Verdict
  | .held => .safe
  | .undecided => .unknown
  | .refuted => .unsafeVerdict

/-- Function verdict for each 10e refusal arm. -/
def countedUserArmVerdict (arm : CountedUserRefusalArm) : Verdict :=
  verdictOfClause (countedUserClauseVerdict arm)

/-- Every 10e refusal arm never produces `ClauseVerdict.held`. -/
theorem counted_user_refusal_never_held (arm : CountedUserRefusalArm) :
    countedUserClauseVerdict arm ≠ .held := by
  cases arm with
  | exitNoClauseCovers b => cases b <;> decide
  | _ => decide

/-- Every 10e refusal arm fails closed (never `Verdict.safe`). -/
theorem counted_user_refusal_never_safe (arm : CountedUserRefusalArm) :
    countedUserArmVerdict arm ≠ .safe := by
  cases arm with
  | exitNoClauseCovers b => cases b <;> decide
  | _ => decide

/-- A known nonzero count on an uncovered exit refutes the implicit restoration
    clause (`Unsafe`), while an undecided count leaves it `Undecided` (`Unknown`). -/
theorem uncovered_exit_distinguishes_nonzero_and_undecided :
    countedUserArmVerdict (.exitNoClauseCovers true) = .unsafeVerdict ∧
    countedUserArmVerdict (.exitNoClauseCovers false) = .unknown := by
  decide

/-! ## 3. Rule 10d: Container-publication refusal arms & borrowed-identity guards -/

/-- Refusal reason kind emitted by container publication. -/
inductive ContainerRefusalReason where
  | projectionCannotName
  | containerDoesNotOutlive
  | nullabilityUnknownAlias
  deriving DecidableEq, Repr

/-- Outcome of applying a container publication operand. -/
structure ContainerOutcome where
  verdict : Verdict
  unmodeled : Bool
  leaksAccused : Nat
  reason : Option ContainerRefusalReason
  withdrawsAllTracked : Bool
  deriving DecidableEq, Repr

/-- The four borrowed-identity routes carrying a `container_effects.is_empty()` guard. -/
inductive BorrowedIdentityRoute where
  /-- `legacy_member_handoff.rs:525` (`BorrowedCallKind`). -/
  | memberHandoffCallKind
  /-- `legacy_member_handoff.rs:565` (`nothing_released_after` after store). -/
  | memberHandoffAfterStore
  /-- `legacy_member_handoff.rs:804` (`nothing_released_after` after call). -/
  | memberHandoffAfterCall
  /-- `legacy_borrowed_path_local.rs:54` (`is_pure_borrowed_call`). -/
  | borrowedPathLocalPureCall
  deriving DecidableEq, Repr

/-- Whether a borrowed-identity route admits a callee as pure borrowed. -/
def borrowedRouteAdmits (_route : BorrowedIdentityRoute)
    (allParamsBorrowed : Bool) (hasContainerEffects : Bool) : Bool :=
  allParamsBorrowed && !hasContainerEffects

/-- Every borrowed-identity route rejects any callee with non-empty `container_effects`. -/
theorem borrowed_identity_guards_reject_container_effects
    (route : BorrowedIdentityRoute) (allParamsBorrowed : Bool) :
    borrowedRouteAdmits route allParamsBorrowed true = false := by
  cases route <;> cases allParamsBorrowed <;> rfl

/-- Container-publication refusal arms in `legacy_container_publication.rs`. -/
inductive ContainerPublicationRefusalArm where
  /-- `Entry::Unnamed(spelling)` -> `refuse(..., None, ...)` withdraws all tracked objects. -/
  | projectionCannotName
  /-- `Container::Other(spelling)` with non-null entry -> refuses for local
      container (not nullability) and hands on the entry with zero leaks. -/
  | localContainerNotOutliving
  /-- Any of the four borrowed-identity container-effect guards rejecting a
      callee with `hasContainerEffects = true`. -/
  | borrowedIdentityGuard (route : BorrowedIdentityRoute)
  deriving DecidableEq, Repr

/-- Result of a container-publication refusal arm. -/
def containerPublicationOutcome : ContainerPublicationRefusalArm → ContainerOutcome
  | .projectionCannotName =>
      { verdict := .unknown
      , unmodeled := true
      , leaksAccused := 0
      , reason := some .projectionCannotName
      , withdrawsAllTracked := true }
  | .localContainerNotOutliving =>
      { verdict := .unknown
      , unmodeled := true
      , leaksAccused := 0
      , reason := some .containerDoesNotOutlive
      , withdrawsAllTracked := false }
  | .borrowedIdentityGuard _ =>
      { verdict := .unknown
      , unmodeled := true
      , leaksAccused := 0
      , reason := none
      , withdrawsAllTracked := false }

/-- Every 10d refusal arm fails closed (`verdict = .unknown`, never `.safe`). -/
theorem container_publication_refusal_never_safe (arm : ContainerPublicationRefusalArm) :
    (containerPublicationOutcome arm).verdict ≠ .safe := by
  cases arm with
  | borrowedIdentityGuard r => cases r <;> decide
  | _ => decide

/-- `Entry::Unnamed` ("projection cannot name") sets `unmodeled = true`,
    withdraws all tracked objects, accuses zero leaks, and yields `Unknown`. -/
theorem projection_cannot_name_withdraws_all_tracked :
    let o := containerPublicationOutcome .projectionCannotName
    o.verdict = .unknown ∧ o.unmodeled = true ∧ o.withdrawsAllTracked = true ∧ o.leaksAccused = 0 := by
  decide

/-- Local-container publication refusal with a non-null entry refuses for
    `containerDoesNotOutlive` (never `nullabilityUnknownAlias`), hands on the
    entry with zero leaks, and yields `Unknown` (never `Unsafe` or `Safe`). -/
theorem local_container_refusal_is_not_nullability :
    let o := containerPublicationOutcome .localContainerNotOutliving
    o.verdict = .unknown ∧
    o.leaksAccused = 0 ∧
    o.reason = some .containerDoesNotOutlive ∧
    o.reason ≠ some .nullabilityUnknownAlias := by
  decide

/-! ## 4. Rule 5l: Checked-specification `Withdrawal::Unreadable` -/

/-- Checked-specification withdrawal reasons (`legacy_checked_spec::Withdrawal`). -/
inductive CheckedSpecWithdrawal where
  | unreadable
  | noBody
  | externalInline
  | recursive
  | notEstablished
  | premiseNotAdmitted
  deriving DecidableEq, Repr

/-- Outcome of settling a checked specification environment. -/
structure CheckedSpecSettlement where
  allWithdrawn : Bool
  standingObligationsEmpty : Bool
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Settlement when `declared_checked_specifications` or `premise_settlement`
    cannot classify the retained declaring texts (`Withdrawal::Unreadable`). -/
def settleCheckedSpec (textsReadable : Bool) (premisesReadable : Bool)
    (bodyEstablishes : Bool) : CheckedSpecSettlement :=
  if !textsReadable || !premisesReadable then
    { allWithdrawn := true
    , standingObligationsEmpty := true
    , verdict := .unknown }
  else if bodyEstablishes then
    { allWithdrawn := false
    , standingObligationsEmpty := false
    , verdict := .safe }
  else
    { allWithdrawn := true
    , standingObligationsEmpty := true
    , verdict := .unknown }

/-- Unreadable declaring texts withdraw every specification, drop all standing
    obligations, and fail closed to `Unknown` regardless of body validity. -/
theorem checked_spec_unreadable_texts_fails_closed
    (premisesReadable bodyEstablishes : Bool) :
    let s := settleCheckedSpec false premisesReadable bodyEstablishes
    s.allWithdrawn = true ∧ s.standingObligationsEmpty = true ∧ s.verdict = .unknown := by
  cases premisesReadable <;> cases bodyEstablishes <;> decide

/-- Unreadable declared premises withdraw every checked specification, drop all
    standing obligations, and fail closed to `Unknown` regardless of body validity. -/
theorem checked_spec_unreadable_premises_fails_closed
    (textsReadable bodyEstablishes : Bool) :
    let s := settleCheckedSpec textsReadable false bodyEstablishes
    s.allWithdrawn = true ∧ s.standingObligationsEmpty = true ∧ s.verdict = .unknown := by
  cases textsReadable <;> cases bodyEstablishes <;> decide

/-! ## 5. Unified wave-45 refusal-arm completeness -/

/-- Union of all wave-45 gateway refusal arms covered by card
    `GATEWAY-W45-REFUSAL-ARMS-UNREACHED`. -/
inductive W45RefusalArm where
  | rule10e (arm : CountedUserRefusalArm)
  | rule10d (arm : ContainerPublicationRefusalArm)
  | rule5lUnreadableTexts
  | rule5lUnreadablePremises
  deriving DecidableEq, Repr

/-- Verdict produced by any wave-45 refusal arm. -/
def w45ArmVerdict : W45RefusalArm → Verdict
  | .rule10e arm => countedUserArmVerdict arm
  | .rule10d arm => (containerPublicationOutcome arm).verdict
  | .rule5lUnreadableTexts => (settleCheckedSpec false true true).verdict
  | .rule5lUnreadablePremises => (settleCheckedSpec true false true).verdict

/-- Main completeness theorem: every wave-45 gateway refusal arm across rules
    10e, 10d, and 5l fails closed (never `Verdict.safe`), and joining it with
    any surrounding context preserves non-`Safe`. -/
theorem gateway_w45_refusal_arms_fail_closed_complete
    (arm : W45RefusalArm) (contextVerdict : Verdict) :
    w45ArmVerdict arm ≠ .safe ∧
    (w45ArmVerdict arm).join contextVerdict ≠ .safe := by
  have h : w45ArmVerdict arm ≠ .safe := by
    cases arm with
    | rule10e a => exact counted_user_refusal_never_safe a
    | rule10d a => exact container_publication_refusal_never_safe a
    | rule5lUnreadableTexts => decide
    | rule5lUnreadablePremises => decide
  exact ⟨h, Verdict.join_non_safe_left _ _ h⟩

end QCore.GatewayW45RefusalArmsUnreached

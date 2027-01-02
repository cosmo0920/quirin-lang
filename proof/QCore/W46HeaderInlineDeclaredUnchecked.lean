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
# Card `W46-HEADER-INLINE-DECLARED-UNCHECKED`: premise distinction between trusted header declarations and body-checked `static inline` definitions

Formalizes the standing and fail-closed settlement distinction between:

1. **Trusted-assumption header declarations** (no `requires resource_body_checked;`,
   gateway constraint 10j — e.g. `mk_utils_libc_error`, `rd_atomic32_get`,
   `rd_file_read`, `rd_atomic64_get`, `rd_atomic64_add`, and
   `librdkafka/header_inlines.qv`), which remain an unchecked premise when no
   analysed unit validates the header body, yet still fail closed when an
   including unit's body contradicts or refutes them (§C06.4, `ModeGate`);
2. **Body-checked specifications** (`requires resource_body_checked;`, §C06.3,
   `crates/qcore-c-gateway/src/legacy_checked_spec.rs`), which never rest on an
   unchecked premise and fail closed whenever the `static inline` body is
   absent, unmodeled, leaking, recursive, refuted, contradicted, or a
   non-`static` `inline` definition (C11 6.7.4p7);
3. **Undeclared `static inline` helpers** (W4 bottom-up summary derivation,
   `crates/qcore-c-gateway/src/legacy_callee_scope.rs` and `legacy_summary.rs`),
   which discharge callers only when an internal-linkage `static inline` body
   validates in the analysed unit.

Paired with:
* `crates/qcore-c-gateway/src/legacy_checked_spec.rs`
  (`checked_spec::settle`, `Withdrawal::NoBody`, `Withdrawal::ExternalInline`,
  `Withdrawal::Recursive`, `Withdrawal::NotEstablished`),
* `crates/qcore-c-gateway/src/legacy_declared_modes.rs`
  (`ModeGate::apply`, `ModeOutcome`, `ModeRefusal`),
* `crates/qcore-c-gateway/src/legacy_refuted_contract.rs`
  (`refuted_contract::settle`, `CONTRACT_REFUTED_BY_BODY`),
* `crates/qcore-c-gateway/src/legacy_callee_scope.rs`
  (`has_internal_linkage`, `is_external_inline_definition`),
* `crates/qcore-c-gateway/tests/w46_header_inline_declared_unchecked.rs`
  (LLP64-safe integration test with positive and negative controls).
-/

namespace QCore.W46HeaderInlineDeclaredUnchecked

/-! ## 1. Declaration kinds and header body states -/

/-- How a header callee is declared in the contract environment. -/
inductive DeclarationKind where
  /-- Declared contract without `requires resource_body_checked;` (trusted premise, 10j). -/
  | trustedAssumption
  /-- Declared contract with `requires resource_body_checked;` (§C06.3 specification). -/
  | bodyCheckedSpec
  /-- No declared contract; relies solely on W4 bottom-up body derivation. -/
  | undeclared
  deriving DecidableEq, Repr

/-- What the analysed translation unit observes for the header callee's body. -/
inductive HeaderBodyState where
  /-- No definition of the callee is in this unit's derivation scope. -/
  | absent
  /-- `static inline` (internal linkage, C11 6.2.2p3) body validated by W4.
      `agrees = true` means exact custody projection match;
      `agrees = false` with `nullabilityOnly = true` means a nullability-only
      refinement (`ModeOutcome::Disagreed`);
      `agrees = false` with `nullabilityOnly = false` means a custody duty or
      non-nullability refinement contradiction (`ModeOutcome::Contradicted`). -/
  | staticInlineValidated (agrees : Bool) (nullabilityOnly : Bool)
  /-- `static inline` body in scope whose body is outside the W4 projection
      (e.g. `__atomic_load_n` builtin); W4 publishes no summary.
      `unreadBase = true` means it reaches an unread member base
      (`ModeRefusal::UnreadBaseNoSummary`). -/
  | staticInlineUnmodeled (unreadBase : Bool)
  /-- `static inline` body in scope that leaks a resource (reports `Unsafe`,
      publishes no W4 summary). -/
  | staticInlineLeaking
  /-- Header callee whose declaration is refuted by its body (counted-user,
      container clause, or cross-unit refutation table, §C06.4). -/
  | staticInlineRefuted
  /-- `static inline` body in a recursive component of the unit. -/
  | staticInlineRecursive
  /-- Non-`static` `inline` definition (C11 6.7.4p7): calls may invoke an
      external definition in another translation unit instead. -/
  | externalInline
  deriving DecidableEq, Repr

/-! ## 2. Withdrawal reasons, premise standing, and verdicts -/

/-- Why a header declaration is withdrawn at caller sites. -/
inductive WithdrawalReason where
  | noBody
  | externalInline
  | recursive
  | notEstablished
  | modeContradiction
  | unreadBaseNoSummary
  | refutedByBody
  deriving DecidableEq, Repr

/-- Effective standing of a header callee's contract at caller sites in a unit. -/
inductive PremiseStanding where
  /-- Backed by a validated internal-linkage `static inline` body in this unit. -/
  | bodyCheckedVerified
  /-- Standing rests on an unchecked trusted-assumption declaration pinned to
      header text (no validated body established it in this unit). -/
  | uncheckedTrustedPremise
  /-- Declaration withdrawn / held; callers cannot rely on the declaration. -/
  | withdrawn (reason : WithdrawalReason)
  /-- No declaration and no validated W4 summary. -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Conservative analysis verdict for a caller function. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Resolve the standing of a header callee in one translation unit.
    Models the composition of `checked_spec::settle`, `ModeGate::apply`,
    `refuted_contract::settle`, and W4 derivation in `legacy_c.rs`. -/
def resolveStanding : DeclarationKind → HeaderBodyState → PremiseStanding
  | .trustedAssumption, .absent =>
      .uncheckedTrustedPremise
  | .trustedAssumption, .staticInlineValidated true _ =>
      .bodyCheckedVerified
  | .trustedAssumption, .staticInlineValidated false true =>
      .uncheckedTrustedPremise
  | .trustedAssumption, .staticInlineValidated false false =>
      .withdrawn .modeContradiction
  | .trustedAssumption, .staticInlineUnmodeled false =>
      .uncheckedTrustedPremise
  | .trustedAssumption, .staticInlineUnmodeled true =>
      .withdrawn .unreadBaseNoSummary
  | .trustedAssumption, .staticInlineLeaking =>
      .uncheckedTrustedPremise
  | .trustedAssumption, .staticInlineRefuted =>
      .withdrawn .refutedByBody
  | .trustedAssumption, .staticInlineRecursive =>
      .uncheckedTrustedPremise
  | .trustedAssumption, .externalInline =>
      .uncheckedTrustedPremise
  | .bodyCheckedSpec, .absent =>
      .withdrawn .noBody
  | .bodyCheckedSpec, .staticInlineValidated true _ =>
      .bodyCheckedVerified
  | .bodyCheckedSpec, .staticInlineValidated false _ =>
      .withdrawn .notEstablished
  | .bodyCheckedSpec, .staticInlineUnmodeled _ =>
      .withdrawn .notEstablished
  | .bodyCheckedSpec, .staticInlineLeaking =>
      .withdrawn .notEstablished
  | .bodyCheckedSpec, .staticInlineRefuted =>
      .withdrawn .refutedByBody
  | .bodyCheckedSpec, .staticInlineRecursive =>
      .withdrawn .recursive
  | .bodyCheckedSpec, .externalInline =>
      .withdrawn .externalInline
  | .undeclared, .staticInlineValidated _ _ =>
      .bodyCheckedVerified
  | .undeclared, _ =>
      .uncontracted

/-- Whether caller safety rests on an unchecked trusted premise. -/
def requiresUncheckedPremise : PremiseStanding → Bool
  | .uncheckedTrustedPremise => true
  | _ => false

/-- Whether the standing discharges a caller call site (as opposed to refusing). -/
def dischargesCaller : PremiseStanding → Bool
  | .bodyCheckedVerified => true
  | .uncheckedTrustedPremise => true
  | .withdrawn _ => false
  | .uncontracted => false

/-- Verdict of a caller that invokes the header callee, given whether the caller
    respects the contract's custody obligations (`callerWellBehaved`). -/
def callerVerdict (callerWellBehaved : Bool) (standing : PremiseStanding) : Verdict :=
  match standing with
  | .bodyCheckedVerified => if callerWellBehaved then .safe else .unsafe_
  | .uncheckedTrustedPremise => if callerWellBehaved then .safe else .unsafe_
  | .withdrawn _ => .unknown
  | .uncontracted => .unknown

/-! ## 3. Core premise-distinction and fail-closed theorems -/

/-- A `requires resource_body_checked;` specification never rests on an unchecked
    trusted premise, regardless of what header body the unit carries. -/
theorem body_checked_never_rests_on_unchecked_premise (b : HeaderBodyState) :
    requiresUncheckedPremise (resolveStanding .bodyCheckedSpec b) = false := by
  cases b with
  | staticInlineValidated agrees _ =>
    cases agrees <;> rfl
  | absent => rfl
  | staticInlineUnmodeled _ => rfl
  | staticInlineLeaking => rfl
  | staticInlineRefuted => rfl
  | staticInlineRecursive => rfl
  | externalInline => rfl

/-- An undeclared `static inline` helper never rests on an unchecked premise. -/
theorem undeclared_never_rests_on_unchecked_premise (b : HeaderBodyState) :
    requiresUncheckedPremise (resolveStanding .undeclared b) = false := by
  cases b <;> simp [resolveStanding, requiresUncheckedPremise]

/-- When a header body is absent, `requires resource_body_checked;` withdraws
    with `noBody` and every caller fails closed to `Unknown`. -/
theorem body_checked_absent_fails_closed (wb : Bool) :
    resolveStanding .bodyCheckedSpec .absent = .withdrawn .noBody ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec .absent) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- A non-`static` `inline` body (C11 6.7.4p7) never establishes
    `requires resource_body_checked;` and callers fail closed to `Unknown`. -/
theorem body_checked_external_inline_fails_closed (wb : Bool) :
    resolveStanding .bodyCheckedSpec .externalInline = .withdrawn .externalInline ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec .externalInline) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- An unmodeled `static inline` body (such as an `__atomic_*` builtin) fails
    closed under `requires resource_body_checked;`. -/
theorem body_checked_unmodeled_fails_closed (ub wb : Bool) :
    resolveStanding .bodyCheckedSpec (.staticInlineUnmodeled ub) = .withdrawn .notEstablished ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec (.staticInlineUnmodeled ub)) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- A leaking `static inline` body fails closed for callers under
    `requires resource_body_checked;`. -/
theorem body_checked_leaking_fails_closed (wb : Bool) :
    resolveStanding .bodyCheckedSpec .staticInlineLeaking = .withdrawn .notEstablished ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec .staticInlineLeaking) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- A refuted header declaration fails closed for callers under
    `requires resource_body_checked;`. -/
theorem body_checked_refuted_fails_closed (wb : Bool) :
    resolveStanding .bodyCheckedSpec .staticInlineRefuted = .withdrawn .refutedByBody ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec .staticInlineRefuted) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- A recursive `static inline` body fails closed under
    `requires resource_body_checked;`. -/
theorem body_checked_recursive_fails_closed (wb : Bool) :
    resolveStanding .bodyCheckedSpec .staticInlineRecursive = .withdrawn .recursive ∧
    callerVerdict wb (resolveStanding .bodyCheckedSpec .staticInlineRecursive) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- Exact characterization: `requires resource_body_checked;` discharges callers
    if and only if the unit carries an internal-linkage `static inline` body
    that validated and agreed with the specification. -/
theorem body_checked_discharges_iff_validated_agreeing_static_inline (b : HeaderBodyState) :
    dischargesCaller (resolveStanding .bodyCheckedSpec b) = true ↔
      ∃ nu, b = .staticInlineValidated true nu := by
  cases b with
  | staticInlineValidated agrees nu =>
    cases agrees
    · simp [resolveStanding, dischargesCaller]
    · simp [resolveStanding, dischargesCaller]
  | absent => simp [resolveStanding, dischargesCaller]
  | staticInlineUnmodeled _ => simp [resolveStanding, dischargesCaller]
  | staticInlineLeaking => simp [resolveStanding, dischargesCaller]
  | staticInlineRefuted => simp [resolveStanding, dischargesCaller]
  | staticInlineRecursive => simp [resolveStanding, dischargesCaller]
  | externalInline => simp [resolveStanding, dischargesCaller]

/-! ## 4. Trusted-assumption header declarations: unchecked premise vs refutation -/

/-- Even under a trusted-assumption declaration, a `static inline` body that
    validates to a contradicting custody mode withdraws the declaration and
    forces callers to `Unknown`. -/
theorem trusted_contradicted_fails_closed (wb : Bool) :
    resolveStanding .trustedAssumption (.staticInlineValidated false false) =
      .withdrawn .modeContradiction ∧
    callerVerdict wb (resolveStanding .trustedAssumption (.staticInlineValidated false false)) =
      .unknown := by
  simp [resolveStanding, callerVerdict]

/-- Even under a trusted-assumption declaration, a refuted body forces callers
    to `Unknown`. -/
theorem trusted_refuted_fails_closed (wb : Bool) :
    resolveStanding .trustedAssumption .staticInlineRefuted = .withdrawn .refutedByBody ∧
    callerVerdict wb (resolveStanding .trustedAssumption .staticInlineRefuted) = .unknown := by
  simp [resolveStanding, callerVerdict]

/-- Under a trusted-assumption declaration, an unmodeled `static inline` body
    that reads a member through an unread base withdraws (`UnreadBaseNoSummary`). -/
theorem trusted_unread_base_fails_closed (wb : Bool) :
    resolveStanding .trustedAssumption (.staticInlineUnmodeled true) =
      .withdrawn .unreadBaseNoSummary ∧
    callerVerdict wb (resolveStanding .trustedAssumption (.staticInlineUnmodeled true)) =
      .unknown := by
  simp [resolveStanding, callerVerdict]

/-- Under a trusted-assumption declaration, an absent body or an unmodeled
    builtin-only body (such as `rd_atomic32_get`) remains an unchecked trusted
    premise — not body-checked verification. -/
theorem trusted_absent_and_builtin_remain_unchecked_premises :
    resolveStanding .trustedAssumption .absent = .uncheckedTrustedPremise ∧
    resolveStanding .trustedAssumption (.staticInlineUnmodeled false) = .uncheckedTrustedPremise := by
  simp [resolveStanding]

/-- Monotone dominance: every header body state that discharges under
    `bodyCheckedSpec` also verifies as `bodyCheckedVerified` under
    `trustedAssumption`, while `bodyCheckedSpec` strictly refuses the unchecked
    premise states (`absent`, `staticInlineUnmodeled false`,
    `staticInlineLeaking`, `externalInline`). -/
theorem trusted_vs_body_checked_strict_dominance :
    (∀ b, dischargesCaller (resolveStanding .bodyCheckedSpec b) = true →
        resolveStanding .trustedAssumption b = .bodyCheckedVerified) ∧
    (resolveStanding .trustedAssumption .absent = .uncheckedTrustedPremise ∧
        dischargesCaller (resolveStanding .bodyCheckedSpec .absent) = false) ∧
    (resolveStanding .trustedAssumption (.staticInlineUnmodeled false) = .uncheckedTrustedPremise ∧
        dischargesCaller (resolveStanding .bodyCheckedSpec (.staticInlineUnmodeled false)) = false) ∧
    (resolveStanding .trustedAssumption .staticInlineLeaking = .uncheckedTrustedPremise ∧
        dischargesCaller (resolveStanding .bodyCheckedSpec .staticInlineLeaking) = false) ∧
    (resolveStanding .trustedAssumption .externalInline = .uncheckedTrustedPremise ∧
        dischargesCaller (resolveStanding .bodyCheckedSpec .externalInline) = false) := by
  refine ⟨?_, by simp [resolveStanding, dischargesCaller],
    by simp [resolveStanding, dischargesCaller],
    by simp [resolveStanding, dischargesCaller],
    by simp [resolveStanding, dischargesCaller]⟩
  intro b hb
  rcases (body_checked_discharges_iff_validated_agreeing_static_inline b).mp hb with ⟨nu, rfl⟩
  rfl

/-- Master soundness theorem for card `W46-HEADER-INLINE-DECLARED-UNCHECKED`:
    1. `bodyCheckedSpec` never relies on an unchecked premise.
    2. `bodyCheckedSpec` discharges a caller iff an internal-linkage
       `static inline` body validated and agreed with the contract.
    3. Any contradicted or refuted header body fails closed (`Unknown`) for
       callers under both `trustedAssumption` and `bodyCheckedSpec`.
    4. Absent and unmodeled builtin-only header bodies are distinguished as
       `uncheckedTrustedPremise` under `trustedAssumption` and withdrawn
       (`Unknown`) under `bodyCheckedSpec`. -/
theorem premise_distinction_soundness :
    (∀ b, requiresUncheckedPremise (resolveStanding .bodyCheckedSpec b) = false) ∧
    (∀ b, dischargesCaller (resolveStanding .bodyCheckedSpec b) = true ↔
        ∃ nu, b = .staticInlineValidated true nu) ∧
    (∀ k wb, k ≠ .undeclared →
        callerVerdict wb (resolveStanding k (.staticInlineValidated false false)) = .unknown ∧
        callerVerdict wb (resolveStanding k .staticInlineRefuted) = .unknown) ∧
    (resolveStanding .trustedAssumption .absent = .uncheckedTrustedPremise ∧
     resolveStanding .trustedAssumption (.staticInlineUnmodeled false) = .uncheckedTrustedPremise ∧
     ∀ wb, callerVerdict wb (resolveStanding .bodyCheckedSpec .absent) = .unknown ∧
           callerVerdict wb (resolveStanding .bodyCheckedSpec (.staticInlineUnmodeled false)) = .unknown) := by
  refine ⟨body_checked_never_rests_on_unchecked_premise,
    body_checked_discharges_iff_validated_agreeing_static_inline, ?_, ?_⟩
  · intro k wb hk
    cases k with
    | trustedAssumption => simp [resolveStanding, callerVerdict]
    | bodyCheckedSpec => simp [resolveStanding, callerVerdict]
    | undeclared => exact absurd rfl hk
  · simp [resolveStanding, callerVerdict]

end QCore.W46HeaderInlineDeclaredUnchecked

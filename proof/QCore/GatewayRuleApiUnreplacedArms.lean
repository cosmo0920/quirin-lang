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
# Registry-backed arm switches replace compile-time constants (card `GATEWAY-RULE-API-UNREPLACED-ARMS`)

Formalizes the conformance and parity properties for replacing the remaining
compile-time arm constants in `qcore-c-gateway`:

* `ENUM_ARM` (card `W47-ACCESS-PATH-POSITIONS` step B, rule `10k(4)` in
  `crates/qcore-c-gateway/src/typed_access_path.rs`) → `enum_arm()` backed by
  registry rule `10k`;
* `ADDRESS_ARM`, `SCOPE_MATCH`, `ANONYMOUS_ENUM_ARM`
  (`crates/qcore-c-gateway/src/typed_position_shapes.rs`) and
  `RETURN_CONNECTIVES` (`crates/qcore-c-gateway/src/legacy_typed_residuals.rs`)
  (card `W47-ACCESS-PATH-POSITION-RESIDUALS`, all four parts of rule `10n`) →
  `rule_10n_arm()` backed by registry rule `10n`.

Proves:
1. **Identity equivalence**: with no rules switched off (`QCORE_GATEWAY_RULES_OFF`
   empty), every replaced arm's runtime registry switch evaluates identically to
   the former compile-time `true` constant, preserving every admission and verdict.
2. **Fail-closed disabling**: switching off `10k` disables `enumArm`, switching
   off `10n` atomically disables all four `10n` arms, and a refused switch list
   (unknown id, malformed element, or hold named) disables every switchable arm.
   In every case, disabling only removes admissions and never flips `Unknown` to
   `Safe` (monotone in the four-value verdict lattice `Safe < Pending < Unknown < Unsafe`).
3. **Rule independence**: switching off `10k` leaves all four `10n` arms enabled,
   switching off `10n` leaves `10k`'s `enumArm` enabled, and switching off an
   unrelated rule leaves both `10k` and `10n` enabled.
4. **Hold preservation**: a non-switchable hold (`32a`) remains enabled under
   every switch-list state, including a refused list.

Corresponds to:
* `crates/gateway-rules/registry.toml` (rows `10k` and `10n`)
* `crates/qcore-c-gateway/src/gateway_rule_registry.rs` (generated)
* `crates/qcore-c-gateway/src/gateway_rules.rs` (`enabled`, `effective_off`)
* `crates/qcore-c-gateway/src/typed_access_path.rs` (`enum_arm`)
* `crates/qcore-c-gateway/src/typed_position_shapes.rs` (`rule_10n_arm`)
* `crates/qcore-c-gateway/src/legacy_typed_residuals.rs` (`typed_connective_return`)
* `crates/qcore-c-gateway/tests/gateway_rule_api_unreplaced_arms.rs`
-/

namespace QCore.GatewayRuleApiUnreplacedArms

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-! ## 2. Registry rules, holds, and switch-list evaluation -/

/-- Registry rule identifiers relevant to unreplaced arm migration and
    switch-list isolation. -/
inductive RuleId where
  | rule10k
  | rule10n
  | rule35
  | rule10m
  | rule14c
  | rule32aHold
  | otherSwitchable
  deriving DecidableEq, Repr

/-- Mirror of `Off` in `qcore-gateway-rule-api`. -/
inductive OffPolicy where
  | refuses
  | notSwitchable
  deriving DecidableEq, Repr

/-- Registry off-policy for each rule: only `32a` is a fixed hold. -/
def offPolicy : RuleId → OffPolicy
  | .rule32aHold => .notSwitchable
  | _ => .refuses

/-- Whether `r` is a fixed hold (`gateway_rules::is_hold`). -/
def isHold (r : RuleId) : Bool :=
  offPolicy r == .notSwitchable

/-- Parsed state of `QCORE_GATEWAY_RULES_OFF` (`gateway_rules::switches`). -/
inductive SwitchListState where
  /-- Valid list of switchable rules turned off (`Ok(RulesOff)`). -/
  | valid (off : List RuleId)
  /-- Refused list: unknown id, malformed element, or a hold named (`Err(SwitchError)`). -/
  | refused
  deriving DecidableEq, Repr

/-- Mirror of `gateway_rules::enabled`:
    holds are always enabled; under a valid list, a switchable rule is enabled
    iff it is not listed; under a refused list, every switchable rule is off. -/
def ruleEnabled (state : SwitchListState) (r : RuleId) : Bool :=
  if isHold r then
    true
  else
    match state with
    | .valid off => !(off.contains r)
    | .refused => false

theorem hold_stays_enabled_under_every_switch_state (state : SwitchListState) :
    ruleEnabled state .rule32aHold = true := by
  cases state <;> rfl

theorem valid_empty_enables_every_rule (r : RuleId) :
    ruleEnabled (.valid []) r = true := by
  cases r <;> rfl

theorem refused_list_disables_every_switchable_rule (r : RuleId) (h : isHold r = false) :
    ruleEnabled .refused r = false := by
  simp [ruleEnabled, h]

/-! ## 3. Replaced compile-time arms (`ENUM_ARM` and rule `10n`'s four arms) -/

/-- The five compile-time arm constants replaced by registry switches in
    card `GATEWAY-RULE-API-UNREPLACED-ARMS`. -/
inductive ReplacedArm where
  /-- Former `ENUM_ARM` in `typed_access_path.rs` (rule `10k(4)`). -/
  | enumArm
  /-- Former `ADDRESS_ARM` in `typed_position_shapes.rs` (rule `10n(1)`). -/
  | addressArm
  /-- Former `SCOPE_MATCH` in `typed_position_shapes.rs` (rule `10n(2)`). -/
  | scopeMatch
  /-- Former `ANONYMOUS_ENUM_ARM` in `typed_position_shapes.rs` (rule `10n(3)`). -/
  | anonymousEnumArm
  /-- Former `RETURN_CONNECTIVES` in `legacy_typed_residuals.rs` (rule `10n(4)`). -/
  | returnConnectives
  deriving DecidableEq, Repr

/-- Registry rule owning each replaced arm. -/
def armOwner : ReplacedArm → RuleId
  | .enumArm => .rule10k
  | .addressArm => .rule10n
  | .scopeMatch => .rule10n
  | .anonymousEnumArm => .rule10n
  | .returnConnectives => .rule10n

/-- Every replaced arm belongs to a switchable (non-hold) rule. -/
theorem replaced_arm_owner_is_switchable (a : ReplacedArm) :
    isHold (armOwner a) = false := by
  cases a <;> rfl

/-- Former compile-time arm constant (`pub(crate) const ...: bool = true`). -/
def compileTimeArmEnabled (_a : ReplacedArm) : Bool := true

/-- New runtime registry-backed arm switch (`enum_arm()` / `rule_10n_arm()`). -/
def registryArmEnabled (state : SwitchListState) (a : ReplacedArm) : Bool :=
  ruleEnabled state (armOwner a)

/-- Arm admission predicate: an arm admits iff its switch is enabled and its
    structural/type premise holds. -/
def armAdmits (enabled premiseHolds : Bool) : Bool :=
  enabled && premiseHolds

/-- Single-arm verdict contribution: admission discharges (`Safe`); refusal
    retains `Unknown`. -/
def armVerdict (admitted : Bool) : AnalysisStatus :=
  if admitted then .safe else .unknown

/-! ## 4. Parity, fail-closed disabling, monotonicity, and independence -/

/-- **Identity equivalence (switches):** with no rules switched off, every
    replaced arm's runtime registry switch equals its former compile-time
    `true` constant. -/
theorem registry_switch_identity_equivalence (a : ReplacedArm) :
    registryArmEnabled (.valid []) a = compileTimeArmEnabled a := by
  cases a <;> rfl

/-- **Identity equivalence (verdicts):** with no rules switched off, every
    replaced arm yields the exact same verdict as the former compile-time
    constant for every premise valuation. -/
theorem registry_verdict_identity_equivalence (a : ReplacedArm) (p : Bool) :
    armVerdict (armAdmits (registryArmEnabled (.valid []) a) p) =
      armVerdict (armAdmits (compileTimeArmEnabled a) p) := by
  rw [registry_switch_identity_equivalence]

/-- **Fail-closed disabling (`10k`):** listing `10k` in `QCORE_GATEWAY_RULES_OFF`
    disables `enumArm` and forces `Unknown` regardless of the structural premise. -/
theorem off_rule_10k_disables_enum_arm
    (off : List RuleId) (h : RuleId.rule10k ∈ off) (p : Bool) :
    registryArmEnabled (.valid off) .enumArm = false ∧
      armVerdict (armAdmits (registryArmEnabled (.valid off) .enumArm) p) = .unknown := by
  simp [registryArmEnabled, armOwner, ruleEnabled, isHold, offPolicy, h, armAdmits, armVerdict]

/-- **Fail-closed disabling (`10n`):** listing `10n` in `QCORE_GATEWAY_RULES_OFF`
    atomically disables all four `10n` arms (`ADDRESS_ARM`, `SCOPE_MATCH`,
    `ANONYMOUS_ENUM_ARM`, `RETURN_CONNECTIVES`) and forces `Unknown`. -/
theorem off_rule_10n_disables_all_four_arms
    (off : List RuleId) (h : RuleId.rule10n ∈ off) (a : ReplacedArm)
    (h10n : armOwner a = .rule10n) (p : Bool) :
    registryArmEnabled (.valid off) a = false ∧
      armVerdict (armAdmits (registryArmEnabled (.valid off) a) p) = .unknown := by
  simp [registryArmEnabled, h10n, ruleEnabled, isHold, offPolicy, h, armAdmits, armVerdict]

/-- **Refused list fail-closed:** under a refused `QCORE_GATEWAY_RULES_OFF` list
    (unknown id, malformed element, or hold named), every replaced arm is
    disabled and yields `Unknown`. -/
theorem refused_list_disables_all_replaced_arms (a : ReplacedArm) (p : Bool) :
    registryArmEnabled .refused a = false ∧
      armVerdict (armAdmits (registryArmEnabled .refused a) p) = .unknown := by
  have h := replaced_arm_owner_is_switchable a
  simp [registryArmEnabled, ruleEnabled, h, armAdmits, armVerdict]

/-- **No Unknown-to-Safe promotion:** for every switch-list state, replaced arm,
    and premise valuation, if the former compile-time constant yielded `Unknown`
    then the registry switch also yields `Unknown`. -/
theorem disabling_never_promotes_unknown_to_safe
    (state : SwitchListState) (a : ReplacedArm) (p : Bool)
    (h : armVerdict (armAdmits (compileTimeArmEnabled a) p) = .unknown) :
    armVerdict (armAdmits (registryArmEnabled state a) p) = .unknown := by
  cases p
  · simp [armAdmits, armVerdict]
  · simp [compileTimeArmEnabled, armAdmits, armVerdict] at h

/-- **Lattice monotonicity:** switching from the compile-time `true` constant
    to any registry switch state can only move verdicts monotonically upward
    in `Safe < Pending < Unknown < Unsafe` (i.e., `Safe → Unknown`, never
    `Unknown → Safe`). -/
theorem registry_switch_monotone_in_verdict_lattice
    (state : SwitchListState) (a : ReplacedArm) (p : Bool) :
    statusRank (armVerdict (armAdmits (compileTimeArmEnabled a) p)) ≤
      statusRank (armVerdict (armAdmits (registryArmEnabled state a) p)) := by
  cases p <;> cases h : registryArmEnabled state a <;>
    simp [compileTimeArmEnabled, armAdmits, armVerdict, statusRank]

/-- **Composition preservation:** joining a disabled arm's refusal with any
    sibling verdict never yields `Safe`. -/
theorem disabled_arm_join_never_safe
    (state : SwitchListState) (a : ReplacedArm) (p : Bool) (sibling : AnalysisStatus)
    (hoff : registryArmEnabled state a = false) :
    joinStatus sibling (armVerdict (armAdmits (registryArmEnabled state a) p)) ≠ .safe := by
  simp [hoff, armAdmits, armVerdict]
  exact joinStatus_unknown_never_safe sibling

/-- **Independence (`10k` off leaves `10n` enabled):** switching off `10k` alone
    leaves all four `10n` arms enabled. -/
theorem off_10k_leaves_10n_enabled (a : ReplacedArm) (h10n : armOwner a = .rule10n) :
    registryArmEnabled (.valid [.rule10k]) a = true := by
  simp [registryArmEnabled, h10n, ruleEnabled, isHold, offPolicy]

/-- **Independence (`10n` off leaves `10k` enabled):** switching off `10n` alone
    leaves `10k`'s `enumArm` enabled. -/
theorem off_10n_leaves_10k_enabled :
    registryArmEnabled (.valid [.rule10n]) .enumArm = true := by
  rfl

/-- **Independence (unrelated rule off):** switching off an unrelated rule such
    as `35` leaves every `10k` and `10n` replaced arm enabled. -/
theorem off_unrelated_leaves_replaced_arms_enabled (a : ReplacedArm) :
    registryArmEnabled (.valid [.rule35]) a = true := by
  cases a <;> rfl

/-! ## 5. Concrete conformance witness -/

/-- Concrete decidable witness covering identity parity, `10k` off, `10n` off,
    unrelated rule off, refused switch list, and hold preservation across all
    five replaced arms. -/
theorem concrete_gateway_rule_api_unreplaced_arms_witness :
    -- Identity run: all five replaced arms enabled
    registryArmEnabled (.valid []) .enumArm = true ∧
    registryArmEnabled (.valid []) .addressArm = true ∧
    registryArmEnabled (.valid []) .scopeMatch = true ∧
    registryArmEnabled (.valid []) .anonymousEnumArm = true ∧
    registryArmEnabled (.valid []) .returnConnectives = true ∧
    -- 10k off: enumArm disabled, all four 10n arms still enabled
    registryArmEnabled (.valid [.rule10k]) .enumArm = false ∧
    registryArmEnabled (.valid [.rule10k]) .addressArm = true ∧
    registryArmEnabled (.valid [.rule10k]) .returnConnectives = true ∧
    -- 10n off: all four 10n arms disabled, enumArm still enabled
    registryArmEnabled (.valid [.rule10n]) .enumArm = true ∧
    registryArmEnabled (.valid [.rule10n]) .addressArm = false ∧
    registryArmEnabled (.valid [.rule10n]) .scopeMatch = false ∧
    registryArmEnabled (.valid [.rule10n]) .anonymousEnumArm = false ∧
    registryArmEnabled (.valid [.rule10n]) .returnConnectives = false ∧
    -- Refused list: all five replaced arms disabled, hold 32a stays enabled
    registryArmEnabled .refused .enumArm = false ∧
    registryArmEnabled .refused .addressArm = false ∧
    ruleEnabled .refused .rule32aHold = true := by
  decide

end QCore.GatewayRuleApiUnreplacedArms

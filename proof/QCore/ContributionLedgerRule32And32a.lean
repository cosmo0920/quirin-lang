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
# Contribution ledgers by switch for rules 32 and 32a (card `CONTRIBUTION-LEDGER-RULE-32-32A`)

Formalizes the fail-closed rule-switch registry, non-switchable token-hold
preservation for rule `32a`, and switch-off contribution monotonicity for
switchable gateway rules (rule `32`'s outside-caller declaration reading and
switchable packages such as rule `35`):

1. **Four-value verdict lattice (`§L21.2`)**:
   - `Safe < Pending < Unknown < Unsafe` with monotone join `joinStatus` and
     list fold `foldStatus`.
   - `Unknown` and `Unsafe` never collapse back to `Safe`.
2. **Gateway rule registry & switch-off parsing (`qcore_gateway_rule_api::switches`)**:
   - Every registry entry carries an `OffMode` (`refuses` for switchable rules,
     `notSwitchable` for fixed holds).
   - Rule `32a` (`rule-32a-caller-frame-hold`) is registered as
     `OffMode.notSwitchable`.
   - `parseRulesOff` refuses unknown rule ids (`SwitchError.unknown`), malformed
     elements (`SwitchError.malformed`), and any list naming a non-switchable
     hold such as `"32a"` (`SwitchError.notSwitchable`), whether alone or beside
     switchable rules.
   - `allSwitchableOff` (`RulesOff::all`) collects only `OffMode.refuses` entries,
     so `"32a"` is never in `allSwitchableOff` and never in `effectiveOff`.
   - `ruleEnabled` (`gateway_rules::enabled`) always returns `true` for a hold
     under every switch result (accepted or refused), and falls back fail-closed
     (`false`) for every switchable rule when the switch list was refused.
3. **Rule `32a` caller-frame hold vs. rule `32` outside-caller declaration**:
   - `heldDecision` matches `rule_32a_caller_frame_hold::hold::DECISION_VECTORS`
     across all 8 `(callerMember, calleeMember, inForce)` combinations.
   - Inside a registered caller frame, a call to a frame member whose
     declaration is in force is held (`AnalysisStatus.unknown`) under every
     switch list; removing the hold would widen an in-frame member row from
     `Unknown` to `Safe`.
   - Outside the frame, a caller reads the rule `32` declaration when enabled
     and fails closed to `AnalysisStatus.unknown` when switched off.
4. **Switch-off monotonicity & contribution-ledger soundness**:
   - Switching off any switchable rule (`OffMode.refuses`) is monotone in the
     verdict rank (`statusRank on ≤ statusRank off`) and never flips `Unknown`
     to `Safe`.
   - A row belongs to a switchable rule's measured contribution ledger iff it
     is `Safe` when the rule is on and `Unknown` when the rule is off.

Corresponds to:
* `crates/gateway-rules/registry.toml`
* `crates/gateway-rules/rule-32a-caller-frame-hold/src/hold.rs`
* `crates/qcore-gateway-rule-api/src/switches.rs`
* `crates/qcore-c-gateway/src/gateway_rules.rs`
* `crates/qcore-c-gateway/tests/contribution_ledger_rule_32_32a.rs`
-/

namespace QCore.ContributionLedgerRule32And32a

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

/-- Fold of link verdicts for a function row. -/
def foldStatus : List AnalysisStatus → AnalysisStatus
  | [] => .safe
  | v :: vs => joinStatus v (foldStatus vs)

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

theorem rank_le_joinStatus_left (a b : AnalysisStatus) :
    statusRank a ≤ statusRank (joinStatus a b) := by
  cases a <;> cases b <;> decide

theorem rank_le_joinStatus_right (a b : AnalysisStatus) :
    statusRank b ≤ statusRank (joinStatus a b) := by
  cases a <;> cases b <;> decide

theorem joinStatus_monotone {a₁ a₂ b₁ b₂ : AnalysisStatus}
    (ha : statusRank a₁ ≤ statusRank a₂) (hb : statusRank b₁ ≤ statusRank b₂) :
    statusRank (joinStatus a₁ b₁) ≤ statusRank (joinStatus a₂ b₂) := by
  cases a₁ <;> cases a₂ <;> cases b₁ <;> cases b₂ <;> simp_all [statusRank, joinStatus]

theorem foldStatus_unknown_member_never_safe (vs : List AnalysisStatus)
    (h : AnalysisStatus.unknown ∈ vs) :
    foldStatus vs ≠ .safe := by
  induction vs with
  | nil => cases h
  | cons x xs ih =>
    simp only [foldStatus]
    cases h with
    | head =>
      cases foldStatus xs <;> decide
    | tail _ hxs =>
      have hne := ih hxs
      cases x <;> cases hfx : foldStatus xs <;> simp_all [joinStatus, statusRank]

/-! ## 2. Gateway rule registry & switch-off parsing -/

/-- What `QCORE_GATEWAY_RULES_OFF` does to a registry entry (`qcore_gateway_rule_api::Off`). -/
inductive OffMode where
  | refuses
  | notSwitchable
  deriving DecidableEq, Repr

/-- One row of `crates/gateway-rules/registry.toml`. -/
structure RegistryEntry where
  id : String
  off : OffMode
  deriving DecidableEq, Repr

/-- Refusal reasons returned by `RulesOff::parse` (`qcore_gateway_rule_api::SwitchError`). -/
inductive SwitchError where
  | malformed
  | unknown (ids : List String)
  | notSwitchable (ids : List String)
  deriving DecidableEq, Repr

/-- Result of parsing `QCORE_GATEWAY_RULES_OFF`. -/
inductive SwitchResult where
  | ok (offIds : List String)
  | err (error : SwitchError)
  deriving DecidableEq, Repr

/-- Canonical registry entry for rule `32a` (`rule-32a-caller-frame-hold`). -/
def rule32aEntry : RegistryEntry :=
  { id := "32a", off := .notSwitchable }

/-- Canonical switchable entry for rule `35` (`rule-35-literal-decay`). -/
def rule35Entry : RegistryEntry :=
  { id := "35", off := .refuses }

/-- Canonical switchable entry for rule `10s`. -/
def rule10sEntry : RegistryEntry :=
  { id := "10s", off := .refuses }

/-- Representative gateway registry slice matching `crates/gateway-rules/registry.toml`. -/
def sampleRegistry : List RegistryEntry :=
  [rule10sEntry, rule35Entry, rule32aEntry]

/-- Whether `id` is registered as a non-switchable hold (`gateway_rules::is_hold`). -/
def isHold (registry : List RegistryEntry) (id : String) : Bool :=
  registry.any fun entry => entry.id == id && entry.off == .notSwitchable

/-- Whether `id` is present anywhere in `registry`. -/
def isRegistered (registry : List RegistryEntry) (id : String) : Bool :=
  registry.any fun entry => entry.id == id

/-- Every switchable rule of `registry` (`RulesOff::all`). -/
def allSwitchableOff (registry : List RegistryEntry) : List String :=
  (registry.filter fun entry => entry.off == .refuses).map (·.id)

/-- Model of `RulesOff::parse` over a pre-split list of plain ids. -/
def parseRulesOff (registry : List RegistryEntry) (requested : List String) : SwitchResult :=
  let unknownIds := requested.filter fun id => !(isRegistered registry id)
  if !unknownIds.isEmpty then
    .err (.unknown unknownIds)
  else
    let holdIds := requested.filter fun id => isHold registry id
    if !holdIds.isEmpty then
      .err (.notSwitchable holdIds)
    else
      .ok requested

/-- Model of `gateway_rules::effective_off`: the parsed list, or every
    switchable rule when the list was refused. -/
def effectiveOff (registry : List RegistryEntry) (res : SwitchResult) : List String :=
  match res with
  | .ok ids => ids
  | .err _ => allSwitchableOff registry

/-- Model of `gateway_rules::enabled`: holds stay on under every list (even a
    refused one); switchable rules are on iff the list was accepted and does
    not name them. -/
def ruleEnabled (registry : List RegistryEntry) (res : SwitchResult) (id : String) : Bool :=
  if isHold registry id then
    true
  else
    match res with
    | .ok ids => !(ids.contains id)
    | .err _ => false

/-- No entry registered as `notSwitchable` (when ids are unique) appears in
    `allSwitchableOff`. -/
theorem notSwitchable_absent_from_allSwitchableOff
    (registry : List RegistryEntry) (id : String)
    (hUnique : ∀ e ∈ registry, e.id = id → e.off = .notSwitchable) :
    id ∉ allSwitchableOff registry := by
  intro hmem
  unfold allSwitchableOff at hmem
  rw [List.mem_map] at hmem
  obtain ⟨e, he, hid⟩ := hmem
  rw [List.mem_filter] at he
  have hnot : e.off = .notSwitchable := hUnique e he.1 hid
  rw [hnot] at he
  cases he.2

/-- Rule `32a` is never in `allSwitchableOff` of `sampleRegistry`. -/
theorem rule32a_preserved_under_allSwitchableOff :
    "32a" ∉ allSwitchableOff sampleRegistry := by
  decide

/-- Any registered hold is always enabled under every switch result, accepted or refused. -/
theorem hold_always_enabled (registry : List RegistryEntry) (res : SwitchResult) (id : String)
    (hHold : isHold registry id = true) :
    ruleEnabled registry res id = true := by
  simp [ruleEnabled, hHold]

/-- Under a refused switch list, every non-hold (switchable) rule is disabled
    fail-closed. -/
theorem refused_list_disables_switchable_rule
    (registry : List RegistryEntry) (e : SwitchError) (id : String)
    (hNotHold : isHold registry id = false) :
    ruleEnabled registry (.err e) id = false := by
  simp [ruleEnabled, hNotHold]

/-- Any switch list naming `"32a"` (alone or beside switchable rules) is refused
    with `SwitchError.notSwitchable` when all requested ids are registered. -/
theorem parseRulesOff_refuses_hold_32a
    (registry : List RegistryEntry) (requested : List String)
    (hAllReg : ∀ id ∈ requested, isRegistered registry id = true)
    (h32aHold : isHold registry "32a" = true)
    (hMem : "32a" ∈ requested) :
    ∃ holds, parseRulesOff registry requested = .err (.notSwitchable holds) ∧ "32a" ∈ holds := by
  unfold parseRulesOff
  have hUnkEmpty : (requested.filter fun id => !(isRegistered registry id)) = [] := by
    rw [List.filter_eq_nil_iff]
    intro x hx
    simp [hAllReg x hx]
  have hHoldMem : "32a" ∈ requested.filter (fun id => isHold registry id) :=
    List.mem_filter.mpr ⟨hMem, h32aHold⟩
  refine ⟨requested.filter (fun id => isHold registry id), ?_, hHoldMem⟩
  have hExists : ∃ x, x ∈ requested ∧ isHold registry x = true := ⟨"32a", hMem, h32aHold⟩
  simp [hUnkEmpty, hExists]

/-- Rule `32a` never appears in `effectiveOff` after `parseRulesOff`, whether
    the requested switch list was accepted or refused. -/
theorem effectiveOff_never_contains_hold_32a
    (registry : List RegistryEntry) (requested : List String)
    (hUnique : ∀ e ∈ registry, e.id = "32a" → e.off = .notSwitchable)
    (h32aHold : isHold registry "32a" = true) :
    "32a" ∉ effectiveOff registry (parseRulesOff registry requested) := by
  unfold parseRulesOff
  by_cases hUnk : (!(requested.filter fun id => !(isRegistered registry id)).isEmpty) = true
  · simp only [hUnk, ite_true, effectiveOff]
    exact notSwitchable_absent_from_allSwitchableOff registry "32a" hUnique
  · simp only [hUnk]
    by_cases hHold : (!(requested.filter fun id => isHold registry id).isEmpty) = true
    · simp only [hHold, ite_true, effectiveOff]
      exact notSwitchable_absent_from_allSwitchableOff registry "32a" hUnique
    · simp only [hHold, effectiveOff]
      intro hmem
      have hHoldMem : "32a" ∈ requested.filter (fun id => isHold registry id) :=
        List.mem_filter.mpr ⟨hmem, h32aHold⟩
      cases hflt : requested.filter (fun id => isHold registry id) with
      | nil => rw [hflt] at hHoldMem; cases hHoldMem
      | cons _ _ => simp [hflt] at hHold

/-! ## 3. Rule 32a token hold vs. rule 32 outside-caller reading -/

/-- The package's boolean decision (`rule_32a_caller_frame_hold::hold::decide`):
    a call is held iff caller and callee are in the same frame and the callee's
    declaration is in force. -/
def heldDecision (callerMember calleeMember inForce : Bool) : Bool :=
  callerMember && calleeMember && inForce

/-- Mirror of `rule_32a_caller_frame_hold::hold::DECISION_VECTORS`. -/
def holdDecisionVectors : List (Bool × Bool × Bool × Bool) :=
  [ (false, false, false, false)
  , (false, false, true, false)
  , (false, true, false, false)
  , (false, true, true, false)
  , (true, false, false, false)
  , (true, false, true, false)
  , (true, true, false, false)
  , (true, true, true, true) ]

theorem holdDecisionVectors_match_heldDecision (c d f : Bool) :
    (c, d, f, heldDecision c d f) ∈ holdDecisionVectors := by
  cases c <;> cases d <;> cases f <;> decide

/-- Verdict of a call to a caller-frame member under:
    - `holdOn`: whether rule `32a` is active,
    - `rule32On`: whether outside-caller declaration reading (rule `32`) is active,
    - `callerMember`, `calleeMember`, `inForce`: frame membership & declaration presence,
    - `bodyOrDeclVerdict`: verdict contributed when the call is not held and read. -/
def evalCallerFrameCall (holdOn rule32On callerMember calleeMember inForce : Bool)
    (declVerdict fallbackVerdict : AnalysisStatus) : AnalysisStatus :=
  if holdOn && heldDecision callerMember calleeMember inForce then
    .unknown
  else if calleeMember && inForce then
    if rule32On then declVerdict else .unknown
  else
    fallbackVerdict

/-- Inside a caller frame, when rule `32a` is enabled (which holds under every
    switch list), a call to a frame member with declaration in force is ALWAYS
    `Unknown`, regardless of whether rule `32` is on or off. -/
theorem in_frame_member_call_always_unknown
    (registry : List RegistryEntry) (res : SwitchResult)
    (h32aHold : isHold registry "32a" = true)
    (rule32On : Bool) (declVerdict fallbackVerdict : AnalysisStatus) :
    evalCallerFrameCall (ruleEnabled registry res "32a") rule32On
      true true true declVerdict fallbackVerdict = .unknown := by
  rw [hold_always_enabled registry res "32a" h32aHold]
  rfl

/-- Why rule `32a` cannot have a refusing switch: turning `holdOn = false`
    would widen an in-frame member call from `Unknown` to `Safe`. -/
theorem refusing_32a_hold_would_widen :
    evalCallerFrameCall true true true true true .safe .unknown = .unknown ∧
    evalCallerFrameCall false true true true true .safe .unknown = .safe := by
  decide

/-- For an outside caller (`callerMember = false`), switching off rule `32`'s
    declaration reading never widens: `statusRank` with rule `32` on is `≤`
    `statusRank` with rule `32` off (for non-unsafe declared verdicts). -/
theorem rule32_outside_caller_switch_off_monotone
    (holdOn inForce : Bool) (declVerdict fallbackVerdict : AnalysisStatus)
    (hNotUnsafe : declVerdict ≠ .unsafe_) :
    statusRank (evalCallerFrameCall holdOn true false true inForce declVerdict fallbackVerdict) ≤
      statusRank (evalCallerFrameCall holdOn false false true inForce declVerdict fallbackVerdict) := by
  cases holdOn <;> cases inForce <;> cases declVerdict <;> cases fallbackVerdict <;>
    simp_all [evalCallerFrameCall, heldDecision, statusRank]

/-- Switching off rule `32` never flips an outside caller from `Unknown` to `Safe`. -/
theorem rule32_switch_off_never_flips_unknown_to_safe
    (holdOn inForce : Bool) (declVerdict fallbackVerdict : AnalysisStatus)
    (hOnUnknown : evalCallerFrameCall holdOn true false true inForce declVerdict fallbackVerdict = .unknown) :
    evalCallerFrameCall holdOn false false true inForce declVerdict fallbackVerdict ≠ .safe := by
  cases holdOn <;> cases inForce <;> cases declVerdict <;> cases fallbackVerdict <;>
    simp_all [evalCallerFrameCall, heldDecision]

/-! ## 4. General switch-off monotonicity & contribution ledgers -/

/-- Evaluation of a single row guarded by a switchable rule (`OffMode.refuses`):
    - `ruleOn = true`: if the rule admits the row, it contributes `admittedVerdict`
      (else `baseVerdict`).
    - `ruleOn = false`: the rule is not asked, so the row falls back to
      `baseVerdict` (with `statusRank admittedVerdict ≤ statusRank baseVerdict`
      because a switchable rule only discharges refusals, never introduces `Unsafe`). -/
def evalSwitchableRule (ruleOn admitted : Bool)
    (admittedVerdict baseVerdict : AnalysisStatus) : AnalysisStatus :=
  if ruleOn && admitted then admittedVerdict else baseVerdict

/-- Switching off a switchable rule never lowers the verdict rank (fail-closed
    monotonicity). -/
theorem switchable_rule_off_monotone (admitted : Bool)
    (admittedVerdict baseVerdict : AnalysisStatus)
    (hRefusal : statusRank admittedVerdict ≤ statusRank baseVerdict) :
    statusRank (evalSwitchableRule true admitted admittedVerdict baseVerdict) ≤
      statusRank (evalSwitchableRule false admitted admittedVerdict baseVerdict) := by
  cases admitted with
  | false => simp [evalSwitchableRule]
  | true => simp [evalSwitchableRule, hRefusal]

/-- Switching off a switchable rule NEVER turns an `Unknown` row into `Safe`. -/
theorem switchable_rule_off_never_flips_unknown_to_safe (admitted : Bool)
    (admittedVerdict baseVerdict : AnalysisStatus)
    (hRefusal : statusRank admittedVerdict ≤ statusRank baseVerdict)
    (hOnUnknown : evalSwitchableRule true admitted admittedVerdict baseVerdict = .unknown) :
    evalSwitchableRule false admitted admittedVerdict baseVerdict ≠ .safe := by
  have hmono := switchable_rule_off_monotone admitted admittedVerdict baseVerdict hRefusal
  rw [hOnUnknown] at hmono
  intro hSafe
  rw [hSafe] at hmono
  simp [statusRank] at hmono

/-- A row is recorded in a switchable rule's contribution ledger iff it is
    `Safe` with the rule on and `Unknown` with the rule off. -/
def inContributionLedger (onVerdict offVerdict : AnalysisStatus) : Bool :=
  onVerdict == .safe && offVerdict == .unknown

/-- Under a fail-closed switchable rule whose fallback is `Unknown`, a row
    enters the contribution ledger iff the rule admitted it as `Safe`. -/
theorem contribution_ledger_iff_admitted_safe (admitted : Bool)
    (admittedVerdict : AnalysisStatus) :
    inContributionLedger
      (evalSwitchableRule true admitted admittedVerdict .unknown)
      (evalSwitchableRule false admitted admittedVerdict .unknown) = true ↔
      (admitted = true ∧ admittedVerdict = .safe) := by
  cases admitted <;> cases admittedVerdict <;> decide

/-! ## 5. Concrete conformance witness -/

/-- End-to-end witness for `CONTRIBUTION-LEDGER-RULE-32-32A`:
    1. `parseRulesOff` refuses `"32a"` alone and beside `"35"`.
    2. `allSwitchableOff` excludes `"32a"` while including `"35"` and `"10s"`.
    3. `ruleEnabled` keeps `"32a"` on under `ok []`, `ok ["35"]`, and refused lists,
       while disabling `"35"` when `"35"` is listed or when the list is refused.
    4. In-frame logger call (`rd_kafka_log0 -> rd_kafka_log_buf`) stays `Unknown`
       under every switch state.
    5. Outside-frame caller (`outside_caller -> rd_kafka_log0`) is `Safe` with
       rule `32` on and `Unknown` with rule `32` off (counted in rule `32`'s
       contribution ledger).
    6. Switchable rule `35` moves admitted rows `Safe -> Unknown` when switched
       off and keeps unmodeled `Unknown` rows `Unknown`. -/
theorem concrete_contribution_ledger_rule_32_32a_witness :
    parseRulesOff sampleRegistry ["32a"] = .err (.notSwitchable ["32a"]) ∧
    parseRulesOff sampleRegistry ["35", "32a"] = .err (.notSwitchable ["32a"]) ∧
    parseRulesOff sampleRegistry ["32"] = .err (.unknown ["32"]) ∧
    allSwitchableOff sampleRegistry = ["10s", "35"] ∧
    ruleEnabled sampleRegistry (.ok ["35"]) "32a" = true ∧
    ruleEnabled sampleRegistry (.err (.notSwitchable ["32a"])) "32a" = true ∧
    ruleEnabled sampleRegistry (.ok ["35"]) "35" = false ∧
    ruleEnabled sampleRegistry (.err (.notSwitchable ["32a"])) "35" = false ∧
    evalCallerFrameCall true true true true true .safe .unknown = .unknown ∧
    evalCallerFrameCall true true false true true .safe .unknown = .safe ∧
    evalCallerFrameCall true false false true true .safe .unknown = .unknown ∧
    inContributionLedger
      (evalCallerFrameCall true true false true true .safe .unknown)
      (evalCallerFrameCall true false false true true .safe .unknown) = true ∧
    inContributionLedger
      (evalSwitchableRule true true .safe .unknown)
      (evalSwitchableRule false true .safe .unknown) = true ∧
    evalSwitchableRule false false .safe .unknown = .unknown := by
  decide

end QCore.ContributionLedgerRule32And32a

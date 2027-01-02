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

import QCore.ContributionLedgerRule32And32a

/-! Audited companion to `CONTRIBUTION-LEDGER-RULE-32-32A`. -/

-- Verdict lattice helpers.
#print axioms QCore.ContributionLedgerRule32And32a.joinStatus_safe_left
#print axioms QCore.ContributionLedgerRule32And32a.joinStatus_safe_right
#print axioms QCore.ContributionLedgerRule32And32a.joinStatus_unknown_never_safe
#print axioms QCore.ContributionLedgerRule32And32a.joinStatus_unsafe_never_safe
#print axioms QCore.ContributionLedgerRule32And32a.rank_le_joinStatus_left
#print axioms QCore.ContributionLedgerRule32And32a.rank_le_joinStatus_right
#print axioms QCore.ContributionLedgerRule32And32a.joinStatus_monotone
#print axioms QCore.ContributionLedgerRule32And32a.foldStatus_unknown_member_never_safe

-- Registry & switch-off parsing (rule 32a is a non-switchable hold).
#print axioms QCore.ContributionLedgerRule32And32a.notSwitchable_absent_from_allSwitchableOff
#print axioms QCore.ContributionLedgerRule32And32a.rule32a_preserved_under_allSwitchableOff
#print axioms QCore.ContributionLedgerRule32And32a.hold_always_enabled
#print axioms QCore.ContributionLedgerRule32And32a.refused_list_disables_switchable_rule
#print axioms QCore.ContributionLedgerRule32And32a.parseRulesOff_refuses_hold_32a
#print axioms QCore.ContributionLedgerRule32And32a.effectiveOff_never_contains_hold_32a

-- Rule 32a token hold vs. rule 32 outside-caller reading.
#print axioms QCore.ContributionLedgerRule32And32a.holdDecisionVectors_match_heldDecision
#print axioms QCore.ContributionLedgerRule32And32a.in_frame_member_call_always_unknown
#print axioms QCore.ContributionLedgerRule32And32a.refusing_32a_hold_would_widen
#print axioms QCore.ContributionLedgerRule32And32a.rule32_outside_caller_switch_off_monotone
#print axioms QCore.ContributionLedgerRule32And32a.rule32_switch_off_never_flips_unknown_to_safe

-- Switch-off monotonicity & contribution-ledger soundness.
#print axioms QCore.ContributionLedgerRule32And32a.switchable_rule_off_monotone
#print axioms QCore.ContributionLedgerRule32And32a.switchable_rule_off_never_flips_unknown_to_safe
#print axioms QCore.ContributionLedgerRule32And32a.contribution_ledger_iff_admitted_safe

-- Concrete conformance witness.
#print axioms QCore.ContributionLedgerRule32And32a.concrete_contribution_ledger_rule_32_32a_witness

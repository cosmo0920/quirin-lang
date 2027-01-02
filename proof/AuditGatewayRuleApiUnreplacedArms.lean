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

import QCore.GatewayRuleApiUnreplacedArms

/-! Audited companion to `GATEWAY-RULE-API-UNREPLACED-ARMS`. -/

-- Verdict lattice.
#print axioms QCore.GatewayRuleApiUnreplacedArms.joinStatus_safe_left
#print axioms QCore.GatewayRuleApiUnreplacedArms.joinStatus_safe_right
#print axioms QCore.GatewayRuleApiUnreplacedArms.joinStatus_unknown_never_safe
#print axioms QCore.GatewayRuleApiUnreplacedArms.joinStatus_comm

-- Registry switch and hold laws.
#print axioms QCore.GatewayRuleApiUnreplacedArms.hold_stays_enabled_under_every_switch_state
#print axioms QCore.GatewayRuleApiUnreplacedArms.valid_empty_enables_every_rule
#print axioms QCore.GatewayRuleApiUnreplacedArms.refused_list_disables_every_switchable_rule
#print axioms QCore.GatewayRuleApiUnreplacedArms.replaced_arm_owner_is_switchable

-- Identity equivalence, fail-closed disabling, monotonicity, and independence.
#print axioms QCore.GatewayRuleApiUnreplacedArms.registry_switch_identity_equivalence
#print axioms QCore.GatewayRuleApiUnreplacedArms.registry_verdict_identity_equivalence
#print axioms QCore.GatewayRuleApiUnreplacedArms.off_rule_10k_disables_enum_arm
#print axioms QCore.GatewayRuleApiUnreplacedArms.off_rule_10n_disables_all_four_arms
#print axioms QCore.GatewayRuleApiUnreplacedArms.refused_list_disables_all_replaced_arms
#print axioms QCore.GatewayRuleApiUnreplacedArms.disabling_never_promotes_unknown_to_safe
#print axioms QCore.GatewayRuleApiUnreplacedArms.registry_switch_monotone_in_verdict_lattice
#print axioms QCore.GatewayRuleApiUnreplacedArms.disabled_arm_join_never_safe
#print axioms QCore.GatewayRuleApiUnreplacedArms.off_10k_leaves_10n_enabled
#print axioms QCore.GatewayRuleApiUnreplacedArms.off_10n_leaves_10k_enabled
#print axioms QCore.GatewayRuleApiUnreplacedArms.off_unrelated_leaves_replaced_arms_enabled

-- Concrete conformance witness.
#print axioms QCore.GatewayRuleApiUnreplacedArms.concrete_gateway_rule_api_unreplaced_arms_witness

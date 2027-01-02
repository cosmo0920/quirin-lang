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

import QCore.GatewayRuleApiBodyRewritePosition

/-! Audited companion to GATEWAY-RULE-API-BODY-REWRITE-POSITION:
non-hold route-map §1 positions `BodyRewrite` and `DerivationRow`, spelling
round-trip, route-map order, hold-law switchability, and registry placement
parity for rules 33 and 37. -/

#print axioms QCore.GatewayRuleApiBodyRewritePosition.parsePosition_positionName
#print axioms QCore.GatewayRuleApiBodyRewritePosition.positionName_injective
#print axioms QCore.GatewayRuleApiBodyRewritePosition.parsePosition_unknown_refused
#print axioms QCore.GatewayRuleApiBodyRewritePosition.positionAll_route_map_order
#print axioms QCore.GatewayRuleApiBodyRewritePosition.new_positions_are_section1_non_holds
#print axioms QCore.GatewayRuleApiBodyRewritePosition.isHold_iff_token_or_call
#print axioms QCore.GatewayRuleApiBodyRewritePosition.holdLaw_new_positions_switchable_and_holds_fixed
#print axioms QCore.GatewayRuleApiBodyRewritePosition.updatedPlacements_valid_and_switchable
#print axioms QCore.GatewayRuleApiBodyRewritePosition.consultArm_invariant_under_position_move
#print axioms QCore.GatewayRuleApiBodyRewritePosition.updated_vs_legacy_consult_parity

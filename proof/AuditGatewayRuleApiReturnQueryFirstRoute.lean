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

import QCore.GatewayRuleApiReturnQueryFirstRoute

/-! Audited companion to GATEWAY-RULE-API-RETURN-QUERY-FIRST-ROUTE:
honest optional `origin` and `decided` on `ReturnQuery`, first-route
equivalence, fallback parity, and fail-closed preservation. -/

#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.firstRoute_ignores_origin_and_decided
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.firstRoute_equiv_legacy_placeholder
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.firstRoute_off_refuses
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.firstRoute_non_derived_refuses
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.firstRoute_unconfirmed_refuses
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.fallback_refuses_without_decided
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.originFallback_refuses_without_origin
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.fallback_equiv_legacy_when_present
#print axioms QCore.GatewayRuleApiReturnQueryFirstRoute.honest_firstRoute_never_promotes_refusal

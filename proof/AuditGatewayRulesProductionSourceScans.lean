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

import QCore.GatewayRulesProductionSourceScans

/-! Audited companion to `GATEWAY-RULES-PRODUCTION-SOURCE-SCANS`:
    proves soundness and completeness of production-source scan coverage across
    top-level workspace crates (`crates/*/src`), gateway rule packages
    (`crates/gateway-rules/*/src`, including `rule-35-literal-decay`), and
    `compiler/src`, fail-closed exclusion of non-production paths, and vacuity
    tripwire soundness. -/

#print axioms QCore.GatewayRulesProductionSourceScans.isTopLevelCrateSource_sound
#print axioms QCore.GatewayRulesProductionSourceScans.isGatewayRuleSource_sound
#print axioms QCore.GatewayRulesProductionSourceScans.isCompilerSource_sound
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_sound
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_complete
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_iff_spec
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_covers_gateway_rule
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_covers_rule35_literal_decay
#print axioms QCore.GatewayRulesProductionSourceScans.legacyScan_misses_all_gateway_rules
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_preserves_legacy_top_level
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_excludes_non_rs
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_excludes_gateway_rule_tests
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_excludes_crate_tests
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_excludes_unwrapped_gateway_rules_src
#print axioms QCore.GatewayRulesProductionSourceScans.completeScan_excludes_providers
#print axioms QCore.GatewayRulesProductionSourceScans.tripwire_complete_catches_gateway_rule_violation
#print axioms QCore.GatewayRulesProductionSourceScans.tripwire_legacy_vacuous_on_gateway_rule_violation

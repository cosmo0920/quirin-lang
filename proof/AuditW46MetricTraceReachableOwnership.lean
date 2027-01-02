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

import QCore.W46MetricTraceReachableOwnership

/-! Audited companion to W46-METRIC-TRACE-REACHABLE-OWNERSHIP:
    proves custody conservation across ownership-replacing setters,
    fail-closed refusal for undeclared setters and undeclared member-alias
    getters, refusal of freeing or using invalidated trace-ID member aliases,
    and body-level fail-closed refusal in `legacy_sub_object_store` and
    `legacy_member_effect` (P2). -/

#print axioms QCore.W46MetricTraceReachableOwnership.join_unknown_left
#print axioms QCore.W46MetricTraceReachableOwnership.join_unknown_right
#print axioms QCore.W46MetricTraceReachableOwnership.join_unsafe_left
#print axioms QCore.W46MetricTraceReachableOwnership.replacing_setter_conserves_caller_custody
#print axioms QCore.W46MetricTraceReachableOwnership.replacing_setter_fresh_member_and_well_formed
#print axioms QCore.W46MetricTraceReachableOwnership.replacing_setter_contract_retains_custody
#print axioms QCore.W46MetricTraceReachableOwnership.member_alias_getter_contract_is_derived
#print axioms QCore.W46MetricTraceReachableOwnership.owned_declaration_for_member_alias_contradicts
#print axioms QCore.W46MetricTraceReachableOwnership.releasing_declaration_for_replacing_setter_contradicts
#print axioms QCore.W46MetricTraceReachableOwnership.undeclared_setter_fails_closed
#print axioms QCore.W46MetricTraceReachableOwnership.declared_setter_on_released_owner_is_unsafe
#print axioms QCore.W46MetricTraceReachableOwnership.declared_setter_on_released_buf_is_unsafe
#print axioms QCore.W46MetricTraceReachableOwnership.unfreed_owner_after_replacing_setter_leaks
#print axioms QCore.W46MetricTraceReachableOwnership.unfreed_buf_after_replacing_setter_leaks
#print axioms QCore.W46MetricTraceReachableOwnership.undeclared_getter_fails_closed
#print axioms QCore.W46MetricTraceReachableOwnership.declared_getter_on_released_owner_is_unsafe
#print axioms QCore.W46MetricTraceReachableOwnership.releasing_member_alias_is_refused
#print axioms QCore.W46MetricTraceReachableOwnership.replacing_setter_invalidates_prior_alias
#print axioms QCore.W46MetricTraceReachableOwnership.releasing_owner_invalidates_alias
#print axioms QCore.W46MetricTraceReachableOwnership.sub_object_store_refuses_owned_formal_and_unknown
#print axioms QCore.W46MetricTraceReachableOwnership.sub_object_store_refuses_tracked_base
#print axioms QCore.W46MetricTraceReachableOwnership.replacing_setter_body_fails_member_effect_p2
#print axioms QCore.W46MetricTraceReachableOwnership.pure_clearing_release_satisfies_member_effect_p2

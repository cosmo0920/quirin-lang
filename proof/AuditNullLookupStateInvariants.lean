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

import QCore.NullLookupStateInvariants

/-! Audited companion to card NULL-LOOKUP-STATE-INVARIANTS. -/

#print axioms QCore.NullLookupStateInvariants.explicit_null_check_certifies_safe
#print axioms QCore.NullLookupStateInvariants.unstated_state_invariant_never_proved
#print axioms QCore.NullLookupStateInvariants.unstated_state_invariant_never_safe
#print axioms QCore.NullLookupStateInvariants.unstated_state_guard_correlates_lookup
#print axioms QCore.NullLookupStateInvariants.unstated_state_invariant_never_infeasible_or_finding
#print axioms QCore.NullLookupStateInvariants.unstated_state_invariant_verdict_is_unknown
#print axioms QCore.NullLookupStateInvariants.tied_accessor_under_state_invariant_stays_unknown
#print axioms QCore.NullLookupStateInvariants.ndebug_disables_assert_invariant
#print axioms QCore.NullLookupStateInvariants.only_explicit_check_or_discharged_contract_certifies_safe
#print axioms QCore.NullLookupStateInvariants.vectors_hold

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

import QCore.ExitSpecificBlockedHelpers

/-! Audited companion to CG23-EXIT-SPECIFIC-BLOCKED-HELPERS. -/

#print axioms QCore.ExitSpecificBlockedHelpers.collectVerified_none_of_blocked
#print axioms QCore.ExitSpecificBlockedHelpers.collectVerified_none_of_unsafe
#print axioms QCore.ExitSpecificBlockedHelpers.collectVerified_some_mem
#print axioms QCore.ExitSpecificBlockedHelpers.blocked_exit_prevents_summary
#print axioms QCore.ExitSpecificBlockedHelpers.unsafe_exit_prevents_summary
#print axioms QCore.ExitSpecificBlockedHelpers.non_int_result_prevents_summary
#print axioms QCore.ExitSpecificBlockedHelpers.non_literal_return_prevents_summary
#print axioms QCore.ExitSpecificBlockedHelpers.single_exit_prevents_summary
#print axioms QCore.ExitSpecificBlockedHelpers.agreeing_classes_prevent_exit_specific_summary
#print axioms QCore.ExitSpecificBlockedHelpers.blocked_helper_body_is_unknown
#print axioms QCore.ExitSpecificBlockedHelpers.no_summary_caller_stays_unknown
#print axioms QCore.ExitSpecificBlockedHelpers.blocked_helper_never_certifies_caller_safe
#print axioms QCore.ExitSpecificBlockedHelpers.blocked_helper_uncontracted_call_caller_unknown
#print axioms QCore.ExitSpecificBlockedHelpers.blocked_helper_indirect_write_caller_unknown
#print axioms QCore.ExitSpecificBlockedHelpers.clean_helper_publishes_summary_and_certifies_caller_safe
#print axioms QCore.ExitSpecificBlockedHelpers.clean_helper_ne_and_lt_zero_certify_safe
#print axioms QCore.ExitSpecificBlockedHelpers.published_summary_implies_all_exits_verified
#print axioms QCore.ExitSpecificBlockedHelpers.alignment_with_relational_post_select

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

import QCore.CalleeBodyUnvalidated

/-! Audited companion to `W44-CALLEE-BODY-DOES-NOT-VALIDATE`. -/

-- Verdict lattice helpers.
#print axioms QCore.CalleeBodyUnvalidated.joinStatus_safe_left
#print axioms QCore.CalleeBodyUnvalidated.joinStatus_safe_right
#print axioms QCore.CalleeBodyUnvalidated.joinStatus_unknown_never_safe
#print axioms QCore.CalleeBodyUnvalidated.joinStatus_safe_unknown

-- Summary publication gate soundness theorems.
#print axioms QCore.CalleeBodyUnvalidated.publishSummary_iff
#print axioms QCore.CalleeBodyUnvalidated.non_safe_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.unknown_callee_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.unsafe_callee_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.pending_callee_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.diagnostic_bearing_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.lifetime_effect_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.removal_effect_never_publishes
#print axioms QCore.CalleeBodyUnvalidated.unmatched_observations_never_publishes

-- Caller call-site soundness theorems.
#print axioms QCore.CalleeBodyUnvalidated.caller_of_unpublished_never_safe
#print axioms QCore.CalleeBodyUnvalidated.clean_caller_of_unpublished_is_unknown
#print axioms QCore.CalleeBodyUnvalidated.caller_of_non_safe_callee_never_safe
#print axioms QCore.CalleeBodyUnvalidated.clean_caller_of_non_safe_callee_is_unknown

-- Concrete negative and positive control theorems.
#print axioms QCore.CalleeBodyUnvalidated.uncontracted_call_helper_yields_no_summary
#print axioms QCore.CalleeBodyUnvalidated.uncontracted_call_helper_caller_is_unknown
#print axioms QCore.CalleeBodyUnvalidated.inline_asm_helper_yields_no_summary
#print axioms QCore.CalleeBodyUnvalidated.inline_asm_helper_caller_is_unknown
#print axioms QCore.CalleeBodyUnvalidated.leak_helper_yields_no_summary
#print axioms QCore.CalleeBodyUnvalidated.leak_helper_caller_is_unknown
#print axioms QCore.CalleeBodyUnvalidated.double_release_helper_yields_no_summary
#print axioms QCore.CalleeBodyUnvalidated.double_release_helper_caller_is_unknown
#print axioms QCore.CalleeBodyUnvalidated.clean_helper_publishes_borrowed_summary
#print axioms QCore.CalleeBodyUnvalidated.clean_helper_caller_certifies_safe
#print axioms QCore.CalleeBodyUnvalidated.unvalidated_helper_caller_never_safe

-- Concrete conformance witness.
#print axioms QCore.CalleeBodyUnvalidated.concrete_callee_body_unvalidated_witness

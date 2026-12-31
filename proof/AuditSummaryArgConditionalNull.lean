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

import QCore.SummaryArgConditionalNull

/-! Audited companion to card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL:
proves soundness of inferring `null_when_param_null` on owned-nullable
summaries, caller application for definitely-null vs non-null/maybe-null
actuals, and fail-closed non-inference when any `param == NULL` path can
return non-null, acquire a local resource, or leak. -/

#print axioms QCore.SummaryArgConditionalNull.inferred_implies_nonempty
#print axioms QCore.SummaryArgConditionalNull.inferred_implies_every_exit_null_and_clean
#print axioms QCore.SummaryArgConditionalNull.caller_definitely_null_yields_null_zero_leaks
#print axioms QCore.SummaryArgConditionalNull.caller_non_null_still_requires_release
#print axioms QCore.SummaryArgConditionalNull.caller_maybe_null_still_requires_release
#print axioms QCore.SummaryArgConditionalNull.fail_closed_non_null_return_not_inferred
#print axioms QCore.SummaryArgConditionalNull.fail_closed_local_allocation_not_inferred
#print axioms QCore.SummaryArgConditionalNull.fail_closed_leak_not_inferred
#print axioms QCore.SummaryArgConditionalNull.fail_closed_empty_exits_not_inferred
#print axioms QCore.SummaryArgConditionalNull.fail_closed_uninf_always_requires_release
#print axioms QCore.SummaryArgConditionalNull.soundness_no_false_suppression

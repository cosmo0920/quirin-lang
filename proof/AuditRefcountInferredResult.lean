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

import QCore.RefcountInferredResult

/-! Audited companion to REFCOUNT-INFERRED-REFERENCE-RESULT
(contract spec §C04.17, §C04.6 rule 7). -/

-- Core summary-proposal and validation-gate refusal theorems.
#print axioms QCore.RefcountInferredResult.propose_result_rejects_all_non_heap
#print axioms QCore.RefcountInferredResult.propose_result_rejects_reference_site
#print axioms QCore.RefcountInferredResult.out_mode_rejects_reference_slot
#print axioms QCore.RefcountInferredResult.inferred_return_never_matches_reference_exit

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountInferredResult.wrap_keep_publishes_no_summary
#print axioms QCore.RefcountInferredResult.wrap_keep_caller_with_drop_stays_unknown
#print axioms QCore.RefcountInferredResult.wrap_keep_caller_discarding_result_stays_unknown
#print axioms QCore.RefcountInferredResult.wrap_keep_caller_never_safe
#print axioms QCore.RefcountInferredResult.neutral_summary_for_wrap_keep_would_be_unsound

-- Positive control theorems.
#print axioms QCore.RefcountInferredResult.direct_keep_then_drop_is_safe
#print axioms QCore.RefcountInferredResult.direct_keep_without_drop_is_unsafe
#print axioms QCore.RefcountInferredResult.heap_wrapper_proposes_owned_summary

-- Master fail-closed soundness theorem.
#print axioms QCore.RefcountInferredResult.soundness_fail_closed

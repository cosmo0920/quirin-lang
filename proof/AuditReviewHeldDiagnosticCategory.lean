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

import QCore.ReviewHeldDiagnosticCategory

/-! Audited companion to `W45-REVIEW-HELD-DIAGNOSTIC-CATEGORY` boundary proof. -/

-- Verdict lattice and unit outcome helpers.
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_safe_left
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_safe_right
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_pending_never_safe
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_unknown_never_safe
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_safe_pending
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_safe_unknown
#print axioms QCore.ReviewHeldDiagnosticCategory.joinStatus_pending_unknown
#print axioms QCore.ReviewHeldDiagnosticCategory.unitOutcome_pending_is_unknown
#print axioms QCore.ReviewHeldDiagnosticCategory.unitOutcome_unknown_is_unknown

-- Core diagnostic category and fail-closed soundness theorems.
#print axioms QCore.ReviewHeldDiagnosticCategory.isReviewHeld_iff
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_emits_unsupported_diagnostic
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_never_silently_dropped
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_never_emits_violation
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_never_certifies_safe
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_clean_prefix_unit_outcome_is_unknown
#print axioms QCore.ReviewHeldDiagnosticCategory.held_call_with_standing_reason_is_unknown
#print axioms QCore.ReviewHeldDiagnosticCategory.unheld_contracted_call_emits_no_diagnostic_and_certifies_safe

-- Sequence / body-level soundness theorems.
#print axioms QCore.ReviewHeldDiagnosticCategory.foldCallStatuses_non_safe_of_prefix
#print axioms QCore.ReviewHeldDiagnosticCategory.any_held_call_emits_unsupported_in_body
#print axioms QCore.ReviewHeldDiagnosticCategory.any_held_call_prevents_safe_body
#print axioms QCore.ReviewHeldDiagnosticCategory.all_unheld_calls_emit_no_diagnostics
#print axioms QCore.ReviewHeldDiagnosticCategory.all_unheld_calls_certify_safe

-- Negative and positive control theorems.
#print axioms QCore.ReviewHeldDiagnosticCategory.contract_level_hold_standalone_control
#print axioms QCore.ReviewHeldDiagnosticCategory.clause_level_hold_standalone_control
#print axioms QCore.ReviewHeldDiagnosticCategory.contract_level_hold_with_standing_reason_control
#print axioms QCore.ReviewHeldDiagnosticCategory.clause_level_hold_with_standing_reason_control
#print axioms QCore.ReviewHeldDiagnosticCategory.unheld_contracted_positive_control

-- Concrete conformance witness.
#print axioms QCore.ReviewHeldDiagnosticCategory.concrete_review_held_diagnostic_category_witness

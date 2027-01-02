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

import QCore.ResourceHelpersTypedErrors

/-! Audited companion to card `RESOURCE-HELPERS-TYPED-ERRORS`. -/

#print axioms QCore.ResourceHelpersTypedErrors.joinVerdict_safe_iff
#print axioms QCore.ResourceHelpersTypedErrors.joinVerdict_non_safe_left
#print axioms QCore.ResourceHelpersTypedErrors.joinVerdict_non_safe_right
#print axioms QCore.ResourceHelpersTypedErrors.stepOp_preserves_non_safe
#print axioms QCore.ResourceHelpersTypedErrors.runOps_preserves_non_safe
#print axioms QCore.ResourceHelpersTypedErrors.raise_preserves_live_obligations
#print axioms QCore.ResourceHelpersTypedErrors.double_release_on_error_recovery_refused
#print axioms QCore.ResourceHelpersTypedErrors.leaked_obligation_on_exit_refused
#print axioms QCore.ResourceHelpersTypedErrors.unhandled_typed_error_at_nothrow_boundary_refused
#print axioms QCore.ResourceHelpersTypedErrors.normal_and_error_join_requires_matching_live_ids
#print axioms QCore.ResourceHelpersTypedErrors.clean_error_recovery_is_safe
#print axioms QCore.ResourceHelpersTypedErrors.clean_normal_and_recovered_join_is_safe
#print axioms QCore.ResourceHelpersTypedErrors.clean_error_payload_handoff_is_safe
#print axioms QCore.ResourceHelpersTypedErrors.leaked_error_recovery_is_unsafe
#print axioms QCore.ResourceHelpersTypedErrors.double_release_error_recovery_is_unsafe
#print axioms QCore.ResourceHelpersTypedErrors.partial_cleanup_leak_is_unsafe
#print axioms QCore.ResourceHelpersTypedErrors.dropped_error_payload_is_unsafe
#print axioms QCore.ResourceHelpersTypedErrors.unhandled_typed_error_is_non_safe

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

import QCore.W46MonkeyBackendQueryArms

/-! Audited companion to card `W46-MONKEY-BACKEND-QUERY-ARMS`. -/

-- Verdict lattice helpers.
#print axioms QCore.W46MonkeyBackendQueryArms.joinStatus_safe_left
#print axioms QCore.W46MonkeyBackendQueryArms.joinStatus_safe_right
#print axioms QCore.W46MonkeyBackendQueryArms.joinStatus_unknown_never_safe
#print axioms QCore.W46MonkeyBackendQueryArms.joinStatus_unsafe_absorbs

-- Exhaustive five-backend-file coverage.
#print axioms QCore.W46MonkeyBackendQueryArms.allBackendFiles_complete
#print axioms QCore.W46MonkeyBackendQueryArms.allBackendFiles_length

-- Fail-closed single-arm settlement theorems.
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_settles_iff_static_literal
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_heap_arm_withdraws
#print axioms QCore.W46MonkeyBackendQueryArms.trusted_heap_arm_withdraws_mode_contradiction
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_unmodeled_arm_withdraws
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_external_inline_arm_withdraws
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_leaking_arm_withdraws
#print axioms QCore.W46MonkeyBackendQueryArms.body_checked_never_unchecked_premise
#print axioms QCore.W46MonkeyBackendQueryArms.heap_arm_never_settled_static_none

-- Five-backend build-matrix review theorems.
#print axioms QCore.W46MonkeyBackendQueryArms.production_monkey_arms_all_verified
#print axioms QCore.W46MonkeyBackendQueryArms.all_five_arms_verified_iff
#print axioms QCore.W46MonkeyBackendQueryArms.any_heap_arm_blocks_pinned_declaration
#print axioms QCore.W46MonkeyBackendQueryArms.any_unmodeled_arm_blocks_pinned_declaration

-- Caller-side static-result pointer store and custody preservation.
#print axioms QCore.W46MonkeyBackendQueryArms.static_result_store_safe_iff
#print axioms QCore.W46MonkeyBackendQueryArms.heap_arm_store_never_safe
#print axioms QCore.W46MonkeyBackendQueryArms.unmodeled_arm_store_never_safe
#print axioms QCore.W46MonkeyBackendQueryArms.overwriting_tracked_dest_never_safe
#print axioms QCore.W46MonkeyBackendQueryArms.freeing_static_result_never_safe
#print axioms QCore.W46MonkeyBackendQueryArms.static_result_call_preserves_caller_leak_detection

-- Concrete conformance witness.
#print axioms QCore.W46MonkeyBackendQueryArms.concrete_w46_monkey_backend_query_arms_witness

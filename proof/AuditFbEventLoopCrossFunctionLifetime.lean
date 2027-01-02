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

import QCore.FbEventLoopCrossFunctionLifetime

/-! Audited companion to `FB-EVENT-LOOP-CROSS-FUNCTION-LIFETIME`. -/

-- Conditional host-to-record correlation.
#print axioms QCore.FbEventLoopCrossFunctionLifetime.conditional_protocol_never_validated
#print axioms QCore.FbEventLoopCrossFunctionLifetime.conditional_protocol_preserves_withdrawn
#print axioms QCore.FbEventLoopCrossFunctionLifetime.conditional_protocol_non_withdrawn_is_declared_assumption
#print axioms QCore.FbEventLoopCrossFunctionLifetime.conditional_protocol_never_closed_footprint
#print axioms QCore.FbEventLoopCrossFunctionLifetime.unconditional_validated_protocol_is_closed_footprint

-- Cross-unit lifetime export and independent replay.
#print axioms QCore.FbEventLoopCrossFunctionLifetime.mixed_effects_and_removals_never_export
#print axioms QCore.FbEventLoopCrossFunctionLifetime.non_safe_or_unclean_home_never_exports
#print axioms QCore.FbEventLoopCrossFunctionLifetime.missing_replay_home_is_unknown
#print axioms QCore.FbEventLoopCrossFunctionLifetime.tampered_effects_refused_fail_closed
#print axioms QCore.FbEventLoopCrossFunctionLifetime.tampered_removals_refused_fail_closed
#print axioms QCore.FbEventLoopCrossFunctionLifetime.tampered_obligations_refused_fail_closed
#print axioms QCore.FbEventLoopCrossFunctionLifetime.accepted_replay_implies_exact_agreement

-- Threaded teardown and unproven loop-path equality.
#print axioms QCore.FbEventLoopCrossFunctionLifetime.unmatched_removal_without_derived_equality_poisons
#print axioms QCore.FbEventLoopCrossFunctionLifetime.poisoned_record_survives_exact_removal
#print axioms QCore.FbEventLoopCrossFunctionLifetime.unjoined_worker_destroy_cannot_end_record
#print axioms QCore.FbEventLoopCrossFunctionLifetime.unjoined_worker_release_is_never_safe
#print axioms QCore.FbEventLoopCrossFunctionLifetime.joined_concrete_destroy_ends_poisoned_worker_record
#print axioms QCore.FbEventLoopCrossFunctionLifetime.lifted_holder_destroy_never_ends_record

-- Demote-only refusal closure.
#print axioms QCore.FbEventLoopCrossFunctionLifetime.demoteStep_preserves_refused
#print axioms QCore.FbEventLoopCrossFunctionLifetime.demoteStep_propagates_to_caller

-- Concrete conformance witness.
#print axioms QCore.FbEventLoopCrossFunctionLifetime.concrete_fb_event_loop_cross_function_lifetime_witness

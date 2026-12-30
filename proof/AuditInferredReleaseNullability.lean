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
import QCore.InferredReleaseNullability

/-! Audited companion to card `FQ77-PRUNING-NARROWS-INFERRED-RELEASE`:
proves why the non-null W4 probe prunes `otlp_kvpair_destroy`'s null-return arm
and proves that `weaken_null_guarded_releases` recovers `Released { nullable: true }`
only after a fresh unpruned validation succeeds, keeping unguarded wrappers and
failing null arms fail-closed. -/

#print axioms QCore.InferredReleaseNullability.probe_prunes_null_arm
#print axioms QCore.InferredReleaseNullability.nullable_entry_keeps_both_arms
#print axioms QCore.InferredReleaseNullability.otlp_null_arm_pruned_under_probe
#print axioms QCore.InferredReleaseNullability.otlp_both_arms_reached_under_nullable
#print axioms QCore.InferredReleaseNullability.otlp_shape_clears_spurious_conflict
#print axioms QCore.InferredReleaseNullability.unguarded_wrapper_stays_nonnull
#print axioms QCore.InferredReleaseNullability.failed_null_arm_stays_nonnull
#print axioms QCore.InferredReleaseNullability.weakening_requires_validated_null_arm
#print axioms QCore.InferredReleaseNullability.conflict_cleared_iff_sound_nullable
#print axioms QCore.InferredReleaseNullability.weakenRelease_idempotent
#print axioms QCore.InferredReleaseNullability.an_exit_class_keeps_its_validated_mode
#print axioms QCore.InferredReleaseNullability.a_whole_body_is_weakened_as_before
#print axioms QCore.InferredReleaseNullability.weakening_one_class_broke_the_agreement

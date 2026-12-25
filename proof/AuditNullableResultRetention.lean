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

import QCore.NullableResultRetention

/-! Audited companion to Card U1 (§C04.14.2 nullable-result retention). -/

#print axioms QCore.NullableResultRetention.admits_matching_owned_nullability
#print axioms QCore.NullableResultRetention.rejects_mismatched_owned_nullability
#print axioms QCore.NullableResultRetention.rejects_non_owned_return_modes
#print axioms QCore.NullableResultRetention.nullable_qualifier_only_for_result
#print axioms QCore.NullableResultRetention.null_branch_cancels_tracked_retention
#print axioms QCore.NullableResultRetention.null_branch_cancels_caller_object_retention
#print axioms QCore.NullableResultRetention.null_branch_immediate_release_is_safe
#print axioms QCore.NullableResultRetention.nonnull_branch_release_after_holder_is_safe
#print axioms QCore.NullableResultRetention.nonnull_branch_release_before_holder_is_refused
#print axioms QCore.NullableResultRetention.unchecked_release_is_refused
#print axioms QCore.NullableResultRetention.nonnull_branch_leaked_holder_is_refused
#print axioms QCore.NullableResultRetention.safe_path_never_releases_held_on_active_branch

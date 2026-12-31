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

import QCore.FormalArrayElementRelease
import QCore.Vectors.FormalArrayElementReleaseVectors

/-! Audited companion to AG1-FORMAL-ARRAY-ELEMENTS-RELEASED. -/

#print axioms QCore.Vectors.FormalArrayElementReleaseVectors.admitted_vectors_hold
#print axioms QCore.FormalArrayElementRelease.admitted_iff_all_premises
#print axioms QCore.FormalArrayElementRelease.non_formal_array_is_refused
#print axioms QCore.FormalArrayElementRelease.non_counter_index_is_refused
#print axioms QCore.FormalArrayElementRelease.rebound_or_released_formal_is_refused
#print axioms QCore.FormalArrayElementRelease.non_unique_release_is_refused
#print axioms QCore.FormalArrayElementRelease.unenclosed_loop_is_refused
#print axioms QCore.FormalArrayElementRelease.invalid_null_guard_is_refused
#print axioms QCore.FormalArrayElementRelease.bound_formal_is_refused_at_runtime
#print axioms QCore.FormalArrayElementRelease.admitted_body_withholds_summary
#print axioms QCore.FormalArrayElementRelease.sweep_invariant
#print axioms QCore.FormalArrayElementRelease.sweep_never_double_releases
#print axioms QCore.FormalArrayElementRelease.sweep_only_releases_in_range
#print axioms QCore.FormalArrayElementRelease.local_custody_preserved
#print axioms QCore.FormalArrayElementRelease.repeated_sweep_double_releases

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

import QCore.MutexShareCrossUnmodeledPlace

/-! Audited parity for card `MUTEX-SHARE-CROSS-UNMODELED-PLACE-UNMEASURED`. -/

#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_branch_is_reachable_from_declared_bindings
#print axioms QCore.MutexShareCrossUnmodeledPlace.classifyDeclaredPlace_mem_fedKinds
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_transferable_never
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_refused_under_all_modes
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_capture_refused_under_mutex_share
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_capture_refused_for_any_received
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_declared_tags_refused_under_mutex_share
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_declared_place_refused
#print axioms QCore.MutexShareCrossUnmodeledPlace.third_sort_bindings_refused_fail_closed
#print axioms QCore.MutexShareCrossUnmodeledPlace.crossing_admitted_iff_modeled_protected_resource
#print axioms QCore.MutexShareCrossUnmodeledPlace.unmodeled_place_never_admitted
#print axioms QCore.MutexShareCrossUnmodeledPlace.modeled_protected_resource_admitted
#print axioms QCore.MutexShareCrossUnmodeledPlace.modeled_vs_unmodeled_contrast

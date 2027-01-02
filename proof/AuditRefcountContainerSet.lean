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

import QCore.RefcountContainerSet

/-! Audited companion to REFCOUNT-CONTAINER-REFERENCE-SET (gateway rules 13b, 13c). -/

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountContainerSet.container_destroy_never_discharges_owed
#print axioms QCore.RefcountContainerSet.uncontracted_push_and_destroy_without_drop_is_unknown
#print axioms QCore.RefcountContainerSet.borrowed_push_and_uncontracted_destroy_without_drop_is_unknown
#print axioms QCore.RefcountContainerSet.borrowed_push_and_plain_destroy_without_drop_is_unsafe
#print axioms QCore.RefcountContainerSet.container_push_and_destroy_without_drop_never_safe
#print axioms QCore.RefcountContainerSet.uncontracted_container_call_never_safe

-- Positive control theorems.
#print axioms QCore.RefcountContainerSet.explicit_local_drop_certifies_safe

-- Core replay connection theorems.
#print axioms QCore.RefcountContainerSet.replay_local_drop_is_safe
#print axioms QCore.RefcountContainerSet.replay_container_without_drop_is_not_safe

-- Master fail-closed soundness and corollaries.
#print axioms QCore.RefcountContainerSet.soundness_fail_closed
#print axioms QCore.RefcountContainerSet.unmodeled_container_drop_is_never_safe
#print axioms QCore.RefcountContainerSet.leaked_reference_is_never_safe

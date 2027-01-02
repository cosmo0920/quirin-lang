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

import QCore.RefcountKeepIntoPlace

/-! Audited companion to REFCOUNT-KEEP-INTO-PLACE (gateway rule 13b). -/

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountKeepIntoPlace.keep_into_non_plain_place_always_refused
#print axioms QCore.RefcountKeepIntoPlace.non_plain_operand_maps_to_other_and_refuses
#print axioms QCore.RefcountKeepIntoPlace.keep_of_non_plain_operand_always_refused
#print axioms QCore.RefcountKeepIntoPlace.discarded_keep_without_drop_is_not_safe
#print axioms QCore.RefcountKeepIntoPlace.keep_into_plain_local_without_drop_is_not_safe
#print axioms QCore.RefcountKeepIntoPlace.keep_of_invalid_or_undecided_binding_is_refused

-- Positive control theorems.
#print axioms QCore.RefcountKeepIntoPlace.keep_into_plain_local_balanced_with_drop_is_safe
#print axioms QCore.RefcountKeepIntoPlace.discarded_keep_balanced_by_operand_drop_is_safe

-- Master fail-closed soundness and corollaries.
#print axioms QCore.RefcountKeepIntoPlace.soundness_fail_closed
#print axioms QCore.RefcountKeepIntoPlace.leak_is_never_safe
#print axioms QCore.RefcountKeepIntoPlace.untracked_place_store_is_never_safe
#print axioms QCore.RefcountKeepIntoPlace.untracked_operand_is_never_safe

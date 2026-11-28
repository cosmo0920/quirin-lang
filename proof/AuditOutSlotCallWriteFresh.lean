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

import QCore.OutSlotCallWriteFresh

/-! Audited companion to OUT-SLOT-CALL-WRITE-FRESH-OBJECT (gateway rule 11r(9)). -/

#print axioms QCore.OutSlotCallWriteFresh.allowed_mentions_keep
#print axioms QCore.OutSlotCallWriteFresh.a_clean_object_reaches_nothing
#print axioms QCore.OutSlotCallWriteFresh.an_unlisted_mention_can_reach
#print axioms QCore.OutSlotCallWriteFresh.an_unclean_source_can_reach
#print axioms QCore.OutSlotCallWriteFresh.no_unspared_actual_designates
#print axioms QCore.OutSlotCallWriteFresh.kept_when_every_actual_is_spared
#print axioms QCore.OutSlotCallWriteFresh.transfer_sound
#print axioms QCore.OutSlotCallWriteFresh.agrees_with_eleven_r_eight
#print axioms QCore.OutSlotCallWriteFresh.transfer_agrees
#print axioms QCore.OutSlotCallWriteFresh.an_unreleased_clean_local_poisons
#print axioms QCore.OutSlotCallWriteFresh.an_unclean_released_local_poisons
#print axioms QCore.OutSlotCallWriteFresh.a_clean_released_local_keeps
#print axioms QCore.OutSlotCallWriteFresh.a_reaching_actual_beside_a_spared_local_poisons
#print axioms QCore.OutSlotCallWriteFresh.fresh_vectors_hold
#print axioms QCore.OutSlotCallWriteFresh.fresh_vectors_transfer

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

import QCore.OutSlotDirectGlobalStore
import QCore.Vectors.OutSlotDirectGlobalStoreVectors

/-! Audited companion to card OUT-SLOT-DIRECT-GLOBAL-STORE: a direct by-name
mention of a non-automatic object (other than a pointer-free read) in the
slot's own body poisons a bound out slot. -/

#print axioms QCore.OutSlotDirectGlobalStore.no_kept_stmt_designates
#print axioms QCore.OutSlotDirectGlobalStore.transfer_sound
#print axioms QCore.OutSlotDirectGlobalStore.a_static_other_mention_poisons
#print axioms QCore.OutSlotDirectGlobalStore.an_unread_ast_poisons
#print axioms QCore.OutSlotDirectGlobalStore.an_unread_stmt_poisons
#print axioms QCore.OutSlotDirectGlobalStore.kept_only_when_read_and_all_excluded
#print axioms QCore.OutSlotDirectGlobalStore.unwritten_stays_sound
#print axioms QCore.OutSlotDirectGlobalStore.the_old_reading_is_unsound
#print axioms QCore.OutSlotDirectGlobalStore.the_direct_global_store_poisons
#print axioms QCore.OutSlotDirectGlobalStore.a_pointer_free_global_read_keeps
#print axioms QCore.OutSlotDirectGlobalStore.an_automatic_store_keeps
#print axioms QCore.OutSlotDirectGlobalStore.an_unlocated_stmt_poisons
#print axioms QCore.Vectors.OutSlotDirectGlobalStoreVectors.keep_vectors_hold

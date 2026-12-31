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

import QCore.NestedOwnedSubrecordMove

-- Card `W48-QR-NESTED-OWNED-SUBRECORD-MOVE`: whole owning sub-record move-out
-- (`let j = o.inner;` lowered to `OwnershipOp::MoveOutRecord`).

-- 1. Custody conservation: no leak, no double-free, siblings untouched.
#print axioms QCore.NestedOwnedSubrecordMove.rekeyMoveOutLedger_length
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_preserves_ledger_length
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_rekeys_every_subrecord_leaf
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_leaves_no_entry_under_subpath
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_preserves_sibling_entries

-- 2. Hole tolerance and no double-drop on whole-record drop.
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_leaves_holes_in_parent
#print axioms QCore.NestedOwnedSubrecordMove.move_out_record_keeps_parent_live
#print axioms QCore.NestedOwnedSubrecordMove.drop_parent_after_move_out_preserves_dest_entries
#print axioms QCore.NestedOwnedSubrecordMove.drop_parent_tolerates_moved_holes

-- 3. Fail-closed preconditions (moved/dropped/borrowed leaf, dead parent, rebind).
#print axioms QCore.NestedOwnedSubrecordMove.move_out_from_already_moved_leaf_refuses
#print axioms QCore.NestedOwnedSubrecordMove.move_out_from_dropped_leaf_refuses
#print axioms QCore.NestedOwnedSubrecordMove.move_out_from_borrowed_leaf_refuses
#print axioms QCore.NestedOwnedSubrecordMove.move_out_from_moved_or_dropped_parent_refuses
#print axioms QCore.NestedOwnedSubrecordMove.move_out_into_existing_binding_refuses

-- 4. Fail-closed use-after-move and double-move.
#print axioms QCore.NestedOwnedSubrecordMove.moved_out_subrecord_leaf_refuses_every_use
#print axioms QCore.NestedOwnedSubrecordMove.double_move_out_same_subrecord_refuses

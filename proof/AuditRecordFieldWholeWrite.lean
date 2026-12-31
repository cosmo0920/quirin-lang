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

import QCore.RecordFieldWholeWrite

-- Card `W48-QR-RECORD-FIELD-WHOLE-WRITE`: whole sub-record field writes
-- (`o.inner = k;` for scalar sub-records and `o.inner = move k;` for owning
-- sub-records).

-- 1. Ownership conservation: no leak, no double-free, siblings untouched.
#print axioms QCore.RecordFieldWholeWrite.rekeySubrecordLedger_length
#print axioms QCore.RecordFieldWholeWrite.refill_record_preserves_ledger_length
#print axioms QCore.RecordFieldWholeWrite.refill_record_rekeys_every_source_leaf
#print axioms QCore.RecordFieldWholeWrite.refill_record_leaves_no_entry_on_source
#print axioms QCore.RecordFieldWholeWrite.refill_record_preserves_sibling_entries

-- 2. No leak of overwritten live leaf.
#print axioms QCore.RecordFieldWholeWrite.refill_over_live_leaf_refuses

-- 3. Fail-closed source preconditions (hole, borrow, moved/dropped).
#print axioms QCore.RecordFieldWholeWrite.refill_from_hole_leaf_refuses
#print axioms QCore.RecordFieldWholeWrite.refill_from_borrowed_leaf_refuses
#print axioms QCore.RecordFieldWholeWrite.refill_from_moved_or_dropped_source_refuses

-- 4. Fail-closed use-after-move on moved source binding and its leaves.
#print axioms QCore.RecordFieldWholeWrite.refill_record_marks_source_moved
#print axioms QCore.RecordFieldWholeWrite.refilled_source_refuses_every_use
#print axioms QCore.RecordFieldWholeWrite.refilled_source_leaf_refuses_every_use

-- 5. Copy without `move` on an owning sub-record remains refused (`copyOfOwned`).
#print axioms QCore.RecordFieldWholeWrite.copy_owning_subrecord_without_move_refuses

-- 6. Scalar sub-record copy preserves ownership unchanged.
#print axioms QCore.RecordFieldWholeWrite.scalar_subrecord_copy_preserves_ownership

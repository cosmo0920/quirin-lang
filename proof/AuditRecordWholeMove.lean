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

import QCore.RecordWholeMove

-- Card `W48-QR-RECORD-WHOLE-MOVE`: whole-record move (`let g = move f;`)
-- transfers every owned leaf from source to destination, marks source and its
-- leaves moved (fail-closed use-after-move), and leaves copy without `move`
-- refused at `copyOfOwned`.

-- 1. Ownership conservation: no leak, no double-free.
#print axioms QCore.RecordWholeMove.rekeyLedger_length
#print axioms QCore.RecordWholeMove.move_record_preserves_ledger_length
#print axioms QCore.RecordWholeMove.move_record_rekeys_every_live_leaf
#print axioms QCore.RecordWholeMove.move_record_leaves_no_entry_on_source
#print axioms QCore.RecordWholeMove.move_record_preserves_live_leaf_count

-- 2. Fail-closed use-after-move on moved source binding and its leaves.
#print axioms QCore.RecordWholeMove.move_record_marks_source_moved
#print axioms QCore.RecordWholeMove.moved_source_refuses_every_use
#print axioms QCore.RecordWholeMove.double_move_refuses
#print axioms QCore.RecordWholeMove.moved_source_leaf_refuses_every_use

-- 3. Copy without `move` remains refused (`copyOfOwned`).
#print axioms QCore.RecordWholeMove.copy_without_move_still_refuses
#print axioms QCore.RecordWholeMove.copy_without_move_matches_copy_reach

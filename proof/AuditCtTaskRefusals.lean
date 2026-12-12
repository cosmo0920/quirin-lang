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

import QCore.CtTaskRefusals

-- Card `CTP-2`: task-route refusal proof legs (CT02, CT04, CT05, CT18, CT19,
-- CT44, CT47), bound on route (b) from each case's own fixture to the audited
-- scoped-task, read-share, error-payload, scope-exit and transferability models.

-- CT02 (use after move capture)
#print axioms QCore.CtTaskRefusals.ct02_refusal_digest
#print axioms QCore.CtTaskRefusals.ct02_use_after_move_is_refused
#print axioms QCore.CtTaskRefusals.ct02_rollback_restores_parent_use

-- CT04 (write while read shares outstanding)
#print axioms QCore.CtTaskRefusals.ct04_refusal_digest
#print axioms QCore.CtTaskRefusals.ct04_write_while_shared_is_refused
#print axioms QCore.CtTaskRefusals.ct04_control_write_after_joins_is_admitted

-- CT05 (two FULL read-share requests)
#print axioms QCore.CtTaskRefusals.ct05_refusal_digest
#print axioms QCore.CtTaskRefusals.ct05_second_full_share_is_refused
#print axioms QCore.CtTaskRefusals.ct05_control_remainder_fits_is_admitted

-- CT18 (borrowed capture in worker error payload)
#print axioms QCore.CtTaskRefusals.ct18_refusal_digest
#print axioms QCore.CtTaskRefusals.ct18_borrowed_payload_is_refused
#print axioms QCore.CtTaskRefusals.ct18_check_refuses
#print axioms QCore.CtTaskRefusals.ct18_control_owned_payload_is_admitted

-- CT19 (parent `?` bypasses live sibling task)
#print axioms QCore.CtTaskRefusals.ct19_refusal_digest
#print axioms QCore.CtTaskRefusals.ct19_exit_with_live_sibling_is_scope_busy
#print axioms QCore.CtTaskRefusals.ct19_control_joined_sibling_is_admitted

-- CT44 (frame-owned buffer drop before join control)
#print axioms QCore.CtTaskRefusals.heap_buffer_drop_control_digest_ct44
#print axioms QCore.CtTaskRefusals.ct44_drop_before_join_is_refused
#print axioms QCore.CtTaskRefusals.ct44_control_drop_after_join_is_admitted

-- CT47 (copy capture of own<Buffer> at spawn boundary control)
#print axioms QCore.CtTaskRefusals.owned_buffer_copy_control_digest_ct47
#print axioms QCore.CtTaskRefusals.ct47_copy_capture_is_refused_for_its_mode
#print axioms QCore.CtTaskRefusals.ct47_all_three_named_contracts_are_admitted

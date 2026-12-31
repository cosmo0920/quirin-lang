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

import QCore.TaskLeafShareBounds

-- Card `W48-QR-TASK-LEAF-SHARE-BOUNDS`: per-leaf read-share and write-lease
-- bounds.

-- Per-resource independence across distinct leaves.
#print axioms QCore.TaskLeafShareBounds.open_read_leaves_other_leaves_unchanged
#print axioms QCore.TaskLeafShareBounds.open_write_leaves_other_leaves_unchanged
#print axioms QCore.TaskLeafShareBounds.two_leaves_concurrent_read_shares_reachable
#print axioms QCore.TaskLeafShareBounds.read_share_beside_write_lease_on_distinct_leaves_reachable

-- Per-resource share budget conservation and reader bound.
#print axioms QCore.TaskLeafShareBounds.open_read_adds_exact_share
#print axioms QCore.TaskLeafShareBounds.close_read_bounds
#print axioms QCore.TaskLeafShareBounds.share_budget_conserved_per_leaf

-- Per-leaf write exclusivity and read/write mutual exclusion.
#print axioms QCore.TaskLeafShareBounds.every_leaf_leases_reachable
#print axioms QCore.TaskLeafShareBounds.no_byte_has_two_write_authorities_per_leaf
#print axioms QCore.TaskLeafShareBounds.no_leaf_holds_read_and_write_together

-- Fail-closed refusals on the same resource.
#print axioms QCore.TaskLeafShareBounds.same_leaf_read_beside_write_lease_refused
#print axioms QCore.TaskLeafShareBounds.same_leaf_write_lease_beside_read_loan_refused
#print axioms QCore.TaskLeafShareBounds.over_budget_read_share_refused
#print axioms QCore.TaskLeafShareBounds.third_reader_on_same_leaf_refused
#print axioms QCore.TaskLeafShareBounds.owner_exclusive_refused_while_lent_or_leased

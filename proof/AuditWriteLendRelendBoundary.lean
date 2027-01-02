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

import QCore.WriteLendRelendBoundary

/-! Audited parity for card WRITE-LEND-RELEND (non-transitive write-lend boundary). -/

#print axioms QCore.WriteLendRelendBoundary.transitive_relend_of_any_borrow_refused
#print axioms QCore.WriteLendRelendBoundary.transitive_relend_of_range_loan_refused
#print axioms QCore.WriteLendRelendBoundary.relend_after_openWriteLend_always_refused
#print axioms QCore.WriteLendRelendBoundary.overlapping_concurrent_lend_from_owner_refused
#print axioms QCore.WriteLendRelendBoundary.whole_borrow_blocks_nonempty_lend
#print axioms QCore.WriteLendRelendBoundary.shadowing_borrower_refused
#print axioms QCore.WriteLendRelendBoundary.non_owned_source_refused
#print axioms QCore.WriteLendRelendBoundary.owner_write_inside_live_lend_refused
#print axioms QCore.WriteLendRelendBoundary.owner_read_inside_live_lend_refused
#print axioms QCore.WriteLendRelendBoundary.owner_drop_while_lent_refused
#print axioms QCore.WriteLendRelendBoundary.borrower_drop_refused
#print axioms QCore.WriteLendRelendBoundary.borrower_write_outside_lend_refused
#print axioms QCore.WriteLendRelendBoundary.direct_owner_lend_admitted
#print axioms QCore.WriteLendRelendBoundary.borrower_write_inside_lend_admitted
#print axioms QCore.WriteLendRelendBoundary.owner_access_and_drop_restored_after_return
#print axioms QCore.WriteLendRelendBoundary.disjoint_owner_lends_both_admitted_and_neither_relendable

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

import QCore.OutParameterBorrowedSlot

/-! Audited Lean companion to card `OUT-PARAMETER-BORROWED-SLOT`.

Proves fail-closed refusal of body-derived owned out-slot summaries when any
reachable exit writes a borrowed formal, a borrowed alias, a borrowed interior
pointer, an unknown/literal pointer, an unwritten slot, an unresolved nullable
site, a non-live site, or a non-heap site into `*out`, ensuring callers
attempting to free `*out` remain `Unknown` (never `Safe`), alongside positive
validation for fresh non-null and fresh-or-null heap allocation out-slot
summaries.
-/

#print axioms QCore.OutParameterBorrowedSlot.borrowed_formal_refused
#print axioms QCore.OutParameterBorrowedSlot.borrowed_alias_refused
#print axioms QCore.OutParameterBorrowedSlot.borrowed_interior_refused
#print axioms QCore.OutParameterBorrowedSlot.unknown_or_literal_refused
#print axioms QCore.OutParameterBorrowedSlot.unwritten_exit_refused
#print axioms QCore.OutParameterBorrowedSlot.nullable_unresolved_site_refused
#print axioms QCore.OutParameterBorrowedSlot.non_live_site_refused
#print axioms QCore.OutParameterBorrowedSlot.non_heap_site_refused
#print axioms QCore.OutParameterBorrowedSlot.null_only_exits_refused
#print axioms QCore.OutParameterBorrowedSlot.empty_exits_refused
#print axioms QCore.OutParameterBorrowedSlot.dual_slot_alias_refused
#print axioms QCore.OutParameterBorrowedSlot.validated_out_guarantees_fresh_identity
#print axioms QCore.OutParameterBorrowedSlot.no_summary_caller_never_safe
#print axioms QCore.OutParameterBorrowedSlot.borrowed_formal_caller_free_never_safe
#print axioms QCore.OutParameterBorrowedSlot.borrowed_alias_caller_free_never_safe
#print axioms QCore.OutParameterBorrowedSlot.fresh_nonnull_allocation_validates
#print axioms QCore.OutParameterBorrowedSlot.fresh_or_null_allocation_validates

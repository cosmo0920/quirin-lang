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

import QCore.InOutReallocSlot

/-! Audited companion to R134-5: in-out reallocated buffer slots (gateway rule 117). -/

#print axioms QCore.InOutReallocSlot.classifyFormal_requires_realloc_and_no_other
#print axioms QCore.InOutReallocSlot.discharge_requires_one_live_unheld
#print axioms QCore.InOutReallocSlot.null_exit_never_discharges
#print axioms QCore.InOutReallocSlot.published_summary_requires_validated_nonrecursive
#print axioms QCore.InOutReallocSlot.published_slot_refuses_null_caller
#print axioms QCore.InOutReallocSlot.direct_nullable_realloc_failure_leaks
#print axioms QCore.InOutReallocSlot.nonnull_direct_realloc_preserves_obligation
#print axioms QCore.InOutReallocSlot.temp_guarded_realloc_preserves_obligation
#print axioms QCore.InOutReallocSlot.temp_guarded_agrees_with_slot_move
#print axioms QCore.InOutReallocSlot.mention_vectors_hold
#print axioms QCore.InOutReallocSlot.exit_vectors_hold
#print axioms QCore.InOutReallocSlot.publication_vectors_hold

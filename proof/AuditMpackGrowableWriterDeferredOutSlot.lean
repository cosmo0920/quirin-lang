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

import QCore.MpackGrowableWriterDeferredOutSlot

/-! Audited companion to `MPACK-GROWABLE-WRITER-DEFERRED-OUT-SLOT`. -/

-- Verdict lattice helpers.
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.joinStatus_safe_left
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.joinStatus_safe_right
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.joinStatus_unknown_never_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.joinStatus_unsafe_never_safe

-- Contract vocabulary boundary (C04.14 depth-one retention & immediate out-slots).
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.depth2_retention_refused
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.deferred_out_slot_refused
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.mpack_growable_inadmissible_in_v1
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.immediate_single_call_out_slot_admitted

-- Operational two-phase growable writer lifecycle.
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.init_growable_sets_slot_null
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.destroy_growable_ok_delivers_owned_buffer
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.destroy_growable_error_keeps_slot_null
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.destroy_growable_always_clears_writer_holder

-- Fail-closed soundness and positive-control theorems.
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.deferred_undeclared_always_unknown
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.deferred_undeclared_never_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.deferred_undeclared_omitted_free_never_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.deferred_undeclared_caller_never_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.v1_fail_closed_never_misses_deferred_leak
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.immediate_out_slot_balanced_free_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.immediate_out_slot_omitted_free_unsafe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.immediate_out_slot_error_skip_free_safe
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.immediate_out_slot_error_unconditional_free_unsafe

-- Concrete conformance witness.
#print axioms QCore.MpackGrowableWriterDeferredOutSlot.concrete_mpack_growable_writer_deferred_out_slot_witness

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

import QCore.RscmByteWriterClause

/-! Audited Lean companion to card `RSCM-BYTE-WRITER-CLAUSE`.

Proves fail-closed handling for uncontracted custom byte-writers (`my_memcpy`),
byte writes on released buffers (`UseAfterRelease`), and pointer-clobbering
byte writes over active out-slots or addressed tracked pointer locals, alongside
consumer-narrowing preservation and positive controls for contracted borrowed
byte writes on live allocated or scalar buffers followed by `q_free`.
-/

#print axioms QCore.RscmByteWriterClause.bcopy_arg_position_is_one
#print axioms QCore.RscmByteWriterClause.arg0_writers_have_position_zero
#print axioms QCore.RscmByteWriterClause.buffer_write_not_callback_copier
#print axioms QCore.RscmByteWriterClause.buffer_write_not_whole_writer
#print axioms QCore.RscmByteWriterClause.bcopy_not_null_deref_object_fill
#print axioms QCore.RscmByteWriterClause.callback_copier_disjoint_from_filler
#print axioms QCore.RscmByteWriterClause.whole_writers_exact_union_of_copiers_and_fillers
#print axioms QCore.RscmByteWriterClause.uncontracted_byte_writer_is_unknown
#print axioms QCore.RscmByteWriterClause.uncontracted_byte_writer_never_safe
#print axioms QCore.RscmByteWriterClause.released_buffer_byte_write_is_unsafe
#print axioms QCore.RscmByteWriterClause.released_buffer_byte_write_never_safe
#print axioms QCore.RscmByteWriterClause.active_out_slot_clobber_is_unknown
#print axioms QCore.RscmByteWriterClause.active_out_slot_clobber_never_safe
#print axioms QCore.RscmByteWriterClause.tracked_pointer_local_clobber_is_unknown
#print axioms QCore.RscmByteWriterClause.tracked_pointer_local_clobber_never_safe
#print axioms QCore.RscmByteWriterClause.contracted_borrowed_live_buffer_certifies_safe
#print axioms QCore.RscmByteWriterClause.contracted_borrowed_fresh_buffer_disjoint_out_slot_certifies_safe
#print axioms QCore.RscmByteWriterClause.contracted_borrowed_scalar_buffer_certifies_safe
#print axioms QCore.RscmByteWriterClause.safe_iff_contracted_non_released_non_clobbering
#print axioms QCore.RscmByteWriterClause.joinVerdict_safe_right
#print axioms QCore.RscmByteWriterClause.non_safe_byte_writer_with_trailing_free_never_safe
#print axioms QCore.RscmByteWriterClause.contracted_live_byte_writer_then_free_certifies_safe

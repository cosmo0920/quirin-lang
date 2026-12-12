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

import QCore.BoundsFrameAndByteView
import QCore.Vectors.BoundsFrameAndByteViewVectors

/-! Audited companion to GLP-3 (gateway rule 14g): syntactic positive frame
check and byte-type view of a quant object. -/

#print axioms QCore.BoundsFrameAndByteView.reads_frame_refuses_write_through
#print axioms QCore.BoundsFrameAndByteView.reads_frame_refuses_stronger_callee
#print axioms QCore.BoundsFrameAndByteView.writes_frame_refuses_move_callee
#print axioms QCore.BoundsFrameAndByteView.copy_assign_address_asm_always_refused
#print axioms QCore.BoundsFrameAndByteView.return_param_needs_relation
#print axioms QCore.BoundsFrameAndByteView.frame_confirmed_missing_param_or_body_refused
#print axioms QCore.BoundsFrameAndByteView.frame_confirmed_refuses_inline_asm
#print axioms QCore.BoundsFrameAndByteView.frame_confirmed_refuses_copy_assign_or_address
#print axioms QCore.BoundsFrameAndByteView.frame_confirmed_reads_never_writes_or_escalates
#print axioms QCore.BoundsFrameAndByteView.frame_use_admitted_monotone
#print axioms QCore.BoundsFrameAndByteView.frame_confirmed_monotone_in_mode
#print axioms QCore.BoundsFrameAndByteView.byte_view_refuses_non_quant_object
#print axioms QCore.BoundsFrameAndByteView.byte_view_refuses_wider_type
#print axioms QCore.BoundsFrameAndByteView.byte_view_admitted_iff_quant_and_both_bytes
#print axioms QCore.Vectors.BoundsFrameAndByteViewVectors.frame_use_admitted_vectors_hold
#print axioms QCore.Vectors.BoundsFrameAndByteViewVectors.frame_use_admitted_vectors_count
#print axioms QCore.Vectors.BoundsFrameAndByteViewVectors.byte_view_admitted_vectors_hold
#print axioms QCore.Vectors.BoundsFrameAndByteViewVectors.byte_view_admitted_vectors_count

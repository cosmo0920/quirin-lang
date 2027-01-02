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

import QCore.W45IliPremises

/-! Audited companion to `W45-ILI-PREMISES`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45IliPremises.joinStatus_safe_left
#print axioms QCore.W45IliPremises.joinStatus_safe_right
#print axioms QCore.W45IliPremises.joinStatus_unknown_never_safe
#print axioms QCore.W45IliPremises.joinStatus_unknown_left_never_safe
#print axioms QCore.W45IliPremises.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45IliPremises.joinStatus_unsafe_absorbs_left

-- Stated rule-5l premises and header-leaf refusals.
#print axioms QCore.W45IliPremises.header_declined_when_body_writes_cursor
#print axioms QCore.W45IliPremises.header_declined_when_untracked_guard_fails
#print axioms QCore.W45IliPremises.header_declined_when_callee_frame_unproved
#print axioms QCore.W45IliPremises.header_declined_when_unbraced
#print axioms QCore.W45IliPremises.header_declined_when_head_untyped
#print axioms QCore.W45IliPremises.header_declined_when_cursor_formal
#print axioms QCore.W45IliPremises.declined_header_ordinary_init_refused
#print axioms QCore.W45IliPremises.headerVerdict_safe_iff
#print axioms QCore.W45IliPremises.admitted_header_runs_without_cleared_link

-- Rule 4 frame protection (plain vs safe).
#print axioms QCore.W45IliPremises.plain_unlink_current_unknown
#print axioms QCore.W45IliPremises.safe_unlink_current_safe_under_premises
#print axioms QCore.W45IliPremises.safe_unlink_successor_unknown

-- Element-read leaf admission and fail-closed refusals.
#print axioms QCore.W45IliPremises.element_over_declined_cursor_unknown
#print axioms QCore.W45IliPremises.element_over_untyped_head_unknown
#print axioms QCore.W45IliPremises.element_over_written_formal_unknown
#print axioms QCore.W45IliPremises.element_over_bound_formal_unknown
#print axioms QCore.W45IliPremises.element_formal_dest_unknown
#print axioms QCore.W45IliPremises.element_malformed_shape_unknown
#print axioms QCore.W45IliPremises.element_other_pointer_unknown
#print axioms QCore.W45IliPremises.element_over_admitted_cursor_safe

-- Function-level composition and concrete witness.
#print axioms QCore.W45IliPremises.refused_header_never_safe
#print axioms QCore.W45IliPremises.refused_element_never_safe
#print axioms QCore.W45IliPremises.concrete_w45_ili_premises_witness

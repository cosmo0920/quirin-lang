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

import QCore.ElaborationPathReversedSubscript
import QCore.Vectors.ElaborationPathReversedSubscriptVectors
#print axioms QCore.Vectors.ElaborationPathReversedSubscriptVectors.subscript_side_vectors_hold
#print axioms QCore.ElaborationPathReversedSubscript.normal_selects_lhs
#print axioms QCore.ElaborationPathReversedSubscript.reversed_selects_rhs
#print axioms QCore.ElaborationPathReversedSubscript.both_pointers_refused
#print axioms QCore.ElaborationPathReversedSubscript.both_integers_refused
#print axioms QCore.ElaborationPathReversedSubscript.integer_lhs_never_selected_as_base
#print axioms QCore.ElaborationPathReversedSubscript.other_operand_always_refused
#print axioms QCore.ElaborationPathReversedSubscript.selected_side_is_pointer
#print axioms QCore.ElaborationPathReversedSubscript.selected_other_side_is_integer
#print axioms QCore.ElaborationPathReversedSubscript.reversed_subscript_matches_normal_place
#print axioms QCore.ElaborationPathReversedSubscript.reversed_pointer_subscript_roots_at_pointer
#print axioms QCore.ElaborationPathReversedSubscript.reversed_array_subscript_roots_at_array
#print axioms QCore.ElaborationPathReversedSubscript.untyped_subscript_refused

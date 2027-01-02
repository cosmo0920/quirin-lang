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

import QCore.UnreadPointerPlaces

/-! Audited companion to CG11-UNREAD-POINTER-PLACES (gateway rule 10v / 10t). -/

-- General structural refusal theorems.
#print axioms QCore.UnreadPointerPlaces.no_member_step_refuses
#print axioms QCore.UnreadPointerPlaces.unlisted_form_refuses
#print axioms QCore.UnreadPointerPlaces.array_root_refuses
#print axioms QCore.UnreadPointerPlaces.element_place_refuses

-- Case (1): out-parameter dereference without contract (*pp = 0 / *pp = q_alloc()).
#print axioms QCore.UnreadPointerPlaces.out_param_deref_refuses

-- Case (2): pointer-array element write through a formal (arr[i] = 0).
#print axioms QCore.UnreadPointerPlaces.formal_pointer_array_subscript_refuses

-- Case (3): double-dereference pointer store (**ppp = 0).
#print axioms QCore.UnreadPointerPlaces.double_deref_is_element_place
#print axioms QCore.UnreadPointerPlaces.double_deref_refuses

-- Case (4): pointer-arithmetic destination (*(pp + 1) = 0).
#print axioms QCore.UnreadPointerPlaces.pointer_arithmetic_dest_refuses

-- Unified 4-class fail-closed refusal theorem.
#print axioms QCore.UnreadPointerPlaces.all_four_unread_place_classes_never_safe

-- Positive control: single-hop formal struct pointer store (s->p = 0).
#print axioms QCore.UnreadPointerPlaces.formal_struct_member_admits
#print axioms QCore.UnreadPointerPlaces.formal_struct_member_preserves_frame

-- Function-level sticky fail-closed composition.
#print axioms QCore.UnreadPointerPlaces.joinVerdict_non_safe_left
#print axioms QCore.UnreadPointerPlaces.joinVerdict_non_safe_right
#print axioms QCore.UnreadPointerPlaces.foldl_joinVerdict_non_safe
#print axioms QCore.UnreadPointerPlaces.functionVerdict_refuses_on_any_unread_place

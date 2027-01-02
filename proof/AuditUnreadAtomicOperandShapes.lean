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

import QCore.UnreadAtomicOperandShapes

/-! Audited companion to CG28-UNREAD-ATOMIC-OPERAND-SHAPES (gateway rule 11t). -/
#print axioms QCore.UnreadAtomicOperandShapes.by_pointer_builtins_lookup_all
#print axioms QCore.UnreadAtomicOperandShapes.by_pointer_builtins_route_refused
#print axioms QCore.UnreadAtomicOperandShapes.test_and_set_listed_as_rmw
#print axioms QCore.UnreadAtomicOperandShapes.named_atomic_rmw_refused
#print axioms QCore.UnreadAtomicOperandShapes.test_and_set_refused
#print axioms QCore.UnreadAtomicOperandShapes.test_and_set_never_safe_any_shape
#print axioms QCore.UnreadAtomicOperandShapes.effectful_operand_refused
#print axioms QCore.UnreadAtomicOperandShapes.by_pointer_generic_refused
#print axioms QCore.UnreadAtomicOperandShapes.by_pointer_builtin_never_safe_any_shape
#print axioms QCore.UnreadAtomicOperandShapes.pointer_valued_atomic_refused
#print axioms QCore.UnreadAtomicOperandShapes.any_unread_shape_never_safe
#print axioms QCore.UnreadAtomicOperandShapes.any_unread_shape_is_unknown
#print axioms QCore.UnreadAtomicOperandShapes.direct_scalar_fetch_add_relaxed_safe
#print axioms QCore.UnreadAtomicOperandShapes.direct_scalar_fetch_add_valid_orders_safe
#print axioms QCore.UnreadAtomicOperandShapes.direct_scalar_routed_safe

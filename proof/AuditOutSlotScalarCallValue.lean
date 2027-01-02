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

import QCore.OutSlotScalarCallValue

/-! Audited Lean companion to card `OUT-SLOT-SCALAR-CALL-VALUE`.

Proves fail-closed refusal for scalar stores whose RHS is a call or whose
pointer base is obtained from a call (or a macro-local pointer `VarDecl`
alongside a bound pointer out slot), versus positive admission for plain
direct wide-scalar stores through a distinct formal (`int *flag`) or fresh
local heap storage.
-/

#print axioms QCore.OutSlotScalarCallValue.call_valued_rhs_refused
#print axioms QCore.OutSlotScalarCallValue.call_result_pointer_refused
#print axioms QCore.OutSlotScalarCallValue.pointer_rhs_refused
#print axioms QCore.OutSlotScalarCallValue.out_slot_formal_scalar_route_refused
#print axioms QCore.OutSlotScalarCallValue.call_result_pointer_never_spares_out_slot
#print axioms QCore.OutSlotScalarCallValue.call_result_pointer_body_never_safe
#print axioms QCore.OutSlotScalarCallValue.macro_local_call_value_never_safe
#print axioms QCore.OutSlotScalarCallValue.macro_local_plain_scalar_never_spares_out_slot
#print axioms QCore.OutSlotScalarCallValue.macro_local_alongside_out_slot_never_safe
#print axioms QCore.OutSlotScalarCallValue.character_store_never_spares_formal
#print axioms QCore.OutSlotScalarCallValue.no_strict_aliasing_never_spares_formal
#print axioms QCore.OutSlotScalarCallValue.plain_formal_wide_scalar_admitted
#print axioms QCore.OutSlotScalarCallValue.plain_formal_wide_scalar_admitted_and_safe
#print axioms QCore.OutSlotScalarCallValue.fresh_local_heap_scalar_admitted_and_safe
#print axioms QCore.OutSlotScalarCallValue.safe_requires_admitted_and_spared
#print axioms QCore.OutSlotScalarCallValue.verdict_join_unknown_never_safe_left
#print axioms QCore.OutSlotScalarCallValue.verdict_join_unknown_never_safe_right

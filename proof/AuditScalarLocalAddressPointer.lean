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

import QCore.ScalarLocalAddressPointer

/-! Card **SCALAR-FORMS-LOCAL-ADDRESS-POINTER**: audit of admitting a
frame-local pointer initialized from `&scalar_local` (`T *_vp = &_uva;`),
lowering `*_vp` stores and reads to `_uva`'s own scalar place with no heap
dereference obligation, while keeping every non-local, escaping,
custody-carrying, volatile, type-punned, jump-bypassed, shadowed, or rebound
case fail-closed. -/

#print axioms QCore.ScalarLocalAddressPointer.admit_characterization
#print axioms QCore.ScalarLocalAddressPointer.non_local_storage_refused
#print axioms QCore.ScalarLocalAddressPointer.volatile_refused
#print axioms QCore.ScalarLocalAddressPointer.shadowed_refused
#print axioms QCore.ScalarLocalAddressPointer.uninitialized_refused
#print axioms QCore.ScalarLocalAddressPointer.bad_cast_refused
#print axioms QCore.ScalarLocalAddressPointer.non_scalar_target_refused
#print axioms QCore.ScalarLocalAddressPointer.jump_bypass_refused
#print axioms QCore.ScalarLocalAddressPointer.disallowed_use_refused
#print axioms QCore.ScalarLocalAddressPointer.reassigned_refused
#print axioms QCore.ScalarLocalAddressPointer.pointer_arith_refused
#print axioms QCore.ScalarLocalAddressPointer.subscript_refused
#print axioms QCore.ScalarLocalAddressPointer.escape_return_refused
#print axioms QCore.ScalarLocalAddressPointer.escape_call_refused
#print axioms QCore.ScalarLocalAddressPointer.escape_store_refused
#print axioms QCore.ScalarLocalAddressPointer.addr_of_pointer_refused
#print axioms QCore.ScalarLocalAddressPointer.addr_of_deref_refused
#print axioms QCore.ScalarLocalAddressPointer.decl_is_noop
#print axioms QCore.ScalarLocalAddressPointer.store_through_admitted_refines_forget
#print axioms QCore.ScalarLocalAddressPointer.read_through_admitted_is_noop
#print axioms QCore.ScalarLocalAddressPointer.admitted_sequence_preserves_frame
#print axioms QCore.ScalarLocalAddressPointer.owed_custody_preserved
#print axioms QCore.ScalarLocalAddressPointer.refused_never_safe

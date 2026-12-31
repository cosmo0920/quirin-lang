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

import QCore.ReturnPointerResultReads

/-! Card **W45-RETURN-POINTER-RESULT-READS**: pointer-valued return reads —
distinguishing pointer loads (`B->ptr`, `B->a->ptr`, `B->elems[i]`) from
interior addresses (`&B->F`, array-member decay `B->arr`).

Audits:
* untracked pointer-member, pointer-chain, and pointer-element loads lower to
  escape-free exits that escape no owned custody
  (`pointer_member_load_untracked_is_escape_free`,
  `pointer_chain_load_untracked_is_escape_free`,
  `pointer_element_load_untracked_is_escape_free`,
  `escape_free_load_escapes_no_owned_custody`);
* interior addresses (`&B->F` and array-member decay `B->arr`) are never
  lowered to escape-free exits, stay refused on the ordinary route, and
  require derived provenance under `admit_derived_returns`
  (`address_of_member_never_escape_free`,
  `array_member_decay_never_escape_free`,
  `ordinary_route_refuses_interior_addresses`,
  `interior_address_requires_derived_provenance`);
* union members, `volatile`/`_Atomic` members, bound roots, released roots,
  and unchecked-NULL roots stay fail-closed refused
  (`union_member_refused`, `volatile_or_atomic_refused`, `bound_root_refused`,
  `released_root_refused`, `unchecked_null_load_refused`,
  `unchecked_null_address_of_member_refused`);
* callers freeing a derived interior address or using it after freeing the base
  are accused (`derived_interior_refuses_caller_free`,
  `derived_interior_accuses_use_after_base_free`). -/

#print axioms QCore.ReturnPointerResultReads.pointer_member_load_untracked_is_escape_free
#print axioms QCore.ReturnPointerResultReads.pointer_chain_load_untracked_is_escape_free
#print axioms QCore.ReturnPointerResultReads.pointer_element_load_untracked_is_escape_free
#print axioms QCore.ReturnPointerResultReads.escape_free_load_escapes_no_owned_custody
#print axioms QCore.ReturnPointerResultReads.address_of_member_never_escape_free
#print axioms QCore.ReturnPointerResultReads.array_member_decay_never_escape_free
#print axioms QCore.ReturnPointerResultReads.ordinary_route_refuses_interior_addresses
#print axioms QCore.ReturnPointerResultReads.interior_address_requires_derived_provenance
#print axioms QCore.ReturnPointerResultReads.union_member_refused
#print axioms QCore.ReturnPointerResultReads.volatile_or_atomic_refused
#print axioms QCore.ReturnPointerResultReads.bound_root_refused
#print axioms QCore.ReturnPointerResultReads.released_root_refused
#print axioms QCore.ReturnPointerResultReads.unchecked_null_load_refused
#print axioms QCore.ReturnPointerResultReads.unchecked_null_address_of_member_refused
#print axioms QCore.ReturnPointerResultReads.derived_interior_refuses_caller_free
#print axioms QCore.ReturnPointerResultReads.derived_interior_accuses_use_after_base_free

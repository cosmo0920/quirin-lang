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

import QCore.CallResultIndirectDestination

/-! Audited Lean companion to card W44-CALL-RESULT-INDIRECT-DESTINATION.

A single whole call result (optionally under a non-`volatile`, non-`_Atomic`
scalar cast) stored through a typed indirect scalar destination (`p->f = g()`,
`a[i].f = g()`, `s.f = g()`, `p->inner.f = g()`) is admitted only when the
callee satisfies `contract_is_static_none`, the destination base and any
intermediate chains resolve, the call's argument checks pass, and the call
result carries no tracked identity.

* **Soundness of an admitted store** — premises recovered, destination place
  forgotten, no other name rebound (constraint 5i), no custody moved.
* **Fail-closed negative controls** — descriptor, owned, releasing, and
  uncontracted calls refused; pointer and `volatile`/`_Atomic` casts refused;
  unresolved base (freed/nullable), unresolved chain, failed argument check,
  and tracked temporary all refused.
* **Non-vacuity** — concrete state witnesses for direct, cast, local, freed,
  nullable, and descriptor cases. -/

-- Soundness of an admitted scalar call store.
#print axioms QCore.CallResultIndirectDestination.admitted_premises
#print axioms QCore.CallResultIndirectDestination.admitted_forgets_destination_place
#print axioms QCore.CallResultIndirectDestination.admitted_rebinds_no_other_name
#print axioms QCore.CallResultIndirectDestination.admitted_moves_no_custody

-- Fail-closed negative controls.
#print axioms QCore.CallResultIndirectDestination.descriptor_call_refused
#print axioms QCore.CallResultIndirectDestination.owned_call_refused
#print axioms QCore.CallResultIndirectDestination.releasing_call_refused
#print axioms QCore.CallResultIndirectDestination.uncontracted_call_refused
#print axioms QCore.CallResultIndirectDestination.pointer_cast_call_refused
#print axioms QCore.CallResultIndirectDestination.volatile_cast_call_refused
#print axioms QCore.CallResultIndirectDestination.unresolved_base_refused
#print axioms QCore.CallResultIndirectDestination.unresolved_chain_refused
#print axioms QCore.CallResultIndirectDestination.failed_call_argument_check_refused
#print axioms QCore.CallResultIndirectDestination.tracked_temporary_refused

-- Non-vacuity witnesses.
#print axioms QCore.CallResultIndirectDestination.direct_scalar_call_witness
#print axioms QCore.CallResultIndirectDestination.cast_scalar_call_witness
#print axioms QCore.CallResultIndirectDestination.local_struct_scalar_call_witness
#print axioms QCore.CallResultIndirectDestination.freed_base_scalar_call_witness
#print axioms QCore.CallResultIndirectDestination.nullable_base_scalar_call_witness
#print axioms QCore.CallResultIndirectDestination.descriptor_scalar_call_witness

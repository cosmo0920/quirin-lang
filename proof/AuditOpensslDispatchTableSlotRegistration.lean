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

import QCore.OpensslDispatchTableSlotRegistration

/-! Audited companion to `OPENSSL-DISPATCH-TABLE-SLOT-REGISTRATION`. -/

-- Verdict lattice helpers.
#print axioms QCore.OpensslDispatchTableSlotRegistration.joinStatus_safe_left
#print axioms QCore.OpensslDispatchTableSlotRegistration.joinStatus_safe_right
#print axioms QCore.OpensslDispatchTableSlotRegistration.joinStatus_unknown_never_safe
#print axioms QCore.OpensslDispatchTableSlotRegistration.joinStatus_unsafe_never_safe

-- C04.19.3 contract vocabulary boundary.
#print axioms QCore.OpensslDispatchTableSlotRegistration.dispatch_table_param_refused
#print axioms QCore.OpensslDispatchTableSlotRegistration.opaque_data_param_refused
#print axioms QCore.OpensslDispatchTableSlotRegistration.nested_slot_path_refused
#print axioms QCore.OpensslDispatchTableSlotRegistration.direct_fnptr_slot_registration_admitted

-- Dispatch-table initializer extraction (`OSSL_DISPATCH`).
#print axioms QCore.OpensslDispatchTableSlotRegistration.non_constant_dispatch_table_opens_slot
#print axioms QCore.OpensslDispatchTableSlotRegistration.external_dispatch_table_opens_slot
#print axioms QCore.OpensslDispatchTableSlotRegistration.mutated_dispatch_table_opens_slot
#print axioms QCore.OpensslDispatchTableSlotRegistration.dynamic_entry_opens_slot
#print axioms QCore.OpensslDispatchTableSlotRegistration.casted_non_const_entry_opens_slot
#print axioms QCore.OpensslDispatchTableSlotRegistration.terminator_stops_dispatch_scan

-- Gateway rule 12n opaque-slot decision & fail-closed soundness.
#print axioms QCore.OpensslDispatchTableSlotRegistration.missing_run_facts_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.defined_opaque_record_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.unregistered_slot_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.open_dispatch_table_slot_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.non_neutral_candidate_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.uncontracted_candidate_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.effectful_candidate_fails_closed
#print axioms QCore.OpensslDispatchTableSlotRegistration.closed_neutral_slot_certifies_safe
#print axioms QCore.OpensslDispatchTableSlotRegistration.empty_closed_registered_slot_certifies_safe
#print axioms QCore.OpensslDispatchTableSlotRegistration.ssl_free_with_unclosed_quic_slot_never_safe
#print axioms QCore.OpensslDispatchTableSlotRegistration.ssl_free_with_closed_neutral_slot_certifies_safe

-- Concrete conformance witness.
#print axioms QCore.OpensslDispatchTableSlotRegistration.concrete_openssl_dispatch_table_slot_registration_witness

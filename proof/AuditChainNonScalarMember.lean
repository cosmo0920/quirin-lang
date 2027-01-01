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

import QCore.ChainNonScalarMember

/-! Audited Lean companion to card **W44-CHAIN-NON-SCALAR-MEMBER**
(`crates/qcore-c-gateway/src/indirect_chain_access.rs`,
`crates/qcore-c-gateway/src/legacy_condition_routes.rs`,
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`). -/

-- State preservation.
#print axioms QCore.ChainNonScalarMember.admitted_read_only_preserves_state

-- Fail-closed custody and structural refusals.
#print axioms QCore.ChainNonScalarMember.non_scalar_store_destination_refuses
#print axioms QCore.ChainNonScalarMember.pointer_extraction_refuses
#print axioms QCore.ChainNonScalarMember.custody_call_actual_refuses
#print axioms QCore.ChainNonScalarMember.pointer_member_address_refuses
#print axioms QCore.ChainNonScalarMember.other_member_refuses
#print axioms QCore.ChainNonScalarMember.aggregate_in_condition_or_stmt_rhs_refuses
#print axioms QCore.ChainNonScalarMember.union_hop_refuses
#print axioms QCore.ChainNonScalarMember.incomplete_record_refuses
#print axioms QCore.ChainNonScalarMember.non_pointer_arrow_refuses
#print axioms QCore.ChainNonScalarMember.unresolved_flow_link_refuses
#print axioms QCore.ChainNonScalarMember.depth_beyond_limit_refuses
#print axioms QCore.ChainNonScalarMember.single_selection_refuses
#print axioms QCore.ChainNonScalarMember.borrowed_pointer_value_keeps_pointer_obligation

-- Non-vacuity witnesses.
#print axioms QCore.ChainNonScalarMember.witness_pointer_condition_admitted
#print axioms QCore.ChainNonScalarMember.witness_array_borrowed_actual_admitted
#print axioms QCore.ChainNonScalarMember.witness_aggregate_address_admitted
#print axioms QCore.ChainNonScalarMember.witness_pointer_store_refused
#print axioms QCore.ChainNonScalarMember.a_cast_statement_reads_scalars_only
#print axioms QCore.ChainNonScalarMember.statement_admission_implies_admission

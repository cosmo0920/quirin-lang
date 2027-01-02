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

import QCore.CallArgumentUntypedActual

/-! Audited Lean companion to card **W44-CALL-ARGUMENT-UNTYPED-ACTUAL**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/indirect_chain_access.rs`,
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`). -/

-- Monotonicity and shared-predicate preservation.
#print axioms QCore.CallArgumentUntypedActual.complete_implies_chain_readable
#print axioms QCore.CallArgumentUntypedActual.isolated_siblings_preserves_record_complete

-- Record-level fail-closed refusals.
#print axioms QCore.CallArgumentUntypedActual.union_refuses_member_address
#print axioms QCore.CallArgumentUntypedActual.ambiguous_refuses_member_address
#print axioms QCore.CallArgumentUntypedActual.malformed_body_refuses_member_address

-- Member-level fail-closed refusals.
#print axioms QCore.CallArgumentUntypedActual.bitfield_refused
#print axioms QCore.CallArgumentUntypedActual.function_pointer_refused
#print axioms QCore.CallArgumentUntypedActual.anonymous_union_arm_refused
#print axioms QCore.CallArgumentUntypedActual.inline_aggregate_refused
#print axioms QCore.CallArgumentUntypedActual.volatile_or_atomic_refused
#print axioms QCore.CallArgumentUntypedActual.pointer_and_pointer_array_refused
#print axioms QCore.CallArgumentUntypedActual.colliding_member_refused

-- Position-level and withheld-callee fail-closed refusals.
#print axioms QCore.CallArgumentUntypedActual.custody_positions_refused
#print axioms QCore.CallArgumentUntypedActual.beyond_and_uncontracted_refused
#print axioms QCore.CallArgumentUntypedActual.withheld_callee_refused

-- Base liveness / nullability obligations.
#print axioms QCore.CallArgumentUntypedActual.freed_base_accused_uaf
#print axioms QCore.CallArgumentUntypedActual.nullable_base_refused_unknown

-- Positive admission.
#print axioms QCore.CallArgumentUntypedActual.clean_members_admitted_at_borrowed_and_tail

-- Non-vacuity witnesses.
#print axioms QCore.CallArgumentUntypedActual.witness_isolated_siblings_member_address_admitted
#print axioms QCore.CallArgumentUntypedActual.witness_custody_release_refused
#print axioms QCore.CallArgumentUntypedActual.witness_union_member_address_refused
#print axioms QCore.CallArgumentUntypedActual.witness_volatile_member_address_refused
#print axioms QCore.CallArgumentUntypedActual.witness_anonymous_union_arm_refused

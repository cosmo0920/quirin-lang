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

import QCore.ChainIncompleteRecord

/-! Audited Lean companion to card **W44-CHAIN-INCOMPLETE-RECORD**
(`crates/qcore-c-gateway/src/typed_field_access.rs`,
`crates/qcore-c-gateway/src/indirect_chain_access.rs`). -/

-- Monotonicity and shared-predicate preservation.
#print axioms QCore.ChainIncompleteRecord.complete_implies_chain_readable
#print axioms QCore.ChainIncompleteRecord.isolated_siblings_preserves_incomplete

-- Record-level fail-closed refusals.
#print axioms QCore.ChainIncompleteRecord.union_never_chain_readable
#print axioms QCore.ChainIncompleteRecord.ambiguous_never_chain_readable
#print axioms QCore.ChainIncompleteRecord.malformed_body_never_chain_readable
#print axioms QCore.ChainIncompleteRecord.union_refuses_link_and_leaf
#print axioms QCore.ChainIncompleteRecord.ambiguous_refuses_link_and_leaf

-- Member-level fail-closed refusals.
#print axioms QCore.ChainIncompleteRecord.bitfield_refused_as_link_and_leaf
#print axioms QCore.ChainIncompleteRecord.function_pointer_refused_as_link_and_leaf
#print axioms QCore.ChainIncompleteRecord.inline_aggregate_refused_as_link_and_leaf
#print axioms QCore.ChainIncompleteRecord.volatile_or_atomic_refused_as_link_and_leaf
#print axioms QCore.ChainIncompleteRecord.colliding_member_refused_as_link_and_leaf

-- Positive admission.
#print axioms QCore.ChainIncompleteRecord.clean_link_and_scalar_admitted_with_isolated_siblings

-- Non-vacuity witnesses.
#print axioms QCore.ChainIncompleteRecord.witness_isolated_siblings_admitted
#print axioms QCore.ChainIncompleteRecord.witness_union_refused
#print axioms QCore.ChainIncompleteRecord.witness_two_def_refused
#print axioms QCore.ChainIncompleteRecord.witness_bitfield_access_refused
#print axioms QCore.ChainIncompleteRecord.witness_volatile_access_refused

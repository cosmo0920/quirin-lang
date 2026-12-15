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

import QCore.OpensslLookupHandshakeInvocations

/-! Card **OPENSSL-LOOKUP-METHOD-HANDSHAKE-INVOCATIONS** (gateway rule 12n,
C04.19.3, C04.18.9): the lookups a handshake reads through.

The handshake's unstated-slots statement drops the lookup methods' conjunct,
and the built-in lookup premise gains a statement of a read; where the
get_by_subject slot is stated and the read statement holds, the dropped
conjunct holds, and the narrowed statement alone does not entail it; a
statement drops the lookup kind only when get_by_subject is stated; and
stating the slot never improves a verdict.

The Rust boundary is pinned by the `quirin-provider-openssl` checker test
`a_drifted_lookup_read_is_refused`,
`crates/qcore-frontend/tests/premise_formula.rs`
(`the_openssl_formulas_are_the_lean_definitions`) and
`crates/qcore-c-gateway/tests/openssl_undeclared_handshake_callbacks.rs`. -/

-- The statements.
#print axioms QCore.OpensslLookupHandshakeInvocations.the_statements_are_well_formed

-- Nothing the dropped conjunct covered is lost.
#print axioms QCore.OpensslLookupHandshakeInvocations.the_context_set_is_read
#print axioms QCore.OpensslLookupHandshakeInvocations.eval_read
#print axioms QCore.OpensslLookupHandshakeInvocations.eval_dropped
#print axioms QCore.OpensslLookupHandshakeInvocations.the_dropped_conjunct_is_recovered
#print axioms QCore.OpensslLookupHandshakeInvocations.the_handshake_statement_holds_in_leaky
#print axioms QCore.OpensslLookupHandshakeInvocations.the_dropped_conjunct_fails_in_leaky
#print axioms QCore.OpensslLookupHandshakeInvocations.the_handshake_statement_alone_leaves_the_lookups_uncovered

-- A statement drops a kind only when its slots are stated.
#print axioms QCore.OpensslLookupHandshakeInvocations.the_old_vector_was_honest_without_the_slot
#print axioms QCore.OpensslLookupHandshakeInvocations.dropping_the_lookup_kind_needs_get_by_subject_stated
#print axioms QCore.OpensslLookupHandshakeInvocations.the_handshake_vector_is_honest_with_the_slot
#print axioms QCore.OpensslLookupHandshakeInvocations.the_handshake_vector_is_dishonest_without_the_slot

-- Stating the slot never improves a verdict.
#print axioms QCore.OpensslLookupHandshakeInvocations.stating_get_by_subject_never_improves_a_verdict
#print axioms QCore.OpensslLookupHandshakeInvocations.a_closed_empty_or_identity_set_keeps_the_row_safe
#print axioms QCore.OpensslLookupHandshakeInvocations.a_candidate_that_is_not_the_identity_refuses

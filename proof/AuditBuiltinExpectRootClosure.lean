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

import QCore.BuiltinExpectRootClosure
import QCore.Vectors.BuiltinExpectRootClosureVectors

/-! Audited Lean companion to card FQ-24 (follow-up
K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b amended).

The model states the custody closures' reading of `__builtin_expect(e, k)`
over expressions carrying the binding events of `QCore.TypedRootDeclarations`:
with a literal hint the wrapper reads as its operand (events and `may_bind`),
which is C's evaluation of the wrapper; the amended reading binds and names
only what the call reading bound and named; a non-literal hint keeps the call
reading and an event inside the operand still binds. The admitted hint kinds
are exactly the literals, bound to Rust by the single-source decision vectors. Faithful C token and AST extraction and the
Rust-to-Lean correspondence are explicit review premises, per standing
constraint 28; the generated vector theorems bind the admission vectors and the
gateway suite `k5_builtin_expect_root_closure` exercises the correspondence.
-/

#print axioms QCore.BuiltinExpectRootClosure.a_literal_wrapper_reads_as_its_operand
#print axioms QCore.BuiltinExpectRootClosure.a_literal_wrapper_evaluates_as_its_operand
#print axioms QCore.BuiltinExpectRootClosure.events_within
#print axioms QCore.BuiltinExpectRootClosure.mayBind_within
#print axioms QCore.BuiltinExpectRootClosure.bound_mono
#print axioms QCore.BuiltinExpectRootClosure.the_reading_binds_within_the_call_reading
#print axioms QCore.BuiltinExpectRootClosure.the_reading_may_bind_within_the_call_reading
#print axioms QCore.BuiltinExpectRootClosure.a_non_literal_hint_keeps_the_call_reading
#print axioms QCore.BuiltinExpectRootClosure.a_non_literal_hint_binds_the_operand_roots
#print axioms QCore.BuiltinExpectRootClosure.a_call_inside_the_operand_still_binds
#print axioms QCore.BuiltinExpectRootClosure.an_assignment_inside_the_operand_still_binds
#print axioms QCore.BuiltinExpectRootClosure.admitted_nodes_are_literals
#print axioms QCore.BuiltinExpectRootClosure.nodeVectors_match
#print axioms QCore.BuiltinExpectRootClosure.admitted_tokens_are_literals
#print axioms QCore.BuiltinExpectRootClosure.the_token_spellings_are_rule_5h
#print axioms QCore.BuiltinExpectRootClosure.the_timers_next_root_is_served
#print axioms QCore.BuiltinExpectRootClosure.the_call_reading_named_the_root
#print axioms QCore.Vectors.BuiltinExpectRootClosureVectors.hint_spelling_vectors_hold
#print axioms QCore.Vectors.BuiltinExpectRootClosureVectors.hint_node_vectors_hold

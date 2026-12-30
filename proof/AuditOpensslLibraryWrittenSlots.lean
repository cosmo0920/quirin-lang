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

import QCore.OpensslLibraryWrittenSlots

/-! Card **FQ-32** (OPENSSL-CT-VALIDATION-LIBRARY-WRITER; gateway rule 12n,
C04.19.3, C04.18, C04.18.9): a stated slot the library also writes itself.

The CT validation slot's library writers (`SSL_CTX_enable_ct`,
`SSL_enable_ct`) are accounted for by the page and never listed writers; a
declaration stating the slot names the library-value premise
`openssl_builtin_slot_callbacks`, and only such a declaration does; the
premise makes every value of the slot a candidate the run decides or inert;
and stating the slot never improves a verdict.

The Rust boundary is pinned by the `quirin-provider-openssl` checker test
`a_drifted_library_written_slot_reading_is_refused`,
`crates/qcore-frontend/tests/premise_formula.rs` (the formula's tree) and
`crates/qcore-c-gateway/tests/openssl_undeclared_handshake_callbacks.rs`. -/

-- The formula is well formed.
#print axioms QCore.PremiseFormula.builtin_slot_formula_wf

-- A library writer is accounted for, never a listed writer.
#print axioms QCore.OpensslLibraryWrittenSlots.a_library_writer_listed_as_a_writer_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.a_named_function_is_accounted_for
#print axioms QCore.OpensslLibraryWrittenSlots.an_unaccounted_name_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.a_library_writer_no_longer_named_refuses

-- The premise stands exactly beside a library-written slot.
#print axioms QCore.OpensslLibraryWrittenSlots.a_library_written_invocation_needs_the_premise
#print axioms QCore.OpensslLibraryWrittenSlots.the_premise_needs_a_library_written_invocation
#print axioms QCore.OpensslLibraryWrittenSlots.dropping_the_premise_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.a_premise_without_a_library_written_slot_refuses

-- What the premise states.
#print axioms QCore.OpensslLibraryWrittenSlots.eval_builtinSlot
#print axioms QCore.OpensslLibraryWrittenSlots.a_slot_value_is_a_candidate_or_inert

-- Declared library writers (card OPENSSL-CT-ENABLE-DECLARATIONS).
#print axioms QCore.OpensslLibraryWrittenSlots.a_declared_library_writer_needs_the_premise
#print axioms QCore.OpensslLibraryWrittenSlots.a_declared_library_writer_registers_nothing
#print axioms QCore.OpensslLibraryWrittenSlots.dropping_the_premise_from_a_library_writer_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.a_library_writer_registering_a_slot_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.the_premise_needs_an_invocation_or_library_writer
#print axioms QCore.OpensslLibraryWrittenSlots.a_premise_without_invocation_or_library_writer_refuses
#print axioms QCore.OpensslLibraryWrittenSlots.a_library_writer_preserves_slot_safety

-- Stating the slot never improves a verdict.
#print axioms QCore.OpensslLibraryWrittenSlots.stating_the_library_written_slot_never_improves_a_verdict

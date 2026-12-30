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

import QCore.TypedefAliasActual
import QCore.Vectors.TypedefAliasActualVectors

/-! Audited companion to FQ-12 (CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL, gateway rule 61a). -/

#print axioms QCore.TypedefAliasActual.a_missing_fact_never_admits
#print axioms QCore.TypedefAliasActual.every_fact_holds_when_admitted
#print axioms QCore.TypedefAliasActual.an_admitted_base_reads_as_its_keyword_spelling
#print axioms QCore.TypedefAliasActual.the_obligation_is_the_keyword_spellings
#print axioms QCore.TypedefAliasActual.a_refused_alias_keeps_the_refusal
#print axioms QCore.TypedefAliasActual.a_non_pointer_member_keeps_the_refusal
#print axioms QCore.TypedefAliasActual.a_refused_reading_is_never_a_candidate
#print axioms QCore.TypedefAliasActual.a_non_admitting_position_reads_no_alias
#print axioms QCore.TypedefAliasActual.an_uncast_statement_reads_no_alias
#print axioms QCore.TypedefAliasActual.a_spelled_statement_reads_the_positions_alias
#print axioms QCore.TypedefAliasActual.a_read_member_is_the_designated_pointer
#print axioms QCore.TypedefAliasActual.a_name_spelled_twice_is_never_read
#print axioms QCore.TypedefAliasActual.a_nested_member_is_never_read
#print axioms QCore.TypedefAliasActual.a_missing_keyword_partial_fact_never_admits
#print axioms QCore.TypedefAliasActual.every_keyword_partial_fact_holds_when_admitted
#print axioms QCore.TypedefAliasActual.a_complete_struct_keeps_the_shared_pointer_member_answer
#print axioms QCore.TypedefAliasActual.a_keyword_partial_read_is_the_designated_pointer
#print axioms QCore.TypedefAliasActual.a_keyword_partial_read_at_non_admitting_position_is_refused
#print axioms QCore.TypedefAliasActual.a_keyword_partial_read_in_uncast_statement_is_refused
#print axioms QCore.TypedefAliasActual.an_incomplete_or_union_keyword_base_keeps_the_refusal
#print axioms QCore.TypedefAliasActual.a_keyword_partial_read_carries_w44_base_obligations

#print axioms QCore.Vectors.TypedefAliasActualVectors.admits_vectors_hold
#print axioms QCore.Vectors.TypedefAliasActualVectors.admits_keyword_partial_vectors_hold

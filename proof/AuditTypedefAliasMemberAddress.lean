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

import QCore.TypedefAliasMemberAddress
import QCore.Vectors.TypedefAliasMemberAddressVectors

/-! Audited companion to FQ-21 (K1-TYPEDEF-ROOT-BOUND-MEMBER-ADDRESS, gateway rule 61b). -/

#print axioms QCore.TypedefAliasMemberAddress.a_missing_fact_never_admits
#print axioms QCore.TypedefAliasMemberAddress.every_fact_holds_when_admitted
#print axioms QCore.TypedefAliasMemberAddress.an_admitted_base_reads_as_its_keyword_spelling
#print axioms QCore.TypedefAliasMemberAddress.the_obligation_is_the_keyword_spellings
#print axioms QCore.TypedefAliasMemberAddress.a_member_address_is_never_pointer_valued
#print axioms QCore.TypedefAliasMemberAddress.a_refused_alias_keeps_the_refusal
#print axioms QCore.TypedefAliasMemberAddress.an_unclassed_member_keeps_the_refusal
#print axioms QCore.TypedefAliasMemberAddress.a_refused_reading_is_never_a_candidate
#print axioms QCore.TypedefAliasMemberAddress.a_non_admitting_position_reads_no_alias
#print axioms QCore.TypedefAliasMemberAddress.an_uncast_statement_reads_no_alias
#print axioms QCore.TypedefAliasMemberAddress.a_spelled_statement_reads_the_positions_alias

#print axioms QCore.Vectors.TypedefAliasMemberAddressVectors.admits_vectors_hold

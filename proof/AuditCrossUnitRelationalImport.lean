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

import QCore.CrossUnitRelationalImport

/-! Card CROSS-UNIT-RELATIONAL-IMPORT: every public theorem of the one-hop
relational import channel is audited. -/

#print axioms QCore.CrossUnitRelationalImport.a_row_that_cannot_cross_is_withheld
#print axioms QCore.CrossUnitRelationalImport.an_open_name_is_withheld
#print axioms QCore.CrossUnitRelationalImport.every_premise_is_exported
#print axioms QCore.CrossUnitRelationalImport.firstRefusal_none_iff
#print axioms QCore.CrossUnitRelationalImport.admitted_iff
#print axioms QCore.CrossUnitRelationalImport.a_failed_condition_withdraws
#print axioms QCore.CrossUnitRelationalImport.an_imported_relation_is_the_replay
#print axioms QCore.CrossUnitRelationalImport.an_imported_edge_selects_the_home_class
#print axioms QCore.CrossUnitRelationalImport.an_admitted_base_stands
#print axioms QCore.CrossUnitRelationalImport.a_different_link_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_stale_home_withdraws
#print axioms QCore.CrossUnitRelationalImport.an_imported_home_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_caller_declaration_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_different_replay_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_changed_table_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_refuted_body_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_refuted_base_withdraws
#print axioms QCore.CrossUnitRelationalImport.a_changed_base_withdraws
#print axioms QCore.CrossUnitRelationalImport.an_uncarried_premise_withdraws
#print axioms QCore.CrossUnitRelationalImport.no_carried_premise_is_dropped
#print axioms QCore.CrossUnitRelationalImport.a_declared_disposition_wins
#print axioms QCore.CrossUnitRelationalImport.the_export_vectors_are_export
#print axioms QCore.CrossUnitRelationalImport.the_check_vectors_are_decide

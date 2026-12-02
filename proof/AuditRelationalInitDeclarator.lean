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

import QCore.RelationalInitDeclarator

/-! Audited companion to RELATIONAL-INIT-DECLARATOR (gateway rule 11r, (10)). -/

#print axioms QCore.RelationalInitDeclarator.execList_append
#print axioms QCore.RelationalInitDeclarator.declaration_is_assignment
#print axioms QCore.RelationalInitDeclarator.split_program_equivalent
#print axioms QCore.RelationalInitDeclarator.call_evaluated_once
#print axioms QCore.RelationalInitDeclarator.the_object_holds_the_returned_value
#print axioms QCore.RelationalInitDeclarator.admitted_type_preserves_int
#print axioms QCore.RelationalInitDeclarator.unsigned_reading_is_unsound
#print axioms QCore.RelationalInitDeclarator.char_reading_is_unsound
#print axioms QCore.RelationalInitDeclarator.type_vectors_hold

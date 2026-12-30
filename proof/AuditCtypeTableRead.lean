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

import QCore.CtypeTableRead
#print axioms QCore.CtypeTableRead.vectors_match
#print axioms QCore.CtypeTableRead.admission_needs_every_fact
#print axioms QCore.CtypeTableRead.store_is_refused
#print axioms QCore.CtypeTableRead.address_is_refused
#print axioms QCore.CtypeTableRead.pointer_read_is_refused
#print axioms QCore.CtypeTableRead.local_definition_is_refused
#print axioms QCore.CtypeTableRead.non_const_table_is_refused
#print axioms QCore.CtypeTableRead.non_zero_actuals_is_refused
#print axioms QCore.CtypeTableRead.unknown_accessor_is_refused
#print axioms QCore.CtypeTableRead.index_obligations_preserved
#print axioms QCore.CtypeTableRead.refused_index_refuses_table_read
#print axioms QCore.CtypeTableRead.ineligible_table_refuses
#print axioms QCore.CtypeTableRead.custody_neutral_on_pure_index

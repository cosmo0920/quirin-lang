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

import QCore.ElaboratorFootprintlessCalls

/-! Audited companion to CG05-ELABORATOR-FOOTPRINTLESS-CALLS. -/

#print axioms QCore.ElaboratorFootprintlessCalls.footprintless_call_fails_unordered_check
#print axioms QCore.ElaboratorFootprintlessCalls.statement_with_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.statement_safe_implies_all_calls_have_footprint
#print axioms QCore.ElaboratorFootprintlessCalls.condition_with_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.return_with_footprintless_leading_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.comma_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.compound_assign_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.cast_sequence_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.condition_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.return_footprintless_call_refused
#print axioms QCore.ElaboratorFootprintlessCalls.contracted_comma_sequence_admitted
#print axioms QCore.ElaboratorFootprintlessCalls.contracted_compound_assign_admitted
#print axioms QCore.ElaboratorFootprintlessCalls.conformance_vectors_hold

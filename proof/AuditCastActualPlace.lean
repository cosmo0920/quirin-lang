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

import QCore.CastActualPlace

/-! Audited companion to CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 3 (gateway rule 12h, amended; narrowed by R12H-NARROW). -/

#print axioms QCore.CastActualPlace.place_view_vectors_hold
#print axioms QCore.CastActualPlace.only_a_call_actual_is_uncast
#print axioms QCore.CastActualPlace.a_qualified_view_is_kept
#print axioms QCore.CastActualPlace.the_table_is_the_typed_actual_table
#print axioms QCore.CastActualPlace.a_punned_view_is_never_removed
#print axioms QCore.CastActualPlace.an_unclassified_pointee_is_never_removed
#print axioms QCore.CastActualPlace.the_narrowed_table_refines_round_3
#print axioms QCore.CastActualPlace.a_removed_view_is_the_place

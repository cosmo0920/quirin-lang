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

import QCore.NullTravelledCheckTriage

/-! Audited companion to NULL-TRAVELLED-CHECK-TRIAGE (gateway rules 14r, 14v, 15q-15t). -/

#print axioms QCore.NullTravelledCheckTriage.infeasible_travelled_check_sound
#print axioms QCore.NullTravelledCheckTriage.validated_witness_travelled_check_sound
#print axioms QCore.NullTravelledCheckTriage.unresolved_travelled_check_fail_closed
#print axioms QCore.NullTravelledCheckTriage.triage_three_way_classification
#print axioms QCore.NullTravelledCheckTriage.non_infeasible_never_safe
#print axioms QCore.NullTravelledCheckTriage.only_exact_witness_produces_unsafe
#print axioms QCore.NullTravelledCheckTriage.inexact_reach_never_safe_or_unsafe
#print axioms QCore.NullTravelledCheckTriage.incomplete_search_never_safe
#print axioms QCore.NullTravelledCheckTriage.weak_source_not_searched_fails_closed
#print axioms QCore.NullTravelledCheckTriage.withdrawn_dependency_demotes_infeasible
#print axioms QCore.NullTravelledCheckTriage.unexported_definition_cannot_fire

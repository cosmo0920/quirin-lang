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

import QCore.NullLookupTieInfeasibility

/-! Audited companion to card NULL-LOOKUP-TIE-INFEASIBILITY: dereferencing a
nullable lookup result under an unproved tie or flag condition without a direct
non-null guard stays fail-closed (never `Safe`, never rule 15t `infeasible`),
while a direct non-null guard certifies `Safe`. -/

#print axioms QCore.NullLookupTieInfeasibility.direct_non_null_guard_certifies_safe
#print axioms QCore.NullLookupTieInfeasibility.candidate_verdict_never_safe
#print axioms QCore.NullLookupTieInfeasibility.unproved_tie_never_safe
#print axioms QCore.NullLookupTieInfeasibility.unproved_flag_never_safe
#print axioms QCore.NullLookupTieInfeasibility.unguarded_lookup_never_safe
#print axioms QCore.NullLookupTieInfeasibility.safe_requires_direct_non_null_guard
#print axioms QCore.NullLookupTieInfeasibility.no_safe_without_direct_guard
#print axioms QCore.NullLookupTieInfeasibility.tied_non_null_path_is_refused_and_unknown
#print axioms QCore.NullLookupTieInfeasibility.refused_tie_never_concludes_infeasible
#print axioms QCore.NullLookupTieInfeasibility.correlated_flag_stays_unknown_and_not_infeasible
#print axioms QCore.NullLookupTieInfeasibility.tied_null_path_is_unsafe
#print axioms QCore.NullLookupTieInfeasibility.unproved_flag_free_lookup_is_unsafe
#print axioms QCore.NullLookupTieInfeasibility.tie_infeasibility_vectors_hold

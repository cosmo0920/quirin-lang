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

import QCore.QrlibStaticReferences

-- Card `W48-QRLIB-STATIC-REFERENCES`: transitive archive-member closure,
-- exclusion of unreachable members, exact external-undefined premise
-- characterization, and fail-closed verification.

#print axioms QCore.QrlibStaticReferences.seed_mem_pullClosure
#print axioms QCore.QrlibStaticReferences.pullClosure_closed_under_internal_edges
#print axioms QCore.QrlibStaticReferences.pullClosure_iff_reachable
#print axioms QCore.QrlibStaticReferences.unreachable_member_excluded
#print axioms QCore.QrlibStaticReferences.mem_externalUndefined_iff
#print axioms QCore.QrlibStaticReferences.unreachable_undefined_excluded
#print axioms QCore.QrlibStaticReferences.missing_premise_rejected
#print axioms QCore.QrlibStaticReferences.extra_premise_rejected
#print axioms QCore.QrlibStaticReferences.exact_premises_accepted
#print axioms QCore.QrlibStaticReferences.sample_transitive_closure_extracts_ext_dep_only
#print axioms QCore.QrlibStaticReferences.sample_tampering_rejected_and_exact_accepted
#print axioms QCore.QrlibStaticReferences.self_contained_archive_has_empty_premises

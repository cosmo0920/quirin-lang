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

import QCore.JoinedProvenanceReleaseNullable

/-! Audited companion to `JOINED-PROVENANCE-RELEASE-NULLABLE`. -/

-- `release_site` pointer + contract + `nullable_sites` premise gate.
#print axioms QCore.JoinedProvenanceReleaseNullable.nullable_site_refuses_release
#print axioms QCore.JoinedProvenanceReleaseNullable.nullable_site_refuses_even_for_nullable_release_contract
#print axioms QCore.JoinedProvenanceReleaseNullable.unguarded_pointer_refuses_release
#print axioms QCore.JoinedProvenanceReleaseNullable.release_site_independent_of_contract_nullability
#print axioms QCore.JoinedProvenanceReleaseNullable.nullable_site_always_in_blockers
#print axioms QCore.JoinedProvenanceReleaseNullable.settling_requires_nonnull_pointer_and_non_nullable_site
#print axioms QCore.JoinedProvenanceReleaseNullable.guarded_non_nullable_site_settles

-- Verdict boundary and unknown-identity preservation.
#print axioms QCore.JoinedProvenanceReleaseNullable.nullable_site_never_certifies_safe
#print axioms QCore.JoinedProvenanceReleaseNullable.unguarded_pointer_never_certifies_safe
#print axioms QCore.JoinedProvenanceReleaseNullable.settled_unknown_alias_still_not_safe
#print axioms QCore.JoinedProvenanceReleaseNullable.guarded_known_nonnull_release_certifies_safe
#print axioms QCore.JoinedProvenanceReleaseNullable.unguarded_known_nullable_release_fails_closed

-- Concrete operational soundness witnesses.
#print axioms QCore.JoinedProvenanceReleaseNullable.nullable_alloc_unguarded_nonnull_free_violates_precondition
#print axioms QCore.JoinedProvenanceReleaseNullable.joined_nullable_alloc_unguarded_violates_precondition
#print axioms QCore.JoinedProvenanceReleaseNullable.guarded_nonnull_alloc_satisfies_precondition_and_no_leak
#print axioms QCore.JoinedProvenanceReleaseNullable.guarded_nullable_alloc_satisfies_precondition_and_no_leak

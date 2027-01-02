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

import QCore.NullLookupSourceDependency

/-! Audited companion to card NULL-LOOKUP-SOURCE-DEPENDENCY: absent or nullable
allocator/lookup contracts never certify an unguarded dereference `Safe`,
whereas an explicit non-null contract (with a proved non-null base for derived
lookups) or an explicit `if (!p)` guard certifies `Safe`. -/

#print axioms QCore.NullLookupSourceDependency.absent_contract_unguarded_is_unknown
#print axioms QCore.NullLookupSourceDependency.absent_contract_unguarded_never_safe
#print axioms QCore.NullLookupSourceDependency.nullable_alloc_unguarded_is_unsafe
#print axioms QCore.NullLookupSourceDependency.nullable_alloc_unguarded_never_safe
#print axioms QCore.NullLookupSourceDependency.nullable_lookup_unguarded_never_safe
#print axioms QCore.NullLookupSourceDependency.nonnull_lookup_maybe_base_unguarded_never_safe
#print axioms QCore.NullLookupSourceDependency.nonnull_alloc_certifies_safe
#print axioms QCore.NullLookupSourceDependency.nonnull_lookup_with_proved_base_certifies_safe
#print axioms QCore.NullLookupSourceDependency.explicit_guard_always_certifies_safe
#print axioms QCore.NullLookupSourceDependency.safe_iff_guard_or_proved_nonnull_contract
#print axioms QCore.NullLookupSourceDependency.weakening_alloc_contract_revokes_safe
#print axioms QCore.NullLookupSourceDependency.weakening_lookup_contract_revokes_safe
#print axioms QCore.NullLookupSourceDependency.unguarded_safe_requires_recorded_dependency
#print axioms QCore.NullLookupSourceDependency.refused_nullable_lookup_never_concludes_infeasible
#print axioms QCore.NullLookupSourceDependency.source_dependency_vectors_hold

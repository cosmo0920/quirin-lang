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

import QCore.CachedMemoryInvalidation
import QCore.Vectors.CachedMemoryInvalidationVectors

/-! Audited companion to gateway rule 15u (`QCore.CachedMemoryInvalidation`). -/

#print axioms QCore.CachedMemoryInvalidation.mentions_empty_false
#print axioms QCore.CachedMemoryInvalidation.untracked_forgets_entry
#print axioms QCore.CachedMemoryInvalidation.untracked_clears_cache
#print axioms QCore.CachedMemoryInvalidation.mentioned_entry_forgotten
#print axioms QCore.CachedMemoryInvalidation.mentioned_entry_not_in_cache
#print axioms QCore.CachedMemoryInvalidation.disjoint_entry_retained
#print axioms QCore.CachedMemoryInvalidation.forget_mentions_subset

#print axioms QCore.Vectors.CachedMemoryInvalidationVectors.mentions_vectors_hold
#print axioms QCore.Vectors.CachedMemoryInvalidationVectors.mentions_vectors_count
#print axioms QCore.Vectors.CachedMemoryInvalidationVectors.retain_after_assign_vectors_hold
#print axioms QCore.Vectors.CachedMemoryInvalidationVectors.retain_after_assign_vectors_count

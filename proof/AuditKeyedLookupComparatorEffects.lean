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

import QCore.KeyedLookupComparatorEffects

#print axioms QCore.KeyedLookupComparatorEffects.accept_declaration_needs_every_fact
#print axioms QCore.KeyedLookupComparatorEffects.accept_body_needs_every_fact
#print axioms QCore.KeyedLookupComparatorEffects.accept_both_requires_each
#print axioms QCore.KeyedLookupComparatorEffects.undeclared_external_comparator_refused
#print axioms QCore.KeyedLookupComparatorEffects.mutating_or_releasing_comparator_refused
#print axioms QCore.KeyedLookupComparatorEffects.chain_preserving_comparators_preserve_state_and_membership
#print axioms QCore.KeyedLookupComparatorEffects.declaration_vectors_hold
#print axioms QCore.KeyedLookupComparatorEffects.body_vectors_hold
#print axioms QCore.KeyedLookupComparatorEffects.both_comparator_vectors_hold

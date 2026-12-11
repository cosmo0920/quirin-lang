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

import QCore.DerivedNullPremiseAndLiteralFallback
import QCore.Vectors.DerivedNullPremiseAndLiteralFallbackVectors

/-! Audited companion to R135-4 (gateway rule 120: target-free `Derived(Borrowed)` null-deref premise and read-only string-literal formal fallback). -/
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.relied_on_derived_borrowed_premise_is_listed
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.tracked_binding_is_never_premised
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.non_borrowed_derived_or_mixed_is_never_premised
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.widened_known_or_null_joined_is_never_premised
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.identity_agrees_with_rule_14n
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.premised_vectors_hold
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.non_readonly_use_withholds_fallback
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.ambiguous_literal_withholds_fallback
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.literal_fallback_requires_literal_rebind
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.literal_fallback_changes_no_obligation
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.bound_destination_keeps_old_transfer
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.unbound_admitted_fallback_leaves_unbound_and_silent
#print axioms QCore.DerivedNullPremiseAndLiteralFallback.fallback_use_vectors_hold

#print axioms QCore.Vectors.DerivedNullPremiseAndLiteralFallbackVectors.premised_vectors_hold
#print axioms QCore.Vectors.DerivedNullPremiseAndLiteralFallbackVectors.fallback_use_vectors_hold

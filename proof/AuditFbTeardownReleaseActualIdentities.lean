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

import QCore.FbTeardownReleaseActualIdentities

/-! Audited companion to `FB-TEARDOWN-RELEASE-ACTUAL-IDENTITIES`. -/

-- Verdict lattice helpers.
#print axioms QCore.FbTeardownReleaseActualIdentities.joinStatus_safe_left
#print axioms QCore.FbTeardownReleaseActualIdentities.joinStatus_safe_right
#print axioms QCore.FbTeardownReleaseActualIdentities.joinStatus_unknown_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.joinStatus_unsafe_never_safe

-- Fail-closed theorems for unbound / unadmitted actuals.
#print axioms QCore.FbTeardownReleaseActualIdentities.unboundFormal_always_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.unboundFormal_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.poisonedFormal_always_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.poisonedFormal_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.unadmittedListEntry_always_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.unadmittedListEntry_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.unboundMemberRead_always_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.unboundMemberRead_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.plain_destroyer_on_list_entry_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.element_destroyer_without_declared_link_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.element_destroyer_mismatched_list_entry_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.element_destroyer_mismatched_published_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.element_destroyer_uninitialised_held_local_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.element_destroyer_already_unlinked_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.nullable_local_nonnull_plain_destroyer_unknown
#print axioms QCore.FbTeardownReleaseActualIdentities.nullable_local_nonnull_element_destroyer_unknown

-- Positive-control theorems.
#print axioms QCore.FbTeardownReleaseActualIdentities.boundLocal_nonnull_plain_destroyer_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.alreadyUnlinkedLocal_nonnull_plain_destroyer_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.boundLocal_matching_link_init_element_destroyer_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.publishedLocal_matching_member_element_destroyer_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.admittedListEntry_matching_member_element_destroyer_safe

-- Enclosing caller composition soundness and concrete witness.
#print axioms QCore.FbTeardownReleaseActualIdentities.caller_with_unbound_actual_never_safe
#print axioms QCore.FbTeardownReleaseActualIdentities.concrete_fb_teardown_release_actual_identities_witness

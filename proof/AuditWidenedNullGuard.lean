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

import QCore.WidenedNullGuard
import QCore.Vectors.WidenedNullGuardVectors

/-! Audited companion to card CUSTODY-BREAKAGE-WIDENED-NULL-GUARD: on the
absent edge of a refused null/validity test over a widened (`unknown`) binding,
every tracked resource site joined provenance ties to the tested name is
settled, while untied sites, non-null edges, and the `UnknownAlias` refusal
stay intact. -/

#print axioms QCore.WidenedNullGuard.candidate_targets_known_agrees
#print axioms QCore.WidenedNullGuard.candidate_targets_unbound_empty
#print axioms QCore.WidenedNullGuard.settled_sites_are_tied
#print axioms QCore.WidenedNullGuard.known_binding_settles_only_targets
#print axioms QCore.WidenedNullGuard.widened_binding_settles_tied_resource
#print axioms QCore.WidenedNullGuard.widened_binding_keeps_untied_resource
#print axioms QCore.WidenedNullGuard.old_reading_settles_nothing_on_widened
#print axioms QCore.WidenedNullGuard.widened_tied_null_edge_owes_nothing
#print axioms QCore.WidenedNullGuard.widened_untied_leak_survives
#print axioms QCore.WidenedNullGuard.widened_non_null_leak_survives_join
#print axioms QCore.WidenedNullGuard.widened_null_guard_is_never_safe
#print axioms QCore.WidenedNullGuard.settled_site_agrees
#print axioms QCore.Vectors.WidenedNullGuardVectors.site_vectors_hold

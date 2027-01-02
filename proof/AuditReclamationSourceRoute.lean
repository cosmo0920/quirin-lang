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

import QCore.ReclamationSourceRoute

/-! Audited parity for card CG29-RECLAMATION-SOURCE-ROUTE. -/

#print axioms QCore.ReclamationSourceRoute.matchPublisher_some_iff
#print axioms QCore.ReclamationSourceRoute.matchConsumer_some_iff
#print axioms QCore.ReclamationSourceRoute.extract_ok_implies_closed_without_reclamation
#print axioms QCore.ReclamationSourceRoute.hp_call_in_source_refused
#print axioms QCore.ReclamationSourceRoute.ebr_call_in_source_refused
#print axioms QCore.ReclamationSourceRoute.reclamation_call_in_source_refused
#print axioms QCore.ReclamationSourceRoute.route_g_uncontracted_reclamation_never_safe
#print axioms QCore.ReclamationSourceRoute.hp_accepted_trace_never_accesses_reclaimed
#print axioms QCore.ReclamationSourceRoute.ebr_accepted_trace_never_accesses_reclaimed
#print axioms QCore.ReclamationSourceRoute.hp_reclaim_while_protected_refused
#print axioms QCore.ReclamationSourceRoute.ebr_premature_reclaim_refused
#print axioms QCore.ReclamationSourceRoute.ebr_stalled_epoch_advance_refused
#print axioms QCore.ReclamationSourceRoute.hp_synchronized_trace_accepted
#print axioms QCore.ReclamationSourceRoute.ebr_synchronized_trace_accepted
#print axioms QCore.ReclamationSourceRoute.concrete_source_negative_controls_refused
#print axioms QCore.ReclamationSourceRoute.canonical_publication_source_admitted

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

import QCore.LibcReadingPremisesTypedDischarge

/-!
Audit manifest for card `LIBC-READING-PREMISES-TYPED-DISCHARGE`.

Verifies zero `sorry` and zero project axioms across:
1. Frozen route-declaration binding table (`__errno_location` bound on all three
   routes, `strerror` bound only on `nestedArgument`, other declarations unbound);
2. Fail-closed typed discharge gate (`open_` on unbound route, missing contract,
   atom-count mismatch, nine-coordinate `Context` mismatch, graph/atom mismatch,
   or finite local receipt without independent source correspondence);
3. Refutation vs. C violation separation (`refuted` contributes `unknown`, never
   `unsafe_`);
4. Exact discharge characterization (`discharged_iff_complete_checked_context`);
5. Accessor either-route disjunction preservation and explicit row premise
   retention;
6. Concrete control matrix.
-/

#print axioms QCore.LibcReadingPremisesTypedDischarge.errno_location_all_routes_bound
#print axioms QCore.LibcReadingPremisesTypedDischarge.strerror_only_nested_route_bound
#print axioms QCore.LibcReadingPremisesTypedDischarge.other_decl_never_bound
#print axioms QCore.LibcReadingPremisesTypedDischarge.unbound_route_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.uncontracted_decl_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.mismatched_atom_count_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.mismatched_context_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.mismatched_graph_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.mismatched_atoms_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.finite_receipt_without_source_correspondence_stays_open
#print axioms QCore.LibcReadingPremisesTypedDischarge.refuted_assumption_never_yields_unsafe
#print axioms QCore.LibcReadingPremisesTypedDischarge.verdict_contribution_never_unsafe
#print axioms QCore.LibcReadingPremisesTypedDischarge.discharged_iff_complete_checked_context
#print axioms QCore.LibcReadingPremisesTypedDischarge.accessor_nested_route_does_not_require_scalar_route
#print axioms QCore.LibcReadingPremisesTypedDischarge.accessor_atoms_iff_sentence
#print axioms QCore.LibcReadingPremisesTypedDischarge.open_or_refuted_consulted_row_retains_premise
#print axioms QCore.LibcReadingPremisesTypedDischarge.undischarged_consulted_row_never_drops_premise
#print axioms QCore.LibcReadingPremisesTypedDischarge.control_libc_reading_premises_matrix

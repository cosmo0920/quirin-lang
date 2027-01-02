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

import QCore.W44UnsupportedCloseRouteParity

/-! Audited companion to `W44-TEST-CRITICAL-PATH-ROUTE-PARITY`. -/

-- Verdict lattice helpers.
#print axioms QCore.W44UnsupportedCloseRouteParity.joinVerdict_unknown_never_safe
#print axioms QCore.W44UnsupportedCloseRouteParity.joinVerdict_safe_unknown
#print axioms QCore.W44UnsupportedCloseRouteParity.requireNestedDischarge_always_false

-- Route-parity equivalence theorems.
#print axioms QCore.W44UnsupportedCloseRouteParity.route_parity_equivalence
#print axioms QCore.W44UnsupportedCloseRouteParity.route_parity_refusal_agreement
#print axioms QCore.W44UnsupportedCloseRouteParity.route_parity_admission_agreement

-- Fail-closed Unknown and non-discharge invariants.
#print axioms QCore.W44UnsupportedCloseRouteParity.core_admitted_fails_closed_unknown
#print axioms QCore.W44UnsupportedCloseRouteParity.legacy_route_fails_closed_unknown
#print axioms QCore.W44UnsupportedCloseRouteParity.compositional_route_fails_closed_unknown
#print axioms QCore.W44UnsupportedCloseRouteParity.neither_route_certifies_safe
#print axioms QCore.W44UnsupportedCloseRouteParity.neither_route_discharges_nested_custody

-- Negative-control refusal parity theorems.
#print axioms QCore.W44UnsupportedCloseRouteParity.prerequisite_failure_refuses_both_routes
#print axioms QCore.W44UnsupportedCloseRouteParity.memory_recheck_failure_refuses_core
#print axioms QCore.W44UnsupportedCloseRouteParity.probe_identity_mismatch_refuses_core
#print axioms QCore.W44UnsupportedCloseRouteParity.overlapping_discriminants_refuse_core
#print axioms QCore.W44UnsupportedCloseRouteParity.delete_argument_dependence_refuses_core
#print axioms QCore.W44UnsupportedCloseRouteParity.symbolic_path_refusal_refuses_core
#print axioms QCore.W44UnsupportedCloseRouteParity.falsified_custody_facts_refuse_core
#print axioms QCore.W44UnsupportedCloseRouteParity.permitted_nested_discharge_fact_fails_facts
#print axioms QCore.W44UnsupportedCloseRouteParity.resolved_custody_fact_fails_facts

-- Cached immutable backend fixture equivalence.
#print axioms QCore.W44UnsupportedCloseRouteParity.cachedBackend_eq_build
#print axioms QCore.W44UnsupportedCloseRouteParity.cached_immutable_backend_preserves_route_parity

-- Bridge to SymbolicClassAdmission and concrete witness.
#print axioms QCore.W44UnsupportedCloseRouteParity.admitted_proposal_bridges_to_route_parity
#print axioms QCore.W44UnsupportedCloseRouteParity.concrete_w44_unsupported_close_route_parity_witness

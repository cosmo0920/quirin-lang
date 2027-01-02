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

import QCore.RscmNonzeroArgumentPremise

/-! Audited companion to `RSCM-NONZERO-ARGUMENT-PREMISE`. -/

-- Verdict lattice helpers.
#print axioms QCore.RscmNonzeroArgumentPremise.joinStatus_safe_left
#print axioms QCore.RscmNonzeroArgumentPremise.joinStatus_unknown_never_safe

-- Builtin family runtime semantics.
#print axioms QCore.RscmNonzeroArgumentPremise.clz_ctz_undefined_at_zero
#print axioms QCore.RscmNonzeroArgumentPremise.clz_ctz_defined_off_zero
#print axioms QCore.RscmNonzeroArgumentPremise.popcount_defined_everywhere
#print axioms QCore.RscmNonzeroArgumentPremise.popcount_defined_at_zero

-- Fail-closed refusals for clz/ctz when nonzero premise is not established.
#print axioms QCore.RscmNonzeroArgumentPremise.unguarded_clz_ctz_never_safe
#print axioms QCore.RscmNonzeroArgumentPremise.const_zero_clz_ctz_never_safe
#print axioms QCore.RscmNonzeroArgumentPremise.unstable_clz_ctz_never_safe
#print axioms QCore.RscmNonzeroArgumentPremise.narrowed_clz_ctz_never_safe
#print axioms QCore.RscmNonzeroArgumentPremise.refused_site_facts_never_safe

-- Positive controls: guarded nonzero, constant nonzero, and popcount.
#print axioms QCore.RscmNonzeroArgumentPremise.guarded_nonzero_is_safe
#print axioms QCore.RscmNonzeroArgumentPremise.const_nonzero_is_safe
#print axioms QCore.RscmNonzeroArgumentPremise.popcount_requires_no_nonzero_premise

-- Conservative gateway soundness and runtime definedness.
#print axioms QCore.RscmNonzeroArgumentPremise.gateway_admits_implies_premise_admits
#print axioms QCore.RscmNonzeroArgumentPremise.admitted_site_implies_defined

-- Entry-premise caller composition.
#print axioms QCore.RscmNonzeroArgumentPremise.entry_premise_undischarged_caller_never_safe
#print axioms QCore.RscmNonzeroArgumentPremise.entry_premise_discharged_caller_is_safe

-- Concrete conformance witness.
#print axioms QCore.RscmNonzeroArgumentPremise.concrete_rscm_nonzero_argument_premise_witness

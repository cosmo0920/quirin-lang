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

import QCore.W45CalleeCascadeResidual

/-! Audited companion to `W45-CALLEE-CASCADE-RESIDUAL`. -/

-- Verdict lattice properties.
#print axioms QCore.W45CalleeCascadeResidual.verdict_join_safe_iff
#print axioms QCore.W45CalleeCascadeResidual.verdict_join_unknown_never_safe_left
#print axioms QCore.W45CalleeCascadeResidual.verdict_join_unknown_never_safe_right
#print axioms QCore.W45CalleeCascadeResidual.verdict_join_comm
#print axioms QCore.W45CalleeCascadeResidual.verdict_join_assoc

-- Cascade fixpoint monotonicity and declaration preservation.
#print axioms QCore.W45CalleeCascadeResidual.cascadeStep_inflationary
#print axioms QCore.W45CalleeCascadeResidual.cascadeStep_monotone
#print axioms QCore.W45CalleeCascadeResidual.cascadeIter_monotone_env
#print axioms QCore.W45CalleeCascadeResidual.cascadeIter_step_inflationary
#print axioms QCore.W45CalleeCascadeResidual.cascadeIter_monotone_steps
#print axioms QCore.W45CalleeCascadeResidual.declared_contract_preserved

-- Fail-closed soundness invariants.
#print axioms QCore.W45CalleeCascadeResidual.derived_summary_requires_validated_body_and_callees
#print axioms QCore.W45CalleeCascadeResidual.uncontracted_leaf_never_summarized
#print axioms QCore.W45CalleeCascadeResidual.unsummarizable_body_never_summarized
#print axioms QCore.W45CalleeCascadeResidual.external_inline_never_summarized
#print axioms QCore.W45CalleeCascadeResidual.caller_blocked_by_uncontracted_callee

-- Caller verdict soundness under cascade environments.
#print axioms QCore.W45CalleeCascadeResidual.uncontracted_callee_forces_caller_unknown
#print axioms QCore.W45CalleeCascadeResidual.validated_cascade_discharges_caller
#print axioms QCore.W45CalleeCascadeResidual.caller_verdict_stays_unknown_with_blocked_callee

-- Rule 12k bridge (re-attribution preserves Unknown).
#print axioms QCore.W45CalleeCascadeResidual.rule12k_reattributes_uncontracted_cascade_leaf_preserving_unknown
#print axioms QCore.W45CalleeCascadeResidual.rule12k_never_promotes_gate_refusal_to_safe
#print axioms QCore.W45CalleeCascadeResidual.rule12k_composed_verdict_never_safe

-- Concrete conformance witness.
#print axioms QCore.W45CalleeCascadeResidual.concrete_w45_callee_cascade_residual_witness

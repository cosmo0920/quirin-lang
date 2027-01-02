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

import QCore.CallArgumentProbeRefused

/-! Audited Lean companion to card `W44-CALL-ARGUMENT-PROBE-REFUSED`.

Proves fail-closed refusal and pre-probe state restoration whenever
actual-argument admission succeeds but statement-level probe classification
refuses, alongside full admission and `Safe` certification when both succeed
and transfer obligations discharge.
-/

#print axioms QCore.CallArgumentProbeRefused.keptRefusal_verdict_unknown
#print axioms QCore.CallArgumentProbeRefused.keptRefusal_never_safe
#print axioms QCore.CallArgumentProbeRefused.refused_probe_restores_state
#print axioms QCore.CallArgumentProbeRefused.admitted_actuals_with_refused_probe_stays_unknown
#print axioms QCore.CallArgumentProbeRefused.another_actual_reads_memory_refused
#print axioms QCore.CallArgumentProbeRefused.destination_reads_memory_refused
#print axioms QCore.CallArgumentProbeRefused.inexact_destination_refused
#print axioms QCore.CallArgumentProbeRefused.excess_actuals_no_tail_refused
#print axioms QCore.CallArgumentProbeRefused.nested_call_refused
#print axioms QCore.CallArgumentProbeRefused.discarded_owned_result_refused
#print axioms QCore.CallArgumentProbeRefused.unmodeled_formal_expr_refused
#print axioms QCore.CallArgumentProbeRefused.indirect_or_variadic_callee_refused
#print axioms QCore.CallArgumentProbeRefused.unused_candidate_refused
#print axioms QCore.CallArgumentProbeRefused.element_store_without_call_refused
#print axioms QCore.CallArgumentProbeRefused.non_rewritable_release_refused
#print axioms QCore.CallArgumentProbeRefused.non_borrowed_minted_refused
#print axioms QCore.CallArgumentProbeRefused.descriptor_read_refused
#print axioms QCore.CallArgumentProbeRefused.braces_refused
#print axioms QCore.CallArgumentProbeRefused.admitted_contract_call_iff
#print axioms QCore.CallArgumentProbeRefused.plain_contracted_call_admitted_and_safe
#print axioms QCore.CallArgumentProbeRefused.element_store_with_call_admitted_and_safe
#print axioms QCore.CallArgumentProbeRefused.admitted_with_undischarged_obligations_stays_unknown

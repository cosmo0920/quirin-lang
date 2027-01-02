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

import QCore.OpenIndirectCalls

/-! Audited companion to CG22-OPEN-INDIRECT-CALLS (gateway rules 11p, 10c, 12k). -/

-- Structural soundness theorems.
#print axioms QCore.OpenIndirectCalls.open_resolution_never_rewritten
#print axioms QCore.OpenIndirectCalls.open_resolution_is_unknown
#print axioms QCore.OpenIndirectCalls.open_resolution_never_safe
#print axioms QCore.OpenIndirectCalls.closed_empty_is_unknown
#print axioms QCore.OpenIndirectCalls.closed_with_unknown_candidate_never_safe
#print axioms QCore.OpenIndirectCalls.closed_with_unsafe_candidate_is_unsafe
#print axioms QCore.OpenIndirectCalls.safe_requires_closed_and_all_safe

-- Per-form negative fail-closed theorems.
#print axioms QCore.OpenIndirectCalls.formal_param_call_refuses
#print axioms QCore.OpenIndirectCalls.member_through_ptr_call_refuses
#print axioms QCore.OpenIndirectCalls.paren_deref_formal_call_refuses
#print axioms QCore.OpenIndirectCalls.open_table_call_refuses
#print axioms QCore.OpenIndirectCalls.const_table_uncontracted_entry_refuses
#print axioms QCore.OpenIndirectCalls.reassigned_local_from_external_refuses
#print axioms QCore.OpenIndirectCalls.address_taken_local_refuses
#print axioms QCore.OpenIndirectCalls.uninitialized_local_refuses

-- Unified fail-closed theorem.
#print axioms QCore.OpenIndirectCalls.all_open_or_unclosed_forms_never_safe

-- Positive control theorems.
#print axioms QCore.OpenIndirectCalls.direct_contracted_call_certifies_safe
#print axioms QCore.OpenIndirectCalls.closed_local_contracted_call_certifies_safe

-- Callback-member attribution monotonicity.
#print axioms QCore.OpenIndirectCalls.attribution_preserves_unknown

-- Function-level sticky fail-closed composition.
#print axioms QCore.OpenIndirectCalls.join_non_safe_left
#print axioms QCore.OpenIndirectCalls.join_non_safe_right
#print axioms QCore.OpenIndirectCalls.foldl_join_preserves_non_safe
#print axioms QCore.OpenIndirectCalls.functionVerdict_refuses_on_any_open_call

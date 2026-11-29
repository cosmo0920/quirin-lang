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

import QCore.ReallocCoActual

/-! Audited companion to FLB-SDS-REALLOC-CONTRACTS: a reallocation handed its own object again (gateway rule 109). -/

#print axioms QCore.ReallocCoActual.an_aliased_call_never_replaces
#print axioms QCore.ReallocCoActual.no_aliased_actual_changes_nothing
#print axioms QCore.ReallocCoActual.the_rule_never_admits_more
#print axioms QCore.ReallocCoActual.a_call_handing_the_callee_its_object_is_refused
#print axioms QCore.ReallocCoActual.the_reallocated_name_read_at_its_own_call_is_refused
#print axioms QCore.ReallocCoActual.a_safe_call_hands_the_callee_no_alias
#print axioms QCore.ReallocCoActual.an_unbound_reallocated_name_is_left_to_the_validation
#print axioms QCore.ReallocCoActual.co_actual_vectors_hold
#print axioms QCore.ReallocCoActual.co_actual_trace_vectors_hold

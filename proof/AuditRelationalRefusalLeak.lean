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

import QCore.RelationalRefusalLeak

/-! Audited companion to RELATIONAL-REFUSAL-PROVISIONAL-LEAK (gateway rule
11r, (12); rule 12m amended). -/

#print axioms QCore.RelationalRefusalLeak.reads_at_least_before
#print axioms QCore.RelationalRefusalLeak.an_unmarked_line_is_unchanged
#print axioms QCore.RelationalRefusalLeak.a_refused_test_reads_its_condition
#print axioms QCore.RelationalRefusalLeak.refused_edges_carry_no_leak
#print axioms QCore.RelationalRefusalLeak.withdraws_at_least_before
#print axioms QCore.RelationalRefusalLeak.an_unhanded_site_keeps_its_report
#print axioms QCore.RelationalRefusalLeak.a_refused_row_is_at_least_unknown
#print axioms QCore.RelationalRefusalLeak.a_refused_row_is_never_safe
#print axioms QCore.RelationalRefusalLeak.refusal_vectors_hold
#print axioms QCore.RelationalRefusalLeak.refusal_vectors_before
#print axioms QCore.RelationalRefusalLeak.refusal_vector_count
#print axioms QCore.RelationalRefusalLeak.the_harness_row_is_unknown
#print axioms QCore.RelationalRefusalLeak.the_old_reading_accuses

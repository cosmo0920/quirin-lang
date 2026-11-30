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

import QCore.FlexibleNonnullResult

/-! Audited companion to RUST-SIDE-CONTRACT-MIGRATION phase 3 (gateway rule 14u as amended, C09.4). -/

#print axioms QCore.FlexibleNonnullResult.a_nonnull_result_stands_alone
#print axioms QCore.FlexibleNonnullResult.an_admitted_scope_states_a_value
#print axioms QCore.FlexibleNonnullResult.no_declaration_reads_nothing
#print axioms QCore.FlexibleNonnullResult.nonnull_needs_an_in_force_libc_declaration
#print axioms QCore.FlexibleNonnullResult.scope_vectors_hold
#print axioms QCore.FlexibleNonnullResult.the_vectors_are_counted

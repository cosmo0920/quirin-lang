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

import QCore.Class1UndeclarableRetainers

/-! Audited companion to CLASS1-UNDECLARABLE-RETAINERS: the four undeclarable
class-1 retainer shapes are rejected by the loader or kept fail-closed
`Unknown` at call sites, never silently discharged as plain `Borrowed`. -/

#print axioms QCore.Class1UndeclarableRetainers.retaining_never_loads_as_plain
#print axioms QCore.Class1UndeclarableRetainers.retention_beside_disposition_rejected
#print axioms QCore.Class1UndeclarableRetainers.retention_beside_literal_premise_rejected
#print axioms QCore.Class1UndeclarableRetainers.multiple_holders_rejected
#print axioms QCore.Class1UndeclarableRetainers.mismatched_nullability_or_mode_rejected
#print axioms QCore.Class1UndeclarableRetainers.invalid_guard_rejected
#print axioms QCore.Class1UndeclarableRetainers.rejected_retainer_is_unknown
#print axioms QCore.Class1UndeclarableRetainers.global_holder_non_static_is_unknown
#print axioms QCore.Class1UndeclarableRetainers.foreign_holder_non_static_is_unknown
#print axioms QCore.Class1UndeclarableRetainers.tracked_retention_hazard_is_unknown
#print axioms QCore.Class1UndeclarableRetainers.all_four_undeclarable_shapes_fail_closed
#print axioms QCore.Class1UndeclarableRetainers.positive_control_declarable_retainer_safe
#print axioms QCore.Class1UndeclarableRetainers.unpartitioned_u32_ge_zero_rejected

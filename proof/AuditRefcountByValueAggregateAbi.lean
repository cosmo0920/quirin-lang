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

import QCore.RefcountByValueAggregateAbi

/-! Audited companion to REFCOUNT-BY-VALUE-AGGREGATE-ABI (gateway rules 12u, 13b, 13c). -/

-- Negative fail-closed control theorems.
#print axioms QCore.RefcountByValueAggregateAbi.loader_rejects_custody_or_ref_on_record
#print axioms QCore.RefcountByValueAggregateAbi.by_value_return_pointer_bearing_never_agrees
#print axioms QCore.RefcountByValueAggregateAbi.by_value_return_pointer_bearing_is_unknown
#print axioms QCore.RefcountByValueAggregateAbi.uncontracted_by_value_param_is_unknown
#print axioms QCore.RefcountByValueAggregateAbi.carried_handle_never_discharged_by_aggregate_pass
#print axioms QCore.RefcountByValueAggregateAbi.carried_handle_by_value_param_never_safe

-- Positive control theorems.
#print axioms QCore.RefcountByValueAggregateAbi.by_pointer_borrowed_certifies_safe

-- Core replay connection theorems.
#print axioms QCore.RefcountByValueAggregateAbi.replay_by_value_boundary_matches_reference_count

-- Master fail-closed soundness and corollaries.
#print axioms QCore.RefcountByValueAggregateAbi.soundness_fail_closed
#print axioms QCore.RefcountByValueAggregateAbi.undeclarable_by_value_abi_never_safe
#print axioms QCore.RefcountByValueAggregateAbi.unmodeled_aggregate_ref_transfer_never_safe

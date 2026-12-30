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

import QCore.ErrnoWriteSet
#print axioms QCore.ErrnoWriteSet.unknown_is_unproven
#print axioms QCore.ErrnoWriteSet.no_store_on_success_non_acq_is_unproven
#print axioms QCore.ErrnoWriteSet.preserves_excludes_K
#print axioms QCore.ErrnoWriteSet.may_store_K_permits_and_realises
#print axioms QCore.ErrnoWriteSet.no_store_of_K_infeasible
#print axioms QCore.ErrnoWriteSet.step_vectors_match
#print axioms QCore.ErrnoWriteSet.infeasible_is_kept
#print axioms QCore.ErrnoWriteSet.refused_is_kept
#print axioms QCore.ErrnoWriteSet.may_store_opens_fact
#print axioms QCore.ErrnoWriteSet.unproven_prevents_infeasible
#print axioms QCore.ErrnoWriteSet.infeasible_needs_clean_unequal_then_equal
#print axioms QCore.ErrnoWriteSet.decide_vectors_match
#print axioms QCore.ErrnoWriteSet.discharge_needs_all_facts
#print axioms QCore.ErrnoWriteSet.unproven_never_discharges
#print axioms QCore.ErrnoWriteSet.unreached_is_kept
#print axioms QCore.ErrnoWriteSet.unguarded_is_kept
#print axioms QCore.ErrnoWriteSet.refused_leak_is_unknown
#print axioms QCore.ErrnoWriteSet.kept_leak_is_unsafe
#print axioms QCore.ErrnoWriteSet.discharged_leak_is_safe
#print axioms QCore.ErrnoWriteSet.only_discharge_is_safe

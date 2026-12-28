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

import QCore.CrossFunctionDependsOn

#print axioms QCore.CrossFunctionDependsOn.acyclic_no_self_loop
#print axioms QCore.CrossFunctionDependsOn.discharge_sound
#print axioms QCore.CrossFunctionDependsOn.exported_never_discharged
#print axioms QCore.CrossFunctionDependsOn.empty_sites_never_discharged
#print axioms QCore.CrossFunctionDependsOn.unsatisfied_site_blocks_discharge
#print axioms QCore.CrossFunctionDependsOn.in_bounds_ptr_diff_nonneg
#print axioms QCore.CrossFunctionDependsOn.nonneg_with_upper_in_bounds
#print axioms QCore.CrossFunctionDependsOn.range_within_extent_in_bounds
#print axioms QCore.CrossFunctionDependsOn.initialized_transfer_sound
#print axioms QCore.CrossFunctionDependsOn.moved_base_breaks_in_bounds

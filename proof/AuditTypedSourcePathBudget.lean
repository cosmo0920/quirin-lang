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

import QCore.TypedSourcePathBudget
#print axioms QCore.TypedSourcePathBudget.default_valid
#print axioms QCore.TypedSourcePathBudget.max_valid
#print axioms QCore.TypedSourcePathBudget.below_default_invalid
#print axioms QCore.TypedSourcePathBudget.above_max_invalid
#print axioms QCore.TypedSourcePathBudget.run_exact
#print axioms QCore.TypedSourcePathBudget.flatMap_grows
#print axioms QCore.TypedSourcePathBudget.frontier_grows
#print axioms QCore.TypedSourcePathBudget.run_complete
#print axioms QCore.TypedSourcePathBudget.run_mono
#print axioms QCore.TypedSourcePathBudget.run_fits
#print axioms QCore.TypedSourcePathBudget.run_exceeded
#print axioms QCore.TypedSourcePathBudget.exceeded_never_safe
#print axioms QCore.TypedSourcePathBudget.set_limits_paths
#print axioms QCore.TypedSourcePathBudget.set_limits_past_default
#print axioms QCore.TypedSourcePathBudget.set_limits_fits_max

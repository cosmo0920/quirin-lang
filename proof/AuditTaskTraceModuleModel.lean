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

import QCore.TaskTraceModuleModel
import QCore.Vectors.TaskTraceModuleModelVectors

-- Card TASK-TRACE-MODULE-MODEL (Row R02, task route step 3):
-- Lean model of the lowered `TaskModule` CFG, its static acceptance check
-- (`checkModule` / `moduleAccepted`), its all-success run (`runModule`), and
-- its equivalence with `QCore.SourceTaskTrace.lower`.

-- Worker lowering lemmas.
#print axioms QCore.TaskTraceModuleModel.checkWorker_lowerWorker
#print axioms QCore.TaskTraceModuleModel.checkWorkers_map_lowerWorker
#print axioms QCore.TaskTraceModuleModel.runWorker_lowerWorker

-- Main refinement theorem and F02 corollaries.
#print axioms QCore.TaskTraceModuleModel.lower_iff_module
#print axioms QCore.TaskTraceModuleModel.lowered_module_run_is_ordered
#print axioms QCore.TaskTraceModuleModel.lowered_module_run_is_declared
#print axioms QCore.TaskTraceModuleModel.lowered_module_run_relates_to_itself

-- Non-vacuity and CFG-level boundary checks.
#print axioms QCore.TaskTraceModuleModel.ct01_module_accepted_and_runs
#print axioms QCore.TaskTraceModuleModel.concurrent_module_accepted_and_runs
#print axioms QCore.TaskTraceModuleModel.leaky_failure_arm_is_refused
#print axioms QCore.TaskTraceModuleModel.cyclic_module_is_refused

-- Decision vectors comparing the lowered module, acceptance, and all-success run.
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.lower_to_module_vectors_hold
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.lower_to_module_vectors_count
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.check_module_vectors_hold
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.check_module_vectors_count
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.run_module_vectors_hold
#print axioms QCore.Vectors.TaskTraceModuleModelVectors.run_module_vectors_count

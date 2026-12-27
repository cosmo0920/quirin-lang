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

import QCore.TaskMutexAdmission
import QCore.Vectors.TaskMutexAdmissionVectors

-- Card TASK-MUTEX-CONCURRENT-EMISSION-REACH: the four checkers admit every
-- interleaving of a disciplined path. Statements about event orders, not a
-- refinement theorem about C.

-- One event, for each checker.
#print axioms QCore.TaskMutexAdmission.kernel_act
#print axioms QCore.TaskMutexAdmission.ledger_act
#print axioms QCore.TaskMutexAdmission.order_act
#print axioms QCore.TaskMutexAdmission.mutex_act

-- Every order, for a path of any size, and two instances.
#print axioms QCore.TaskMutexAdmission.everyOrderOfADisciplinedPathIsAdmitted
#print axioms QCore.TaskMutexAdmission.ct46IsDisciplined
#print axioms QCore.TaskMutexAdmission.aWideFanIsAdmittedInEveryOrder

-- Why one admitted order is not enough, and what each premise excludes.
#print axioms QCore.TaskMutexAdmission.oneAdmittedOrderIsNotEnough
#print axioms QCore.TaskMutexAdmission.eachPremiseIsNeeded

-- The rows that bind both decisions to Rust.
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.named_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.named_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_0_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_0_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_1_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_1_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_2_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.merged_2_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_0_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_1_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_2_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_3_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_4_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_4_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_5_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_5_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_6_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_6_vectors_count
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_7_vectors_hold
#print axioms QCore.Vectors.TaskMutexAdmissionVectors.edited_7_vectors_count

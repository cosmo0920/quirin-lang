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

import QCore.TaskMutexDiscipline

-- Card TASK-MUTEX-CONCURRENT-EMISSION-REACH: the static gate that replaces the
-- enumeration of interleavings when it holds. Statements about event orders,
-- not a refinement theorem about C.

#print axioms QCore.TaskMutexDiscipline.act_of_enabled
#print axioms QCore.TaskMutexDiscipline.inv_act
#print axioms QCore.TaskMutexDiscipline.inv_start
#print axioms QCore.TaskMutexDiscipline.progress
#print axioms QCore.TaskMutexDiscipline.act_of_step
#print axioms QCore.TaskMutexDiscipline.aDisciplinedPathIsNeverStuck

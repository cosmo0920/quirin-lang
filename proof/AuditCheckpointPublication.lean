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

import QCore.CheckpointPublication

/-! Card **FQ-40** (`CHECKPOINT-PHASE-ONE-REPORT-PUBLISHED`): a checkpointed
two-phase run publishes only its last phase's composition, and nothing when a
phase errs. Bound to the unit tests of `crates/qcore-audit/src/checkpoint_run.rs`
named in the module. -/

-- The defect, in the earlier route.
#print axioms QCore.CheckpointPublication.phase_one_published_on_error

-- The repaired route fails closed.
#print axioms QCore.CheckpointPublication.a_failing_first_phase_publishes_nothing
#print axioms QCore.CheckpointPublication.a_failing_second_phase_publishes_nothing
#print axioms QCore.CheckpointPublication.a_refuting_first_phase_publishes_the_second
#print axioms QCore.CheckpointPublication.a_quiet_first_phase_is_published
#print axioms QCore.CheckpointPublication.the_published_composition_is_the_last_phases

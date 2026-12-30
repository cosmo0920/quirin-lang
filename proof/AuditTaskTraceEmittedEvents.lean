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

import QCore.TaskTraceEmittedEvents
import QCore.Vectors.TaskTraceEmittedEventsVectors

-- Card TASK-TRACE-EMITTED-EVENTS (Row R02, task route step 6):
-- Lean model of the emitted C11 task runtime's `start`, `collect`, and `log`
-- operations (`emitModule : TaskModule → EmittedProgram`), abstract interleaving
-- semantics (`EmittedState`, `EmittedStep`, `EmittedRun`), schedule independence,
-- join-before-read, clean teardown, and F02 trace relation refinement.

-- Join-before-read and worker log-isolation operational properties.
#print axioms QCore.TaskTraceEmittedEvents.emitted_step_collect_requires_finished
#print axioms QCore.TaskTraceEmittedEvents.emitted_step_worker_preserves_log

-- Worker and general accepted-module monitor soundness.
#print axioms QCore.TaskTraceEmittedEvents.checked_worker_sound
#print axioms QCore.TaskTraceEmittedEvents.accepted_module_is_monitored_and_closed
#print axioms QCore.TaskTraceEmittedEvents.accepted_module_run_is_ordered
#print axioms QCore.TaskTraceEmittedEvents.accepted_module_run_is_declared

-- Main interleaving, clean-teardown, F02-order, and F02-relation theorems.
#print axioms QCore.TaskTraceEmittedEvents.emitted_run_matches_reference
#print axioms QCore.TaskTraceEmittedEvents.emitted_run_clean_teardown
#print axioms QCore.TaskTraceEmittedEvents.emitted_run_preserves_order
#print axioms QCore.TaskTraceEmittedEvents.emitted_run_relates_to_reference
#print axioms QCore.TaskTraceEmittedEvents.emitted_run_exists

-- Computable schedule runner soundness and reference-trace corollaries.
#print axioms QCore.TaskTraceEmittedEvents.stepSchedule_sound
#print axioms QCore.TaskTraceEmittedEvents.runSchedule_sound
#print axioms QCore.TaskTraceEmittedEvents.runSchedule_matches_reference
#print axioms QCore.TaskTraceEmittedEvents.runSchedule_relates_to_reference

-- Concrete interleaving witnesses and join-before-read boundary checks.
#print axioms QCore.TaskTraceEmittedEvents.concurrent_three_schedules_agree
#print axioms QCore.TaskTraceEmittedEvents.premature_collect_is_refused
#print axioms QCore.TaskTraceEmittedEvents.ct01_emitted_schedule_matches_roundTrip

-- Decision vectors for emission, interleaving schedules, and clean teardown.
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.emit_module_vectors_hold
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.emit_module_vectors_count
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.run_schedule_vectors_hold
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.run_schedule_vectors_count
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.run_schedule_clean_vectors_hold
#print axioms QCore.Vectors.TaskTraceEmittedEventsVectors.run_schedule_clean_vectors_count

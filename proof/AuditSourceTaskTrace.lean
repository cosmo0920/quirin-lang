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

import QCore.SourceTaskTrace
import QCore.Vectors.SourceTaskTraceVectors

-- Card CONF-SOURCE-TRACE-REFINEMENT, first slice: a theorem over every program
-- of a scoped-task source fragment, not over one fixture's digest. It is about
-- the Lean lowering; the Rust route is bound to that lowering by
-- `source_task_trace.vectors.json`, and nothing here is about the emitted C.

-- A prefix reading of the unedited F02 order check, sound for arbitrary traces.
#print axioms QCore.TaskTraceMonitor.monitored_nil
#print axioms QCore.TaskTraceMonitor.monitored_snoc
#print axioms QCore.TaskTraceMonitor.monitored_closed_trace_is_ordered
#print axioms QCore.TaskTraceMonitor.monitored_trace_is_attributable
#print axioms QCore.TaskTraceMonitor.monitored_single_reads_are_distinct
#print axioms QCore.TaskTraceMonitor.monitored_closed_trace_class
#print axioms QCore.TaskTraceMonitor.monitored_closed_trace_is_declared

-- The lowering's invariant, across every accepted statement and body.
#print axioms QCore.SourceTaskTrace.initial_invariant
#print axioms QCore.SourceTaskTrace.statement_keeps_invariant
#print axioms QCore.SourceTaskTrace.body_keeps_invariant

-- Every accepted program of the fragment: its trace is ordered, and the whole
-- F02 reference check admits it exactly when no two of its events are equal.
#print axioms QCore.SourceTaskTrace.accepted_program_is_monitored_and_closed
#print axioms QCore.SourceTaskTrace.accepted_program_trace_is_ordered
#print axioms QCore.SourceTaskTrace.accepted_program_class
#print axioms QCore.SourceTaskTrace.accepted_program_trace_is_declared
#print axioms QCore.SourceTaskTrace.accepted_program_trace_relates_to_itself

-- The single-read hypothesis is needed; the fragment holds the two recorded F02
-- runs; one-defect programs are refused.
#print axioms QCore.SourceTaskTrace.single_reads_are_needed
#print axioms QCore.SourceTaskTrace.ct01_program_lowers_to_the_recorded_run
#print axioms QCore.SourceTaskTrace.concurrent_program_lowers_to_the_recorded_run
#print axioms QCore.SourceTaskTrace.defective_programs_are_refused
#print axioms QCore.SourceTaskTrace.name_reuse_is_refused

-- Decision vectors, shared with the compiled route.
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_0_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_1_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_2_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_2_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_3_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_3_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_4_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_4_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_5_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_5_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_6_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_6_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_7_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_7_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_8_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_8_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_9_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_9_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_10_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_10_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_11_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.short_11_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.accepted_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.accepted_0_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.accepted_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.accepted_1_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.defective_0_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.defective_0_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.defective_1_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.defective_1_vectors_count
#print axioms QCore.Vectors.SourceTaskTraceVectors.named_vectors_hold
#print axioms QCore.Vectors.SourceTaskTraceVectors.named_vectors_count

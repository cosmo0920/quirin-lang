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

import QCore.TaskTraceSourceGrammar
import QCore.Vectors.TaskTraceSourceGrammarVectors

-- Card TASK-TRACE-SOURCE-GRAMMAR (row R02, task route step 5).

-- Worker and program parser/printer inversion.
#print axioms QCore.TaskTraceSourceGrammar.parseWorker_printWorker
#print axioms QCore.TaskTraceSourceGrammar.parseWorker_sound
#print axioms QCore.TaskTraceSourceGrammar.parseProgram_printProgram
#print axioms QCore.TaskTraceSourceGrammar.parseProgram_eq_some_iff
#print axioms QCore.TaskTraceSourceGrammar.printProgram_injective

-- Alpha-renaming of shadowed binders preserves lowering and acceptance.
#print axioms QCore.TaskTraceSourceGrammar.lower_renameShadowed_eq_lowerShadowed
#print axioms QCore.TaskTraceSourceGrammar.lowerShadowed_of_lower
#print axioms QCore.TaskTraceSourceGrammar.renameShadowed_preserves_lower
#print axioms QCore.TaskTraceSourceGrammar.lowerShadowed_trace_is_ordered
#print axioms QCore.TaskTraceSourceGrammar.parsed_renamed_trace_is_ordered
#print axioms QCore.TaskTraceSourceGrammar.parsed_renamed_trace_is_declared

-- Concrete witnesses.
#print axioms QCore.TaskTraceSourceGrammar.shadowing_example_renamed_and_accepted
#print axioms QCore.TaskTraceSourceGrammar.ct01_tokens_roundtrip

-- Token-level decision vectors.
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.parse_tokens_vectors_hold
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.parse_tokens_vectors_count
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.rename_shadowed_lower_vectors_hold
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.rename_shadowed_lower_vectors_count
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.tokens_to_trace_vectors_hold
#print axioms QCore.Vectors.TaskTraceSourceGrammarVectors.tokens_to_trace_vectors_count

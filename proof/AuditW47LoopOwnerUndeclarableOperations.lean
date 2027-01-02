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

import QCore.W47LoopOwnerUndeclarableOperations

/-! Audited companion to `W47-LOOP-OWNER-UNDECLARABLE-OPERATIONS`. -/

-- Four-value verdict lattice.
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_safe_left
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_safe_right
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_unknown_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_unknown_left_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_safe_unknown
#print axioms QCore.W47LoopOwnerUndeclarableOperations.joinStatus_comm

-- Thread-entry / loop-owner context and site evaluation.
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalContext_same_owner_nonThreaded
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalContext_same_owner_threaded
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalContext_cross_thread_nonThreaded
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalContext_cross_thread_threaded
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalContext_unfixed_mode_never_discharged
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalSite_empty_contexts_never_discharged
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalSite_unresolved_flag_never_discharged
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalSite_refused_context_forces_refused
#print axioms QCore.W47LoopOwnerUndeclarableOperations.evalSite_single_same_owner_discharged

-- Run-wide RunSyncFacts admission and monotonic merge.
#print axioms QCore.W47LoopOwnerUndeclarableOperations.pairAdmitted_empty
#print axioms QCore.W47LoopOwnerUndeclarableOperations.recordSite_refused_never_admitted
#print axioms QCore.W47LoopOwnerUndeclarableOperations.recordSite_unresolved_never_admitted
#print axioms QCore.W47LoopOwnerUndeclarableOperations.recordSite_after_refused_stays_refused
#print axioms QCore.W47LoopOwnerUndeclarableOperations.mergePairFacts_refused_absorbing_left
#print axioms QCore.W47LoopOwnerUndeclarableOperations.mergePairFacts_refused_absorbing_right
#print axioms QCore.W47LoopOwnerUndeclarableOperations.mergePairFacts_comm
#print axioms QCore.W47LoopOwnerUndeclarableOperations.mergePairFacts_admitted_iff

-- Gateway call-site confinement and fail-closed refusal theorems.
#print axioms QCore.W47LoopOwnerUndeclarableOperations.undeclared_operation_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.custody_only_without_owner_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.callback_candidate_withdrawn_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.poisoned_premises_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.absent_sync_facts_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.refused_sync_facts_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.undischarged_sync_facts_never_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.same_owner_positive_control_safe
#print axioms QCore.W47LoopOwnerUndeclarableOperations.decideLoopCallSite_safe_iff
#print axioms QCore.W47LoopOwnerUndeclarableOperations.enclosing_function_with_refused_loop_op_never_safe

-- Concrete conformance witness.
#print axioms QCore.W47LoopOwnerUndeclarableOperations.concrete_w47_loop_owner_undeclarable_operations_witness

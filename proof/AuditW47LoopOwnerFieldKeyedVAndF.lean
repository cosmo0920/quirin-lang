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

import QCore.W47LoopOwnerFieldKeyedVAndF

/-! Audited companion to `W47-LOOP-OWNER-FIELD-KEYED-V-AND-F`. -/

-- Four-value verdict lattice.
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.joinStatus_safe_left
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.joinStatus_unknown_never_safe
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.joinStatus_unknown_left_never_safe

-- Field-keyed and record-typed V/V* dispatch over-approximation.
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.vtableReaches_untyped_sound
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.vtableReaches_store_any_sound
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.vtableReaches_same_record_sound
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.vtableReaches_disjoint_record_excluded

-- Hop F (threaded flag) and loop-owner context/site evaluation.
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.applyModeEffect_either_forks_nonThreaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.applyModeEffect_either_forks_threaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.applyModeEffect_threaded_prunes_nonThreaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.applyModeEffect_nonThreaded_prunes_threaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.applyModeEffect_dispatch_overrides
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalContext_unfixed_mode_never_discharged
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalContext_cross_thread_nonThreaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalContext_same_owner_nonThreaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalContext_same_owner_threaded
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalSite_refused_context_forces_refused
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalSite_unresolved_never_discharged
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.unmatched_dispatch_never_discharged
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.unconfigured_test_thread_refuses_nonThreaded_pause
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.evalSite_same_owner_positive_control

-- Run-wide RunSyncFacts admission, monotonic merge, and gateway confinement.
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.pairAdmitted_empty
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.recordSite_refused_never_admitted
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.recordSite_unresolved_never_admitted
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.mergePairFacts_refused_absorbing_left
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.mergePairFacts_refused_absorbing_right
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.absent_facts_never_safe
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.refused_facts_never_safe
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.same_owner_discharged_safe

-- Concrete conformance witness.
#print axioms QCore.W47LoopOwnerFieldKeyedVAndF.concrete_w47_loop_owner_field_keyed_v_and_f_witness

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

import QCore.W46LibeventDebugGetterCallbacks

/-! Audited companion to `W46-LIBEVENT-DEBUG-GETTER-CALLBACKS`. -/

-- Verdict lattice helpers.
#print axioms QCore.W46LibeventDebugGetterCallbacks.joinStatus_safe_left
#print axioms QCore.W46LibeventDebugGetterCallbacks.joinStatus_safe_right
#print axioms QCore.W46LibeventDebugGetterCallbacks.joinStatus_unknown_never_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.joinStatus_safe_unknown

-- Closure decision lemmas.
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_open
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_unit_empty
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_run_empty
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_uncontracted
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_effectful
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_releasing
#print axioms QCore.W46LibeventDebugGetterCallbacks.closureDecision_all_borrowed

-- Fail-closed refusal theorems.
#print axioms QCore.W46LibeventDebugGetterCallbacks.undeclared_getter_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.open_lock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.open_unlock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.unit_empty_lock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.uncontracted_lock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.effectful_lock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.releasing_lock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.effectful_unlock_callback_blocks_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.unknown_getter_caller_never_safe

-- Positive controls, characterization, and custody preservation.
#print axioms QCore.W46LibeventDebugGetterCallbacks.run_closed_empty_lock_callbacks_certifies_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.contracted_borrowed_lock_callbacks_certifies_safe
#print axioms QCore.W46LibeventDebugGetterCallbacks.safe_iff_declared_and_both_callbacks_identity
#print axioms QCore.W46LibeventDebugGetterCallbacks.contracted_borrowed_lock_callbacks_preserve_custody

-- Concrete conformance witness across all eight getters.
#print axioms QCore.W46LibeventDebugGetterCallbacks.concrete_w46_libevent_debug_getter_callbacks_witness

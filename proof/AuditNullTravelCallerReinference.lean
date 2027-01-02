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

import QCore.NullTravelCallerReinference

/-! Audited companion to NULL-TRAVEL-CALLER-REINFERENCE (gateway rule 14v). -/

#print axioms QCore.NullTravelCallerReinference.runFrom_other_stays_other
#print axioms QCore.NullTravelCallerReinference.runFrom_not_holding_preserves_first
#print axioms QCore.NullTravelCallerReinference.pending_to_dereferenced_faults
#print axioms QCore.NullTravelCallerReinference.runPath_dereferenced_faults
#print axioms QCore.NullTravelCallerReinference.reinferred_caller_faults_on_every_path
#print axioms QCore.NullTravelCallerReinference.transitive_chain_reinference_sound
#print axioms QCore.NullTravelCallerReinference.empty_exits_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.tested_first_caller_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.skipped_call_branch_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.rebound_before_call_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.unconfirmed_callee_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.arity_mismatch_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.same_unit_export_refuses_reinference
#print axioms QCore.NullTravelCallerReinference.unexported_definition_cannot_confirm
#print axioms QCore.NullTravelCallerReinference.unconditional_confirmed_caller_reinfers

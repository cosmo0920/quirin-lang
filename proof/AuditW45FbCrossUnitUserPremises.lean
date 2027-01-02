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

import QCore.W45FbCrossUnitUserPremises

/-! Audited companion to `W45-FB-CROSS-UNIT-USER-PREMISES`. -/

-- ABI-drift fail-closed withdrawal.
#print axioms QCore.W45FbCrossUnitUserPremises.abi_drift_withdraws_fail_closed
#print axioms QCore.W45FbCrossUnitUserPremises.abi_drift_caller_clause_never_held

-- Defining-unit undecided body vs verified local body vs explicit cross-unit premise.
#print axioms QCore.W45FbCrossUnitUserPremises.undecided_local_body_is_opaque_and_not_refuted
#print axioms QCore.W45FbCrossUnitUserPremises.undecided_local_body_caller_never_held
#print axioms QCore.W45FbCrossUnitUserPremises.cross_unit_neutral_premise_is_explicit
#print axioms QCore.W45FbCrossUnitUserPremises.verified_local_body_eliminates_cross_unit_premise

-- Refuted-caller fail-closed holding.
#print axioms QCore.W45FbCrossUnitUserPremises.refuted_callee_is_opaque_everywhere
#print axioms QCore.W45FbCrossUnitUserPremises.refuted_caller_stays_held_unknown_or_worse
#print axioms QCore.W45FbCrossUnitUserPremises.single_refuted_call_verdict_is_unknown
#print axioms QCore.W45FbCrossUnitUserPremises.unchecked_non_refuted_callee_not_held_by_table

-- Concrete conformance witness.
#print axioms QCore.W45FbCrossUnitUserPremises.concrete_w45_fb_cross_unit_user_premises_witness

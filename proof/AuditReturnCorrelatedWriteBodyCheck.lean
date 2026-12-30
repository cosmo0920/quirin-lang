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

import QCore.ReturnCorrelatedWriteBodyCheck
import QCore.Vectors.ReturnCorrelatedWriteBodyCheckVectors

/-! Audited companion to RETURN-CORRELATED-WRITE-BODY-CHECK (defining-unit check of return-correlated writes). -/

#print axioms QCore.ReturnCorrelatedWriteBodyCheck.returnExitConfirms_sound
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.bodyConfirms_sound
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.unmodeled_body_withdraws
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.empty_exits_withdraws
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.unwritten_in_class_withdraws
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.unwritten_dynamic_withdraws
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.external_unit_keeps_fact
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.withdrawn_body_keeps_missing
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.body_check_non_vacuous
#print axioms QCore.ReturnCorrelatedWriteBodyCheck.returnExitConfirmsArgs_sound

#print axioms QCore.Vectors.ReturnCorrelatedWriteBodyCheckVectors.return_exit_confirms_vectors_hold
#print axioms QCore.Vectors.ReturnCorrelatedWriteBodyCheckVectors.body_confirms_single_vectors_hold

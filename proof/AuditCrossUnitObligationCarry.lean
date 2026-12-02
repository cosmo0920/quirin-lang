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

import QCore.CrossUnitObligationCarry

/-! Card CROSS-UNIT-OBLIGATION-CARRY: every public theorem of the one-hop
carriage of a home row's residual obligations is audited. -/

#print axioms QCore.CrossUnitObligationCarry.mem_premises
#print axioms QCore.CrossUnitObligationCarry.an_open_obligation_never_crosses
#print axioms QCore.CrossUnitObligationCarry.an_unsafe_or_unclean_home_never_crosses
#print axioms QCore.CrossUnitObligationCarry.every_premise_crosses
#print axioms QCore.CrossUnitObligationCarry.an_accepted_slot_is_the_replay
#print axioms QCore.CrossUnitObligationCarry.a_mismatched_slot_is_refused
#print axioms QCore.CrossUnitObligationCarry.a_mismatched_link_is_refused
#print axioms QCore.CrossUnitObligationCarry.a_stale_home_is_refused
#print axioms QCore.CrossUnitObligationCarry.a_refuted_home_is_refused
#print axioms QCore.CrossUnitObligationCarry.a_carried_obligation_is_never_dropped
#print axioms QCore.CrossUnitObligationCarry.the_carriage_is_premises_alone
#print axioms QCore.CrossUnitObligationCarry.the_carriage_keeps_the_verdict
#print axioms QCore.CrossUnitObligationCarry.the_export_vectors_are_export
#print axioms QCore.CrossUnitObligationCarry.the_check_vectors_are_check

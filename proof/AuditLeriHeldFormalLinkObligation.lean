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

import QCore.LeriHeldFormalLinkObligation

/-! Audited companion to `LERI-HELD-FORMAL-LINK-OBLIGATION`. -/

-- Verdict lattice helpers.
#print axioms QCore.LeriHeldFormalLinkObligation.joinVerdict_safe_left
#print axioms QCore.LeriHeldFormalLinkObligation.joinVerdict_safe_right
#print axioms QCore.LeriHeldFormalLinkObligation.joinVerdict_unknown_never_safe
#print axioms QCore.LeriHeldFormalLinkObligation.joinVerdict_unsafe_never_safe

-- Body-side held-arm decision (rule 46 (3) + rule 91).
#print axioms QCore.LeriHeldFormalLinkObligation.standalone_formal_without_evidence_refuses
#print axioms QCore.LeriHeldFormalLinkObligation.memberless_destroyer_refuses
#print axioms QCore.LeriHeldFormalLinkObligation.carried_ready_same_member_admits
#print axioms QCore.LeriHeldFormalLinkObligation.carried_mismatched_member_refuses
#print axioms QCore.LeriHeldFormalLinkObligation.carried_spent_record_refuses
#print axioms QCore.LeriHeldFormalLinkObligation.held_destroyer_safe_implies_unlink_defined
#print axioms QCore.LeriHeldFormalLinkObligation.opaque_write_kills_ready_record

-- Caller-side discharge (carried destroyer & exit-class precondition).
#print axioms QCore.LeriHeldFormalLinkObligation.caller_initialised_discharges_destroyer
#print axioms QCore.LeriHeldFormalLinkObligation.caller_uninitialised_refuses_destroyer
#print axioms QCore.LeriHeldFormalLinkObligation.caller_published_mismatch_refuses_destroyer
#print axioms QCore.LeriHeldFormalLinkObligation.caller_foreign_mismatch_refuses_destroyer
#print axioms QCore.LeriHeldFormalLinkObligation.caller_uninitialised_refuses_precondition
#print axioms QCore.LeriHeldFormalLinkObligation.caller_foreign_refuses_precondition
#print axioms QCore.LeriHeldFormalLinkObligation.caller_published_mismatch_refuses_precondition
#print axioms QCore.LeriHeldFormalLinkObligation.caller_initialised_discharges_precondition

-- Exit-class publication agreement & exit-observation fail-closedness.
#print axioms QCore.LeriHeldFormalLinkObligation.disagreeing_exit_classes_refuse
#print axioms QCore.LeriHeldFormalLinkObligation.carried_destroyer_unspent_release_refuses
#print axioms QCore.LeriHeldFormalLinkObligation.precondition_only_spent_release_refuses

-- Concrete conformance witness.
#print axioms QCore.LeriHeldFormalLinkObligation.concrete_leri_held_formal_link_obligation_witness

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

import QCore.JpcTransferSoundPremise
#print axioms QCore.JpcTransferSoundPremise.acquire_same_site_sound
#print axioms QCore.JpcTransferSoundPremise.acquire_other_site_sound
#print axioms QCore.JpcTransferSoundPremise.alias_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.clear_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.release_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.framed_call_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.unknown_bounded_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.unmodeled_refusal_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.noop_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.instr_step_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.edge_refine_preserves_soundness
#print axioms QCore.JpcTransferSoundPremise.null_branch_excludes_site
#print axioms QCore.JpcTransferSoundPremise.join_claims_sound
#print axioms QCore.JpcTransferSoundPremise.absent_branch_is_sound_for_any_claim
#print axioms QCore.JpcTransferSoundPremise.concrete_edge_is_transfer_sound
#print axioms QCore.JpcTransferSoundPremise.concrete_graph_fixed_point_is_sound
#print axioms QCore.JpcTransferSoundPremise.unmodeled_noop_violates_transfer_sound

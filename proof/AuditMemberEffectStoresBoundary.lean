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

import QCore.MemberEffectStoresBoundary

/-! Audited companion to card `MEMBER-EFFECT-STORES`
(gateway rule 38k fail-closed vs. `mes_caller_slot` hand-off boundary). -/

#print axioms QCore.MemberEffectStoresBoundary.refused_store_never_discharges_or_certifies_safe
#print axioms QCore.MemberEffectStoresBoundary.borrowed_pointer_store_refused
#print axioms QCore.MemberEffectStoresBoundary.double_store_slot_refused
#print axioms QCore.MemberEffectStoresBoundary.overwrite_bound_old_slot_refused
#print axioms QCore.MemberEffectStoresBoundary.released_or_stale_pointer_store_refused
#print axioms QCore.MemberEffectStoresBoundary.non_formal_or_invalid_root_store_refused
#print axioms QCore.MemberEffectStoresBoundary.single_hop_handoff_certifies_safe_with_premise
#print axioms QCore.MemberEffectStoresBoundary.handoff_callee_summary_withheld_from_callers
#print axioms QCore.MemberEffectStoresBoundary.overwrite_live_slot_leaks_without_premise
#print axioms QCore.MemberEffectStoresBoundary.member_effect_stores_boundary_soundness

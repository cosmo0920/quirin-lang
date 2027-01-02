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

import QCore.MemberEffectStoresHopAliasRoots

/-! Audited Lean companion to card `MEMBER-EFFECT-STORES-HOP-AND-ALIAS-ROOTS`.

Proves fail-closed refusal of rule-38k member-effect hand-off stores past a
pointer or indexed hop below the formal (`!#mes_in(#mes_place,#mes_parent)`)
or through a local/cast alias of the formal (`!#mes_formal_root()`), ensuring
ownership is never discharged and the store/row stays `Unknown` (never `Safe`),
alongside positive controls for direct single-hop formal hand-offs under
`mes_caller_slot` and direct owned allocations released cleanly with `q_free`.
-/

#print axioms QCore.MemberEffectStoresHopAliasRoots.non_formal_root_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.local_alias_of_formal_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.cast_local_alias_of_formal_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.row_with_non_formal_root_is_unknown
#print axioms QCore.MemberEffectStoresHopAliasRoots.bad_place_shape_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.any_extra_pointer_hop_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.pointer_hop_below_formal_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.indexed_hop_below_formal_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.union_or_bitfield_first_step_refused
#print axioms QCore.MemberEffectStoresHopAliasRoots.row_with_extra_hop_is_unknown
#print axioms QCore.MemberEffectStoresHopAliasRoots.setter_local_alias_falls_back
#print axioms QCore.MemberEffectStoresHopAliasRoots.setter_extra_hop_falls_back
#print axioms QCore.MemberEffectStoresHopAliasRoots.direct_single_hop_formal_admits
#print axioms QCore.MemberEffectStoresHopAliasRoots.direct_embedded_dot_chain_admits
#print axioms QCore.MemberEffectStoresHopAliasRoots.direct_single_hop_without_premise_stays_unknown
#print axioms QCore.MemberEffectStoresHopAliasRoots.direct_owned_release_certifies_safe
#print axioms QCore.MemberEffectStoresHopAliasRoots.hop_alias_decision_vectors_hold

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

import QCore.MemberEffectStoresReallocSelf

/-! Audited Lean companion to card `MEMBER-EFFECT-STORES-REALLOC-SELF`.

Proves fail-closed refusal (`Unknown`, never `Safe`) for nullable realloc
self-assignment into a formal's member (`p->buf = q_realloc(p->buf, n)`),
non-null realloc self-assignment without checked support, and temp-variable
member stores after reading `p->buf` at `realloc`, alongside operational leak
witnesses on `NULL` failure and positive soundness proofs for the local
temp-variable guarded realloc pattern and non-realloc owned member hand-off.
-/

#print axioms QCore.MemberEffectStoresReallocSelf.nullable_realloc_self_refused_with_reason
#print axioms QCore.MemberEffectStoresReallocSelf.nullable_realloc_self_node_unknown
#print axioms QCore.MemberEffectStoresReallocSelf.nullable_realloc_self_no_discharge
#print axioms QCore.MemberEffectStoresReallocSelf.nullable_realloc_self_negates_condition
#print axioms QCore.MemberEffectStoresReallocSelf.nonnull_realloc_self_still_refused
#print axioms QCore.MemberEffectStoresReallocSelf.temp_member_store_after_realloc_read_refused
#print axioms QCore.MemberEffectStoresReallocSelf.owned_member_handoff_admitted
#print axioms QCore.MemberEffectStoresReallocSelf.direct_member_self_assign_leaks_on_null
#print axioms QCore.MemberEffectStoresReallocSelf.unguarded_temp_member_store_leaks_on_null
#print axioms QCore.MemberEffectStoresReallocSelf.local_direct_self_assign_not_clean_on_null
#print axioms QCore.MemberEffectStoresReallocSelf.local_guarded_temp_realloc_clean_all_outcomes
#print axioms QCore.MemberEffectStoresReallocSelf.all_member_realloc_patterns_never_safe
#print axioms QCore.MemberEffectStoresReallocSelf.leaky_patterns_never_safe
#print axioms QCore.MemberEffectStoresReallocSelf.local_guarded_temp_pattern_safe_and_sound

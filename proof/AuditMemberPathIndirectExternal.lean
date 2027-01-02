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

import QCore.MemberPathIndirectExternal

/-! Audited companion to MEMBER-PATH-STATES-THROUGH-INDIRECT-AND-EXTERNAL-CALLS (gateway rule 30; contract specification C04.19.6): member-path body verification is sound over explicit call kinds and view reachability, and fails closed to `Standing.assumption` (refusing body-proof promotion) whenever an unfollowed indirect, external, or non-`static` call may reach a stated path — directly, after a null store, inside a followed `static` helper, or even before a null test on a `#stale`/`#kept` path — while non-reaching calls preserve validation and followed `static` helpers that clear the path validate and promote. -/

#print axioms QCore.MemberPathIndirectExternal.untouched_end_is_entry
#print axioms QCore.MemberPathIndirectExternal.aexec_sound
#print axioms QCore.MemberPathIndirectExternal.validated_must_reads_null
#print axioms QCore.MemberPathIndirectExternal.validated_set_is_kept_or_null
#print axioms QCore.MemberPathIndirectExternal.validated_stale_is_untouched
#print axioms QCore.MemberPathIndirectExternal.indirect_call_reaching_path_havocs
#print axioms QCore.MemberPathIndirectExternal.external_call_reaching_path_havocs
#print axioms QCore.MemberPathIndirectExternal.nonstatic_call_reaching_path_havocs
#print axioms QCore.MemberPathIndirectExternal.havoc_refuses_promotion
#print axioms QCore.MemberPathIndirectExternal.indirect_call_refuses_promotion
#print axioms QCore.MemberPathIndirectExternal.external_call_refuses_promotion
#print axioms QCore.MemberPathIndirectExternal.indirect_call_after_null_store_refuses_promotion
#print axioms QCore.MemberPathIndirectExternal.external_call_in_static_helper_refuses_promotion
#print axioms QCore.MemberPathIndirectExternal.indirect_or_external_call_followed_by_null_test_refuses_stale
#print axioms QCore.MemberPathIndirectExternal.disjoint_call_preserves_state
#print axioms QCore.MemberPathIndirectExternal.static_helper_clearing_validates

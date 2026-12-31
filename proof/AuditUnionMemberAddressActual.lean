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

import QCore.UnionMemberAddressActual
import QCore.Vectors.UnionMemberAddressActualVectors

/-! Audited companion to K7-UNION-MEMBER-ADDRESS-ACTUAL. -/

#print axioms QCore.Vectors.UnionMemberAddressActualVectors.decide_vectors_hold
#print axioms QCore.UnionMemberAddressActual.admitted_iff_all_premises
#print axioms QCore.UnionMemberAddressActual.non_borrowed_formal_refused
#print axioms QCore.UnionMemberAddressActual.cast_or_non_arrow_address_refused
#print axioms QCore.UnionMemberAddressActual.incomplete_or_volatile_union_refused
#print axioms QCore.UnionMemberAddressActual.non_addressable_member_refused
#print axioms QCore.UnionMemberAddressActual.punned_union_refused
#print axioms QCore.UnionMemberAddressActual.custody_bearing_sibling_refused
#print axioms QCore.UnionMemberAddressActual.unionMemberAddress_eq_base
#print axioms QCore.UnionMemberAddressActual.live_base_admitted_and_preserved
#print axioms QCore.UnionMemberAddressActual.released_base_caught_as_uaf
#print axioms QCore.UnionMemberAddressActual.maybe_null_base_refused
#print axioms QCore.UnionMemberAddressActual.sub_custody_base_refused
#print axioms QCore.UnionMemberAddressActual.borrowed_call_preserves_status
#print axioms QCore.UnionMemberAddressActual.check_ok_iff_live_non_null

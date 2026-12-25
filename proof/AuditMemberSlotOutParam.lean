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

import QCore.MemberSlotOutParam
import QCore.Vectors.MemberSlotOutParamVectors

/-! Audited companion to Card U5 (`MEMBER-EFFECT-STORES`): storing a callee's
`resource_out` allocation into a struct member slot `&obj->field` is `Safe`
(transfers ownership to `obj`, no orphan local leak) iff `obj` is live and
`field` is `uninit` or `null`; `owned` is refused as `overwriteLeak` (`Unsafe`),
`released` `obj` is refused as `useAfterRelease` (`Unsafe`), and any `unknown`
state is refused fail-closed (`Unknown`). -/

#print axioms QCore.MemberSlotOutParam.transfer_iff_live_and_empty
#print axioms QCore.MemberSlotOutParam.safe_iff_live_and_empty
#print axioms QCore.MemberSlotOutParam.owned_slot_refused_as_overwrite_leak
#print axioms QCore.MemberSlotOutParam.unknown_slot_refused_fail_closed
#print axioms QCore.MemberSlotOutParam.released_obj_refused_as_use_after_release
#print axioms QCore.MemberSlotOutParam.unknown_obj_refused_fail_closed
#print axioms QCore.MemberSlotOutParam.unknown_never_safe
#print axioms QCore.MemberSlotOutParam.unsafe_iff_overwrite_or_use_after_release
#print axioms QCore.MemberSlotOutParam.admitted_store_preserves_well_formed
#print axioms QCore.MemberSlotOutParam.admitted_fresh_transfers_to_obj
#print axioms QCore.MemberSlotOutParam.owned_overwrite_causes_leak
#print axioms QCore.MemberSlotOutParam.container_destructor_discharges_slot
#print axioms QCore.MemberSlotOutParam.write_after_destroy_refused
#print axioms QCore.MemberSlotOutParam.unknown_may_hide_owned_leak
#print axioms QCore.Vectors.MemberSlotOutParamVectors.outcome_vectors_hold
#print axioms QCore.Vectors.MemberSlotOutParamVectors.verdict_vectors_hold

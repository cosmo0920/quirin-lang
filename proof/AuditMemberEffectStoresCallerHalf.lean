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

import QCore.MemberEffectStoresCallerHalf

/-! Audited Lean companion to card `MEMBER-EFFECT-STORES-CALLER-HALF`.

Proves fail-closed caller-side handling (`Unknown`, never `Safe`) when a
helper hands off an owned allocation into a formal's member under rule 38k
(`mes_caller_slot`), operational leak witnesses when the caller frees only the
outer struct or overwrites a live old slot, soundness of the prospective
caller-half discharge gate, and positive controls for balanced caller cleanup
and pure scalar-init helpers.
-/

#print axioms QCore.MemberEffectStoresCallerHalf.handoff_helper_withholds_member_retention
#print axioms QCore.MemberEffectStoresCallerHalf.handoff_helper_withholds_neutral_init
#print axioms QCore.MemberEffectStoresCallerHalf.handoff_helper_has_pointer_store
#print axioms QCore.MemberEffectStoresCallerHalf.handoff_helper_publishes_no_summary
#print axioms QCore.MemberEffectStoresCallerHalf.safe_handoff_helper_still_withholds_summary
#print axioms QCore.MemberEffectStoresCallerHalf.pure_scalar_helper_publishes_summary
#print axioms QCore.MemberEffectStoresCallerHalf.neutral_init_helper_publishes_summary
#print axioms QCore.MemberEffectStoresCallerHalf.caller_of_handoff_helper_always_unknown
#print axioms QCore.MemberEffectStoresCallerHalf.caller_of_pure_scalar_helper_safe
#print axioms QCore.MemberEffectStoresCallerHalf.fresh_box_free_parent_only_after_handoff_leaks
#print axioms QCore.MemberEffectStoresCallerHalf.local_struct_unfreed_slot_after_handoff_leaks
#print axioms QCore.MemberEffectStoresCallerHalf.overwrite_live_old_slot_leaks_even_when_caller_frees_new_slot
#print axioms QCore.MemberEffectStoresCallerHalf.balanced_handoff_with_custody_free_slot_is_clean
#print axioms QCore.MemberEffectStoresCallerHalf.pure_scalar_helper_caller_is_clean
#print axioms QCore.MemberEffectStoresCallerHalf.prospective_caller_gate_sound
#print axioms QCore.MemberEffectStoresCallerHalf.formal_parent_always_cascades_fail_closed
#print axioms QCore.MemberEffectStoresCallerHalf.unfreed_slot_never_admitted
#print axioms QCore.MemberEffectStoresCallerHalf.unproven_old_slot_never_admitted
#print axioms QCore.MemberEffectStoresCallerHalf.leaky_caller_held_unknown_under_current_gate

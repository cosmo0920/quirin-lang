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

import QCore.RefcountDropOwnBodyTransfer

/-! Audited Lean companion to card `REFCOUNT-DROP-OWN-BODY-TRANSFER`.

Proves fail-closed handling of a declared reference-drop function's own body
under unbound-formal entry (never silently certifying a direct-freeing,
unmodeled, or double-dropping drop body as `Safe`), rule 13c withdrawal when
a drop body only calls `q_free(obj)`, and caller-side discharge through a
standing declared drop contract (certifying balanced `obj_new` + `obj_put` as
`Safe` while rejecting double-drop and omitted-drop callers as non-`Safe`).
-/

#print axioms QCore.RefcountDropOwnBodyTransfer.decide_drop_unbound_refuses_unheld
#print axioms QCore.RefcountDropOwnBodyTransfer.decide_drop_freed_is_overdrop
#print axioms QCore.RefcountDropOwnBodyTransfer.decide_drop_single_held_is_final
#print axioms QCore.RefcountDropOwnBodyTransfer.decide_drop_multi_held_decrements
#print axioms QCore.RefcountDropOwnBodyTransfer.own_body_direct_free_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.own_body_forward_drop_refuses_unheld
#print axioms QCore.RefcountDropOwnBodyTransfer.own_body_double_drop_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.own_body_any_action_unbound_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.direct_free_body_withdraws_contract
#print axioms QCore.RefcountDropOwnBodyTransfer.withdrawn_drop_caller_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.caller_double_drop_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.caller_omitted_drop_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.caller_keep_single_drop_never_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.caller_acquire_and_single_drop_certifies_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.caller_acquire_keep_and_double_drop_certifies_safe
#print axioms QCore.RefcountDropOwnBodyTransfer.transfer_asymmetry

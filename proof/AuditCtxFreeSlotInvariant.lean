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

import QCore.CtxFreeSlotInvariant

/-! Audited Lean companion to card `CTX-C6-FREE-SLOT-INVARIANT`.

Proves fail-closed non-Safe handling when cross-field free-slot invariants
(`fd == -1 -> ssl == NULL`) or caller premise `P-FD-NONNEG` are unproved
(closing `fd` without freeing `ssl`, overwriting `ssl` guarded only by
`fd == -1`, operating on untracked formal `struct slot *s`, or omitting the
unit body census / `P-FD-NONNEG` discharge premises), alongside positive
controls for explicit single-field guards (`if (fd >= 0) k_close(fd);` and
`if (ssl) q_free(ssl);`) and explicit free-before-overwrite.
-/

#print axioms QCore.CtxFreeSlotInvariant.joinVerdict_eq_safe_iff
#print axioms QCore.CtxFreeSlotInvariant.zeroed_slot_satisfies_invariant
#print axioms QCore.CtxFreeSlotInvariant.open_slot_satisfies_invariant
#print axioms QCore.CtxFreeSlotInvariant.unset_preserves_invariant
#print axioms QCore.CtxFreeSlotInvariant.close_fd_without_free_ssl_violates_invariant
#print axioms QCore.CtxFreeSlotInvariant.caller_fd_neg1_violates_invariant
#print axioms QCore.CtxFreeSlotInvariant.step_preserves_non_safe
#print axioms QCore.CtxFreeSlotInvariant.runSteps_preserves_non_safe
#print axioms QCore.CtxFreeSlotInvariant.finalize_ne_safe_of_status
#print axioms QCore.CtxFreeSlotInvariant.finalize_ne_safe_of_live_ssl
#print axioms QCore.CtxFreeSlotInvariant.finalize_ne_safe_of_open_fd
#print axioms QCore.CtxFreeSlotInvariant.close_fd_without_free_ssl_leaks_and_never_safe
#print axioms QCore.CtxFreeSlotInvariant.overwrite_ssl_under_fd_guard_without_free_leaks_and_never_safe
#print axioms QCore.CtxFreeSlotInvariant.overwrite_formal_ssl_under_fd_guard_never_safe
#print axioms QCore.CtxFreeSlotInvariant.close_formal_fd_never_safe
#print axioms QCore.CtxFreeSlotInvariant.reuse_without_census_never_safe
#print axioms QCore.CtxFreeSlotInvariant.reuse_without_p_fd_nonneg_never_safe
#print axioms QCore.CtxFreeSlotInvariant.reuse_with_occupied_slot_never_safe
#print axioms QCore.CtxFreeSlotInvariant.explicit_independent_guards_certify_safe
#print axioms QCore.CtxFreeSlotInvariant.explicit_free_before_overwrite_certifies_safe

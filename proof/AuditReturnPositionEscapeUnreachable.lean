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

import QCore.ReturnPositionEscapeUnreachable

/-! Audited Lean companion to card `RETURN-POSITION-ESCAPE-UNREACHABLE`.

Proves fail-closed non-Safe handling for return-position escape boundaries
(returning a released pointer, returning a derived pointer, returning an
offset/interior pointer over a live base, returning a second live allocation
while leaking the first, returning an unmodeled expression while holding a
live allocation, and returning an untracked F4 pointer chain while holding a
live local allocation), formalizes the measured boundary where the backstop
`NoOp` agrees with `EscapeIfOwned` on unbound chains while protecting against
false discharge if a chain were ever bound, and proves positive controls for
direct live owned return, release-first/return-second, and untracked-chain
return with no live obligations.
-/

#print axioms QCore.ReturnPositionEscapeUnreachable.joinVerdict_eq_safe_iff
#print axioms QCore.ReturnPositionEscapeUnreachable.escapeIfOwnedStep_preserves_non_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.offsetReturnStep_preserves_non_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.step_preserves_non_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.runSteps_preserves_non_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.finalize_ne_safe_of_status
#print axioms QCore.ReturnPositionEscapeUnreachable.finalize_ne_safe_of_live_site
#print axioms QCore.ReturnPositionEscapeUnreachable.untracked_chain_backstop_agrees_with_escape_when_unbound
#print axioms QCore.ReturnPositionEscapeUnreachable.backstop_prevents_false_escape_if_chain_were_bound
#print axioms QCore.ReturnPositionEscapeUnreachable.admitted_chain_escape_is_noop_under_base_invariant
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_released_pointer_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_derived_pointer_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_offset_pointer_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_second_live_while_leaking_first_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_unmodeled_expr_while_holding_live_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.returning_untracked_chain_while_holding_live_never_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.direct_live_owned_return_certifies_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.release_first_and_return_second_certifies_safe
#print axioms QCore.ReturnPositionEscapeUnreachable.untracked_chain_return_with_no_live_alloc_certifies_safe

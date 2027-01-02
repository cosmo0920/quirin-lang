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

import QCore.CallbackRequirementBesideDrop

/-! Audited Lean companion to card `CALLBACK-REQUIREMENT-BESIDE-DROP`.

Proves fail-closed refusal when a callback slot candidate requires the dropped
or released object to remain live (`resource_owned`), when a candidate has
member or release effects beside a drop, when a requirement hits an unfoldable
position (`out`/`removed`/`releasedIfHeap`), or when a callback requiring the
object live is invoked after release — alongside positive controls where a
contracted borrowed helper is invoked before release or a borrowed identity
candidate sits beside a drop/release and certifies `Safe`.
-/

#print axioms QCore.CallbackRequirementBesideDrop.fold_requirement_never_drops_to_borrowed
#print axioms QCore.CallbackRequirementBesideDrop.fold_requirement_nonnull_forbids_null
#print axioms QCore.CallbackRequirementBesideDrop.fold_requirement_borrowed_becomes_owned
#print axioms QCore.CallbackRequirementBesideDrop.fold_requirement_released_strengthens_nonnull
#print axioms QCore.CallbackRequirementBesideDrop.fold_requirement_unfoldable_positions_return_none
#print axioms QCore.CallbackRequirementBesideDrop.unfoldable_position_refuses_fail_closed
#print axioms QCore.CallbackRequirementBesideDrop.requirement_beside_reference_drop_refuses_fail_closed
#print axioms QCore.CallbackRequirementBesideDrop.requirement_only_beside_drop_gives_reference_drop_unheld
#print axioms QCore.CallbackRequirementBesideDrop.reference_drop_reading_independent_of_last_drop
#print axioms QCore.CallbackRequirementBesideDrop.member_effect_beside_drop_refuses_fail_closed
#print axioms QCore.CallbackRequirementBesideDrop.releasing_candidate_beside_drop_refuses_fail_closed
#print axioms QCore.CallbackRequirementBesideDrop.nonnull_requirement_beside_nullable_release_on_null_refuses
#print axioms QCore.CallbackRequirementBesideDrop.callback_after_release_never_safe
#print axioms QCore.CallbackRequirementBesideDrop.borrowed_identity_beside_drop_certifies_safe
#print axioms QCore.CallbackRequirementBesideDrop.borrowed_helper_before_release_certifies_safe
#print axioms QCore.CallbackRequirementBesideDrop.borrowed_identity_beside_release_certifies_safe

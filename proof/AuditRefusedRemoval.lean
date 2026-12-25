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

import QCore.RefusedRemoval
import QCore.Vectors.RefusedRemovalVectors

/-! Card **REFUSED-REMOVED-RESULT-STORE-ACCUSATION** (rule 5l (7)): a declared
removal refused before its effect ends the containments it may have ended
(`legacy_refused_removal::apply`).

Audited: the item the call names is neither a custody conflict, a double
release after its owner, nor a leak; a site or an owner the call does not name
keeps its readings; earlier and repeated releases stay accused; no new leak or
conflict appears; the node's refusal keeps the function out of `Safe`. The
decision table is bound to Rust by `refused_removal.vectors.json`. -/

#print axioms QCore.RefusedRemoval.a_named_item_is_no_conflict
#print axioms QCore.RefusedRemoval.a_named_item_outlives_its_owner
#print axioms QCore.RefusedRemoval.a_moved_item_is_not_leaked
#print axioms QCore.RefusedRemoval.an_unnamed_item_is_untouched
#print axioms QCore.RefusedRemoval.another_owner_keeps_the_conflict
#print axioms QCore.RefusedRemoval.an_earlier_release_is_kept
#print axioms QCore.RefusedRemoval.a_second_release_is_accused
#print axioms QCore.RefusedRemoval.no_new_leak
#print axioms QCore.RefusedRemoval.no_new_conflict
#print axioms QCore.RefusedRemoval.a_refused_removal_is_never_safe
#print axioms QCore.RefusedRemoval.the_skipped_effect_accused_correct_releases
#print axioms QCore.Vectors.RefusedRemovalVectors.may_have_detached_vectors_hold
#print axioms QCore.Vectors.RefusedRemovalVectors.may_have_detached_vectors_count

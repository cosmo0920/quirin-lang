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

import QCore.BoundRootNullableOrTracked

/-! Audited companion to CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (gateway rules 10t / 11d / 118). -/

-- Class 1: possibly-null borrowed alias.
#print axioms QCore.BoundRootNullableOrTracked.possibly_null_borrowed_alias_refuses_premise
#print axioms QCore.BoundRootNullableOrTracked.possibly_null_borrowed_alias_refuses_store_and_address
#print axioms QCore.BoundRootNullableOrTracked.possibly_null_borrowed_alias_refuses_chain_root
#print axioms QCore.BoundRootNullableOrTracked.possibly_null_borrowed_alias_not_safe

-- Class 2: non-live, nullable, or multi-target ambiguous tracked identity.
#print axioms QCore.BoundRootNullableOrTracked.tracked_root_refuses_bound_untracked_premise
#print axioms QCore.BoundRootNullableOrTracked.tracked_root_refuses_store_and_address
#print axioms QCore.BoundRootNullableOrTracked.freed_tracked_root_refuses_chain_root
#print axioms QCore.BoundRootNullableOrTracked.nullable_tracked_root_refuses_chain_root
#print axioms QCore.BoundRootNullableOrTracked.multi_target_tracked_root_refuses_chain_root
#print axioms QCore.BoundRootNullableOrTracked.non_live_or_ambiguous_tracked_not_safe

-- Class 3: ineligible root (address-taken `&r`, shadowed).
#print axioms QCore.BoundRootNullableOrTracked.address_taken_root_refuses_all
#print axioms QCore.BoundRootNullableOrTracked.shadowed_root_refuses_all
#print axioms QCore.BoundRootNullableOrTracked.ineligible_root_not_safe

-- Class 4: root with a bound place rooted at it.
#print axioms QCore.BoundRootNullableOrTracked.rooted_place_bound_refuses_all
#print axioms QCore.BoundRootNullableOrTracked.rooted_place_bound_not_safe

-- Unified 4-class fail-closed refusal theorem.
#print axioms QCore.BoundRootNullableOrTracked.all_four_refusal_classes_never_safe

-- Positive controls.
#print axioms QCore.BoundRootNullableOrTracked.non_null_untracked_borrowed_root_admitted
#print axioms QCore.BoundRootNullableOrTracked.live_non_null_tracked_root_admitted

-- Function-level sticky fail-closed composition.
#print axioms QCore.BoundRootNullableOrTracked.joinVerdict_non_safe_left
#print axioms QCore.BoundRootNullableOrTracked.joinVerdict_non_safe_right
#print axioms QCore.BoundRootNullableOrTracked.foldl_joinVerdict_non_safe
#print axioms QCore.BoundRootNullableOrTracked.functionVerdict_refuses_on_any_refusal

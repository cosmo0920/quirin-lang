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

import QCore.SubObjectStoreOwnedValue

/-! Audited Lean companion to card **W45-SUB-OBJECT-STORE-OWNED-VALUE**
(`crates/qcore-c-gateway/src/legacy_sub_object_store.rs`,
`crates/qcore-c-gateway/src/pointer_store.rs`).

Every theorem below must depend only on standard Lean axioms (`propext`,
`Classical.choice`, `Quot.sound`) with zero `sorry` and zero project axioms. -/

-- Verdict lattice properties.
#print axioms QCore.SubObjectStoreOwnedValue.verdict_join_unknown_never_safe
#print axioms QCore.SubObjectStoreOwnedValue.verdict_join_never_safe_of_left

-- Fail-closed refusal for all tracked value classes.
#print axioms QCore.SubObjectStoreOwnedValue.local_owned_store_refuses_and_hands_on
#print axioms QCore.SubObjectStoreOwnedValue.aliased_owned_store_refuses_and_hands_on
#print axioms QCore.SubObjectStoreOwnedValue.derived_pointer_store_refuses_and_hands_on
#print axioms QCore.SubObjectStoreOwnedValue.owned_call_result_classifier_refuses
#print axioms QCore.SubObjectStoreOwnedValue.owned_call_result_transfer_fallback_hands_on
#print axioms QCore.SubObjectStoreOwnedValue.tracked_record_destination_refuses
#print axioms QCore.SubObjectStoreOwnedValue.unknown_value_store_refuses_and_never_safe

-- No false leak and release-after-escape is never Safe.
#print axioms QCore.SubObjectStoreOwnedValue.refused_store_withdraws_leak_claim
#print axioms QCore.SubObjectStoreOwnedValue.release_after_store_into_caller_record_never_safe

-- Positive controls.
#print axioms QCore.SubObjectStoreOwnedValue.neutral_untracked_store_admitted
#print axioms QCore.SubObjectStoreOwnedValue.static_none_call_store_admitted

-- Non-vacuity concrete witnesses.
#print axioms QCore.SubObjectStoreOwnedValue.witness_local_owned_into_local_record_refused
#print axioms QCore.SubObjectStoreOwnedValue.witness_local_owned_into_tracked_record_refused
#print axioms QCore.SubObjectStoreOwnedValue.witness_aliased_owned_refused
#print axioms QCore.SubObjectStoreOwnedValue.witness_derived_pointer_refused
#print axioms QCore.SubObjectStoreOwnedValue.witness_owned_call_result_refused
#print axioms QCore.SubObjectStoreOwnedValue.witness_release_after_escape_never_safe
#print axioms QCore.SubObjectStoreOwnedValue.witness_null_store_into_caller_record_safe
#print axioms QCore.SubObjectStoreOwnedValue.witness_static_none_call_into_caller_record_safe

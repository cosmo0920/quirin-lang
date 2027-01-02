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

import QCore.ConditionDiscardedDerivedResult

/-! Audited Lean companion to card W44-CONDITION-DISCARDED-DERIVED-RESULT.

Proves equivalence between lowering a discarded derived call result in a
condition as a discarded `None` (`destination = none`, `produced_sites = []`)
and binding it to a fresh synthetic temporary then discarding it, together
with preservation of source-base liveness obligations and custody-use controls.
-/

#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_equiv_temp
#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_close_and_classify_eq_temp
#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_freed_derived_source_accuses_uaf
#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_freed_identity_source_refuses
#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_preserves_all_statuses
#print axioms QCore.ConditionDiscardedDerivedResult.discarded_derived_live_source_is_noop
#print axioms QCore.ConditionDiscardedDerivedResult.tested_derived_accepted
#print axioms QCore.ConditionDiscardedDerivedResult.tested_owned_refused
#print axioms QCore.ConditionDiscardedDerivedResult.tested_reallocated_refused
#print axioms QCore.ConditionDiscardedDerivedResult.derived_result_passed_to_release_is_never_safe
#print axioms QCore.ConditionDiscardedDerivedResult.witness_freed_derived_source_in_condition_is_use_after_release
#print axioms QCore.ConditionDiscardedDerivedResult.witness_freed_identity_source_in_condition_is_refused
#print axioms QCore.ConditionDiscardedDerivedResult.witness_live_source_in_condition_certifies_safe
#print axioms QCore.ConditionDiscardedDerivedResult.witness_discarded_derived_condition_does_not_hide_base_leak

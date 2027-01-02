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

import QCore.MutexShareCrossArmDRevival

/-! Audited Lean companion to card `MUTEX-SHARE-CROSS-ARM-D-REVIVAL`.

Proves Arm D's fail-closed transfer-class agreement gate and revival backstop:
admission holds if and only if the transferability judgment admits under
`checkedMutex`, the declared transfer class agrees with both the payload kind's
class and `expectedPayloadClass`, candidate transfer classes are unique and
unambiguous, and the `resource_of` lookup succeeds. Also proves that adding a
second mutex-bearing kind carrying `expectedPayloadClass` revives Arm D and
fails closed when unregistered in `resource_of`.
-/

#print axioms QCore.MutexShareCrossArmDRevival.arm_d_admitted_iff
#print axioms QCore.MutexShareCrossArmDRevival.mismatched_kind_class_refused
#print axioms QCore.MutexShareCrossArmDRevival.mismatched_expected_class_refused
#print axioms QCore.MutexShareCrossArmDRevival.ambiguous_candidate_classes_refused
#print axioms QCore.MutexShareCrossArmDRevival.wrong_singleton_candidate_class_refused
#print axioms QCore.MutexShareCrossArmDRevival.unregistered_payload_refused
#print axioms QCore.MutexShareCrossArmDRevival.owned_buffer_class_differs_from_payload_class
#print axioms QCore.MutexShareCrossArmDRevival.owned_buffer_refused_by_arm_d_gate
#print axioms QCore.MutexShareCrossArmDRevival.unique_kind_carries_expected_payload_class
#print axioms QCore.MutexShareCrossArmDRevival.non_mutex_sharing_kinds_refused_by_judgment
#print axioms QCore.MutexShareCrossArmDRevival.canonical_protected_resource_admitted
#print axioms QCore.MutexShareCrossArmDRevival.second_mutex_kind_admits_by_class
#print axioms QCore.MutexShareCrossArmDRevival.second_mutex_kind_revives_arm_d_and_fails_closed
#print axioms QCore.MutexShareCrossArmDRevival.owned_buffer_revives_arm_d_and_fails_closed
#print axioms QCore.MutexShareCrossArmDRevival.non_mutex_extended_kinds_refused_before_arm_d
#print axioms QCore.MutexShareCrossArmDRevival.extended_arm_d_admits_iff

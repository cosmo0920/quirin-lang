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

import QCore.MutexShareCrossArmCRevival

/-! Audited Lean companion to card `MUTEX-SHARE-CROSS-ARM-C-REVIVAL`.

Proves Arm C's protocol-agreement gate in `lower_declared_share`:
admission occurs if and only if the transfer is `ShareUnderMutex(CheckedMutex)`;
any non-mutex transfer form or non-`CheckedMutex` protocol — including revived
mutex-family protocols (`rwLock`, `recursiveMutex`) that pass the received-kind
check as `mutexShare` — is refused fail-closed by Arm C.
-/

#print axioms QCore.MutexShareCrossArmCRevival.protocolInventoryIsComplete
#print axioms QCore.MutexShareCrossArmCRevival.kindInventoryIsComplete
#print axioms QCore.MutexShareCrossArmCRevival.armCProtocolGate_admitted_iff
#print axioms QCore.MutexShareCrossArmCRevival.armCProtocolGate_refuses_non_checked_mutex_protocol
#print axioms QCore.MutexShareCrossArmCRevival.armCProtocolGate_refuses_non_mutex_transfers
#print axioms QCore.MutexShareCrossArmCRevival.armCProtocolGate_refuses_none
#print axioms QCore.MutexShareCrossArmCRevival.currentJudgment_never_hits_armC
#print axioms QCore.MutexShareCrossArmCRevival.currentJudgment_admits_iff_protected_or_buffer
#print axioms QCore.MutexShareCrossArmCRevival.currentJudgment_fedKinds_admits_iff_protected
#print axioms QCore.MutexShareCrossArmCRevival.passThrough_reaches_armC_for_ownedBuffer
#print axioms QCore.MutexShareCrossArmCRevival.extendedProtocolInventoryIsComplete
#print axioms QCore.MutexShareCrossArmCRevival.extendedArmCGate_admitted_iff
#print axioms QCore.MutexShareCrossArmCRevival.extendedArmCGate_refuses_non_checked_mutex
#print axioms QCore.MutexShareCrossArmCRevival.extendedArmCGate_admits_only_checked_mutex
#print axioms QCore.MutexShareCrossArmCRevival.extendedArmCGate_positive_checked_mutex
#print axioms QCore.MutexShareCrossArmCRevival.receivedKind_does_not_intercept_mismatched_protocol
#print axioms QCore.MutexShareCrossArmCRevival.armC_catches_all_non_checked_mutex_protocols
#print axioms QCore.MutexShareCrossArmCRevival.armC_revival_witness_rwLock
#print axioms QCore.MutexShareCrossArmCRevival.armC_revival_witness_recursiveMutex

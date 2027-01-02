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

import QCore.QrClosureMutexBoundary

/-! Audited parity for card `W48-QR-CLOSURE-MUTEX`. -/

#print axioms QCore.QrClosureMutexBoundary.mutex_routes_refuse_closures
#print axioms QCore.QrClosureMutexBoundary.closure_on_mutex_route_never_hosts
#print axioms QCore.QrClosureMutexBoundary.shareUnderMutex_not_in_closureModes
#print axioms QCore.QrClosureMutexBoundary.closureKind_shareUnderMutex_never_admitted
#print axioms QCore.QrClosureMutexBoundary.closureKind_shareUnderMutex_never_delivers_mutexShare
#print axioms QCore.QrClosureMutexBoundary.named_worker_shareUnderMutex_admitted_by_judgment
#print axioms QCore.QrClosureMutexBoundary.closure_on_source_mutex_refused
#print axioms QCore.QrClosureMutexBoundary.closure_on_source_task_mutex_refused
#print axioms QCore.QrClosureMutexBoundary.closure_with_shareUnderMutex_refused_everywhere
#print axioms QCore.QrClosureMutexBoundary.named_worker_on_task_mutex_admitted
#print axioms QCore.QrClosureMutexBoundary.lexical_scope_on_source_mutex_admitted
#print axioms QCore.QrClosureMutexBoundary.named_vs_closure_contrast

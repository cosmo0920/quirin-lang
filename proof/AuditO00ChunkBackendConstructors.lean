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

import QCore.O00ChunkBackendConstructors

/-! Audited companion to card `O00-CHUNK-BACKEND-CONSTRUCTORS`. -/

-- Four-value verdict lattice properties.
#print axioms QCore.O00ChunkBackendConstructors.joinVerdict_unknown_never_safe
#print axioms QCore.O00ChunkBackendConstructors.joinVerdict_right_unknown_never_safe
#print axioms QCore.O00ChunkBackendConstructors.joinVerdict_unsafe_dominates_left
#print axioms QCore.O00ChunkBackendConstructors.joinVerdict_unsafe_dominates_right
#print axioms QCore.O00ChunkBackendConstructors.joinVerdict_safe_iff

-- Fail-closed backend constructor dispatch and published-result invariants.
#print axioms QCore.O00ChunkBackendConstructors.undeclared_file_backend_never_safe
#print axioms QCore.O00ChunkBackendConstructors.undeclared_memfs_backend_never_safe
#print axioms QCore.O00ChunkBackendConstructors.refused_published_result_never_safe
#print axioms QCore.O00ChunkBackendConstructors.void_member_store_never_safe
#print axioms QCore.O00ChunkBackendConstructors.shared_multi_constructor_local_never_safe
#print axioms QCore.O00ChunkBackendConstructors.post_null_member_read_or_close_never_safe

-- Certified Safe, preserved Unsafe leak, and soundness summary.
#print axioms QCore.O00ChunkBackendConstructors.declared_plain_backends_balanced_cleanup_certifies_safe
#print axioms QCore.O00ChunkBackendConstructors.declared_published_file_backend_balanced_cleanup_certifies_safe
#print axioms QCore.O00ChunkBackendConstructors.declared_backends_missing_cleanup_is_unsafe
#print axioms QCore.O00ChunkBackendConstructors.published_result_missing_cleanup_stays_unknown
#print axioms QCore.O00ChunkBackendConstructors.safe_implies_all_obligations_discharged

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

import QCore.AtomicFormalValueStore

/-! Audited companion to CG19-ATOMIC-FORMAL-VALUE-STORE-OUT-PARAMETER
(gateway rule 11i). -/
#print axioms QCore.AtomicFormalValueStore.scalar_formal_atomic_store_routed
#print axioms QCore.AtomicFormalValueStore.scalar_formal_matches_literal_store
#print axioms QCore.AtomicFormalValueStore.pointer_valued_atomic_store_never_safe
#print axioms QCore.AtomicFormalValueStore.pointer_pointee_atomic_store_never_safe
#print axioms QCore.AtomicFormalValueStore.tracked_descriptor_atomic_store_never_safe
#print axioms QCore.AtomicFormalValueStore.freed_atomic_base_never_safe
#print axioms QCore.AtomicFormalValueStore.unchecked_nullable_atomic_base_never_safe
#print axioms QCore.AtomicFormalValueStore.non_atomic_out_parameter_unchanged
#print axioms QCore.AtomicFormalValueStore.safe_requires_valid_scalar_direct_atomic

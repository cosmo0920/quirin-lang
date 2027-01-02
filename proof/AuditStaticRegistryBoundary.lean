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

import QCore.StaticRegistryBoundary

/-! Audited companion to CG15-STATIC-REGISTRY-CONTRACT (gateway rule 11h). -/
#print axioms QCore.StaticRegistryBoundary.all_static_slots_outlive_frame
#print axioms QCore.StaticRegistryBoundary.decide_admitted_iff_neutral
#print axioms QCore.StaticRegistryBoundary.decide_tracked_always_refuses
#print axioms QCore.StaticRegistryBoundary.refused_is_sticky
#print axioms QCore.StaticRegistryBoundary.run_refused_is_sticky
#print axioms QCore.StaticRegistryBoundary.discharged_never_grows
#print axioms QCore.StaticRegistryBoundary.run_discharged_unchanged
#print axioms QCore.StaticRegistryBoundary.tracked_store_refuses_fail_closed
#print axioms QCore.StaticRegistryBoundary.tracked_store_never_safe
#print axioms QCore.StaticRegistryBoundary.tracked_store_never_false_leak
#print axioms QCore.StaticRegistryBoundary.tracked_store_never_discharged_to_caller
#print axioms QCore.StaticRegistryBoundary.extern_global_store_refuses
#print axioms QCore.StaticRegistryBoundary.file_scope_static_store_refuses
#print axioms QCore.StaticRegistryBoundary.function_local_static_store_refuses
#print axioms QCore.StaticRegistryBoundary.static_struct_member_store_refuses
#print axioms QCore.StaticRegistryBoundary.null_store_into_static_preserves_frame
#print axioms QCore.StaticRegistryBoundary.scalar_store_into_static_preserves_frame
#print axioms QCore.StaticRegistryBoundary.static_literal_store_into_static_preserves_frame
#print axioms QCore.StaticRegistryBoundary.local_alloc_and_free_is_safe
#print axioms QCore.StaticRegistryBoundary.neutral_static_store_with_local_free_is_safe
#print axioms QCore.StaticRegistryBoundary.read_static_table_is_safe

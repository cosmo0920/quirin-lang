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

import QCore.LegacySyncBuiltinsBoundary

/-! Audited companion to CG28-LEGACY-SYNC-BUILTINS (gateway rule 11t). -/
#print axioms QCore.LegacySyncBuiltinsBoundary.formTable_sync_prefix_all_legacy
#print axioms QCore.LegacySyncBuiltinsBoundary.sync_prefix_names_atomic_builtin
#print axioms QCore.LegacySyncBuiltinsBoundary.any_sync_prefix_refused
#print axioms QCore.LegacySyncBuiltinsBoundary.any_sync_prefix_never_routed
#print axioms QCore.LegacySyncBuiltinsBoundary.listed_legacy_sync_lookup_all
#print axioms QCore.LegacySyncBuiltinsBoundary.sized_legacy_sync_lookup_all_none
#print axioms QCore.LegacySyncBuiltinsBoundary.sized_legacy_sync_all_sync_prefix
#print axioms QCore.LegacySyncBuiltinsBoundary.listed_legacy_sync_refused_by_name
#print axioms QCore.LegacySyncBuiltinsBoundary.unsized_full_barrier_refused_by_name
#print axioms QCore.LegacySyncBuiltinsBoundary.sync_lock_test_and_set_refused_by_name
#print axioms QCore.LegacySyncBuiltinsBoundary.sync_synchronize_refused_by_name
#print axioms QCore.LegacySyncBuiltinsBoundary.sized_legacy_sync_refused_as_unlisted
#print axioms QCore.LegacySyncBuiltinsBoundary.route_g_listed_legacy_sync_unknown
#print axioms QCore.LegacySyncBuiltinsBoundary.route_g_sized_legacy_sync_unknown
#print axioms QCore.LegacySyncBuiltinsBoundary.route_g_any_sync_prefix_never_safe
#print axioms QCore.LegacySyncBuiltinsBoundary.route_t_listed_legacy_sync_refused
#print axioms QCore.LegacySyncBuiltinsBoundary.route_t_sized_legacy_sync_refused
#print axioms QCore.LegacySyncBuiltinsBoundary.route_t_any_sync_prefix_never_admitted
#print axioms QCore.LegacySyncBuiltinsBoundary.atomic_fetch_add_relaxed_routed
#print axioms QCore.LegacySyncBuiltinsBoundary.atomic_fetch_add_valid_orders_routed
#print axioms QCore.LegacySyncBuiltinsBoundary.atomic_load_n_valid_orders_routed
#print axioms QCore.LegacySyncBuiltinsBoundary.atomic_fetch_add_route_t_refused_as_routed

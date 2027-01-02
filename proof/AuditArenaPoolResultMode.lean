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

import QCore.ArenaPoolResultMode

/-! Audited parity for card W47-ARENA-POOL-RESULT-MODE. -/

-- Helper lemmas on pool lists
#print axioms QCore.ArenaPoolResultMode.findPool_removePool_self
#print axioms QCore.ArenaPoolResultMode.findPool_bumpPoolEpoch_self

-- Decision-table soundness
#print axioms QCore.ArenaPoolResultMode.resolve_arenaOrOwned_null
#print axioms QCore.ArenaPoolResultMode.resolve_arenaOrOwned_nonnull
#print axioms QCore.ArenaPoolResultMode.resolve_interior_nonnull
#print axioms QCore.ArenaPoolResultMode.resolve_unknown_refuses
#print axioms QCore.ArenaPoolResultMode.resolve_interior_null_refuses

-- Monotonicity of violation and fail-closed refusal
#print axioms QCore.ArenaPoolResultMode.step_preserves_violated
#print axioms QCore.ArenaPoolResultMode.run_preserves_violated
#print axioms QCore.ArenaPoolResultMode.step_preserves_refused
#print axioms QCore.ArenaPoolResultMode.run_preserves_refused
#print axioms QCore.ArenaPoolResultMode.violated_is_unsafe
#print axioms QCore.ArenaPoolResultMode.refused_never_safe

-- Negative fail-closed controls
#print axioms QCore.ArenaPoolResultMode.free_pool_result_is_violated
#print axioms QCore.ArenaPoolResultMode.free_pool_result_never_safe
#print axioms QCore.ArenaPoolResultMode.use_after_pool_destroy_is_violated
#print axioms QCore.ArenaPoolResultMode.use_after_pool_destroy_never_safe
#print axioms QCore.ArenaPoolResultMode.use_after_pool_reset_is_violated
#print axioms QCore.ArenaPoolResultMode.use_after_pool_reset_never_safe
#print axioms QCore.ArenaPoolResultMode.leaked_pool_is_unsafe
#print axioms QCore.ArenaPoolResultMode.alloc_from_destroyed_pool_is_unsafe
#print axioms QCore.ArenaPoolResultMode.unknown_arena_actual_never_safe
#print axioms QCore.ArenaPoolResultMode.uncontracted_reset_never_safe

-- Positive controls
#print axioms QCore.ArenaPoolResultMode.pool_alloc_use_destroy_is_safe
#print axioms QCore.ArenaPoolResultMode.pool_multi_alloc_use_destroy_is_safe
#print axioms QCore.ArenaPoolResultMode.pool_reset_then_fresh_alloc_destroy_is_safe
#print axioms QCore.ArenaPoolResultMode.arena_or_owned_null_freed_is_safe

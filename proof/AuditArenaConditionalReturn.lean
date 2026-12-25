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

import QCore.ArenaConditionalReturn

-- Card U3 (§C04.24): `resource_return_arena_or_owned(arena, nullable|nonnull)`.

-- Decision-table soundness
#print axioms QCore.ArenaConditionalReturn.resolve_null_yields_heap_owned
#print axioms QCore.ArenaConditionalReturn.resolve_nonnull_yields_borrowed_from
#print axioms QCore.ArenaConditionalReturn.resolve_unknown_refuses_fail_closed
#print axioms QCore.ArenaConditionalReturn.resolve_unknown_never_owned_or_borrowed

-- Monotonicity of refusal and safety violation
#print axioms QCore.ArenaConditionalReturn.step_preserves_refused
#print axioms QCore.ArenaConditionalReturn.run_preserves_refused
#print axioms QCore.ArenaConditionalReturn.step_preserves_violated
#print axioms QCore.ArenaConditionalReturn.run_preserves_violated
#print axioms QCore.ArenaConditionalReturn.refused_never_safe
#print axioms QCore.ArenaConditionalReturn.violated_is_unsafe

-- Null arm (`arena == null`): fresh heap-owned obligation
#print axioms QCore.ArenaConditionalReturn.null_arm_mints_live_owned
#print axioms QCore.ArenaConditionalReturn.null_arm_exit_without_free_is_refused
#print axioms QCore.ArenaConditionalReturn.null_arm_leak_from_empty_is_unsafe
#print axioms QCore.ArenaConditionalReturn.null_arm_freed_before_exit_is_safe
#print axioms QCore.ArenaConditionalReturn.null_arm_double_free_is_unsafe
#print axioms QCore.ArenaConditionalReturn.null_arm_use_after_free_is_unsafe

-- Non-null arm (`arena == nonnull a`): region-borrowed handle
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_mints_no_owned_obligation
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_exit_without_free_is_safe
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_free_is_violated
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_free_is_refused
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_use_after_arena_destroy_is_violated
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_use_after_arena_destroy_is_refused
#print axioms QCore.ArenaConditionalReturn.nonnull_arm_dead_arena_is_refused

-- Unknown arm (`arena == unknown`): fail-closed refusal
#print axioms QCore.ArenaConditionalReturn.unknown_arm_sets_refused
#print axioms QCore.ArenaConditionalReturn.unknown_arm_preserves_live_owned
#print axioms QCore.ArenaConditionalReturn.unknown_arm_never_safe
#print axioms QCore.ArenaConditionalReturn.unknown_arm_from_empty_is_unknown

-- Shared decision vectors (pinned with Rust)
#print axioms QCore.ArenaConditionalReturn.decision_vectors_hold

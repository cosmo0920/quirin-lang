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

import QCore.ArenaInteriorReading

/-! Audited parity for card W47-ARENA-INTERIOR-READING. -/

-- Helper lemmas
#print axioms QCore.ArenaInteriorReading.any_removeArena_self
#print axioms QCore.ArenaInteriorReading.isLiveArena_removeArena_self

-- Monotonicity of violation and fail-closed refusal
#print axioms QCore.ArenaInteriorReading.step_preserves_violated
#print axioms QCore.ArenaInteriorReading.run_preserves_violated
#print axioms QCore.ArenaInteriorReading.step_preserves_refused
#print axioms QCore.ArenaInteriorReading.run_preserves_refused
#print axioms QCore.ArenaInteriorReading.violated_is_unsafe
#print axioms QCore.ArenaInteriorReading.refused_never_safe

-- Negative fail-closed controls
#print axioms QCore.ArenaInteriorReading.free_interior_is_violated
#print axioms QCore.ArenaInteriorReading.free_interior_never_safe
#print axioms QCore.ArenaInteriorReading.use_after_arena_destroy_is_violated
#print axioms QCore.ArenaInteriorReading.use_after_arena_destroy_never_safe
#print axioms QCore.ArenaInteriorReading.deref_after_arena_destroy_is_violated
#print axioms QCore.ArenaInteriorReading.deref_after_arena_destroy_never_safe
#print axioms QCore.ArenaInteriorReading.unchecked_nullable_deref_is_refused
#print axioms QCore.ArenaInteriorReading.unchecked_nullable_deref_never_safe
#print axioms QCore.ArenaInteriorReading.leaked_arena_is_unsafe
#print axioms QCore.ArenaInteriorReading.alloc_from_destroyed_arena_is_unsafe

-- Positive controls
#print axioms QCore.ArenaInteriorReading.null_checked_deref_use_destroy_is_safe
#print axioms QCore.ArenaInteriorReading.multi_interior_alloc_null_checked_destroy_is_safe
#print axioms QCore.ArenaInteriorReading.nonnull_interior_deref_destroy_is_safe

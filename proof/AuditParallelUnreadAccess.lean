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

import QCore.ParallelRace
import QCore.Vectors.ParallelRaceVectors

#print axioms QCore.Vectors.ParallelRaceVectors.refusal_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.refusal_vectors_count
#print axioms QCore.ParallelRace.an_unread_worker_access_is_never_safe
#print axioms QCore.ParallelRace.an_unread_master_access_is_never_safe
#print axioms QCore.ParallelRace.an_unread_access_keeps_unsafe
#print axioms QCore.ParallelRace.a_safe_conflict_never_races
#print axioms QCore.ParallelRace.an_unsafe_conflict_always_races
#print axioms QCore.ParallelRace.a_safe_immutable_use_never_writes
#print axioms QCore.ParallelRace.an_unsafe_immutable_use_always_writes
#print axioms QCore.ParallelRace.a_guarded_use_without_the_lock_is_never_safe
#print axioms QCore.ParallelRace.an_unsafe_guarded_use_always_touches
#print axioms QCore.ParallelRace.a_confined_use_is_never_safe
#print axioms QCore.ParallelRace.a_safe_uncovered_use_is_direct
#print axioms QCore.Vectors.ParallelRaceVectors.guarded_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.guarded_vectors_count
#print axioms QCore.Vectors.ParallelRaceVectors.immutable_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.immutable_vectors_count
#print axioms QCore.Vectors.ParallelRaceVectors.confined_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.confined_vectors_count
#print axioms QCore.Vectors.ParallelRaceVectors.uncovered_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.uncovered_vectors_count
#print axioms QCore.Vectors.ParallelRaceVectors.conflict_vectors_hold
#print axioms QCore.Vectors.ParallelRaceVectors.conflict_vectors_count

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

import QCore.NestedClosureSpawn
import QCore.Vectors.NestedClosureSpawnVectors

-- Card CONF-NESTED-WORKERS-CLOSURE-SPAWN: a leaf closure spawned by a named
-- nested worker.

-- Who may spawn, with its exact condition, bound to Rust and to the source
-- route by `nested_closure_spawn.vectors.json`.
#print axioms QCore.NestedClosureSpawn.spawnedWorkerMaySpawn_iff
#print axioms QCore.NestedClosureSpawn.aClosureNeverSpawns
#print axioms QCore.NestedClosureSpawn.chainAdmitted_iff
#print axioms QCore.NestedClosureSpawn.theLeafRuleAdmitsOneWorker

-- When a closure's parameters are decided, and from which site.
#print axioms QCore.NestedClosureSpawn.everySiteStandsInANamedFunction
#print axioms QCore.NestedClosureSpawn.leafClosuresAreDecidedInOnePass
#print axioms QCore.NestedClosureSpawn.aClosureWithNoSiteIsNeverDecided
#print axioms QCore.NestedClosureSpawn.aClosureInAClosureNeedsASecondPass
#print axioms QCore.NestedClosureSpawn.aClosuresParametersAreItsOwnSites

-- What only a worker can capture is refused.
#print axioms QCore.NestedClosureSpawn.aWorkersBorrowIsNotHandedOn

-- The lift changes no task IR, whoever spawns.
#print axioms QCore.NestedClosureSpawn.everySpawnLowersAsItsTwin
#print axioms QCore.NestedClosureSpawn.aRefusedSpawnRefusesEveryTwin

-- The shared vectors.
#print axioms QCore.Vectors.NestedClosureSpawnVectors.spawned_worker_may_spawn_vectors_hold
#print axioms QCore.Vectors.NestedClosureSpawnVectors.spawned_worker_may_spawn_vectors_count
#print axioms QCore.Vectors.NestedClosureSpawnVectors.chain_admitted_vectors_hold
#print axioms QCore.Vectors.NestedClosureSpawnVectors.chain_admitted_vectors_count

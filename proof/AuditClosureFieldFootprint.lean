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

import QCore.ClosureFieldFootprint

-- Card `W48-QR-CLOSURE-ROUTES`: closures lowered on the field-footprint route
-- (`source.bitfield-concurrency.v1`) are twin-identical to hand-written named
-- workers in derived footprints and `DisjointFootprints` decisions, and
-- unsupported closure shapes refuse fail-closed.

#print axioms QCore.ClosureFieldFootprint.lowerSpawn_workerName_irrelevant
#print axioms QCore.ClosureFieldFootprint.binder_renaming_preserves_lowered
#print axioms QCore.ClosureFieldFootprint.lifted_closure_write_eq_named_twin
#print axioms QCore.ClosureFieldFootprint.lifted_closure_footprint_eq_named_twin
#print axioms QCore.ClosureFieldFootprint.lifted_closure_pair_decision_eq_named_twin
#print axioms QCore.ClosureFieldFootprint.closure_disjoint_fields_admitted
#print axioms QCore.ClosureFieldFootprint.closure_distinct_units_admitted
#print axioms QCore.ClosureFieldFootprint.closure_shared_unit_refused
#print axioms QCore.ClosureFieldFootprint.non_write_capture_refused
#print axioms QCore.ClosureFieldFootprint.non_unit_return_refused
#print axioms QCore.ClosureFieldFootprint.wrong_effects_refused
#print axioms QCore.ClosureFieldFootprint.nested_spawn_body_refused
#print axioms QCore.ClosureFieldFootprint.unknown_field_refused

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

import QCore.ScalarCallsConstructs
import QCore.Vectors.ScalarCallsConstructsVectors

-- Card SCALAR-CALLS-TYPE-SOUNDNESS: type soundness of a fragment of
-- `source.scalar-calls.v1`, for the Lean checker and evaluator. The Rust checker
-- and evaluator are bound to them by the decision vectors only.

#print axioms QCore.ScalarCallsConstructs.decideModule_never_stuck
#print axioms QCore.ScalarCallsConstructs.leaf_bound

#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.uses_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.variants_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.variants_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.variants_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.variants_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.throwing_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.throwing_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.records_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_6_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.random_6_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_0_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_0_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_1_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_1_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_2_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_2_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_3_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_3_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_4_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_4_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_5_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_5_vectors_count
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_6_vectors_hold
#print axioms QCore.Vectors.ScalarCallsConstructsVectors.edited_6_vectors_count

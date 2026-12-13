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

import QCore.OtelEncodeFailureWitness
import QCore.Vectors.OtelEncodeFailureWitnessVectors

/-! Audited companion to card FQ-14 (`QCore.OtelEncodeFailureWitness`). -/

#print axioms QCore.OtelEncodeFailureWitness.first_failure_leaks_array
#print axioms QCore.OtelEncodeFailureWitness.first_failure_leaks_no_element
#print axioms QCore.OtelEncodeFailureWitness.later_failure_releases_array
#print axioms QCore.OtelEncodeFailureWitness.spans_later_failure_leaks_nothing
#print axioms QCore.OtelEncodeFailureWitness.scope_later_failure_leaks_one_element
#print axioms QCore.OtelEncodeFailureWitness.leaks_iff

#print axioms QCore.Vectors.OtelEncodeFailureWitnessVectors.array_leaked_vectors_hold
#print axioms QCore.Vectors.OtelEncodeFailureWitnessVectors.array_leaked_vectors_count
#print axioms QCore.Vectors.OtelEncodeFailureWitnessVectors.elements_leaked_vectors_hold
#print axioms QCore.Vectors.OtelEncodeFailureWitnessVectors.elements_leaked_vectors_count

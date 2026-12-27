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
import QCore.DeclarationHead
import QCore.Vectors.DeclarationHeadVectors

-- Card MUTEX-FACT-USE-AFTER-OPEN-WRITE, FUNCTION-NAME-TAIL-IS-DISCARDED (row R07).
#print axioms QCore.DeclarationHead.reading_iff
#print axioms QCore.DeclarationHead.stray_after_name_is_refused
#print axioms QCore.DeclarationHead.function_head_iff
#print axioms QCore.DeclarationHead.no_name_is_refused

#print axioms QCore.Vectors.DeclarationHeadVectors.function_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.function_vectors_count
#print axioms QCore.Vectors.DeclarationHeadVectors.type_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.type_vectors_count
#print axioms QCore.Vectors.DeclarationHeadVectors.constant_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.constant_vectors_count
#print axioms QCore.Vectors.DeclarationHeadVectors.error_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.error_vectors_count
#print axioms QCore.Vectors.DeclarationHeadVectors.resource_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.resource_vectors_count
#print axioms QCore.Vectors.DeclarationHeadVectors.scope_vectors_hold
#print axioms QCore.Vectors.DeclarationHeadVectors.scope_vectors_count

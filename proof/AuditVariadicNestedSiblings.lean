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

import QCore.VariadicNestedSiblings
import QCore.Vectors.VariadicNestedSiblingsVectors

/-! Audited Lean companion to gateway rule 5f (B04 sibling-set admission and
`decision-vectors/1` binding over `QCore.VariadicNested`). -/

#print axioms QCore.VariadicNestedSiblings.a_refused_sibling_refuses_the_whole_set
#print axioms QCore.VariadicNestedSiblings.every_member_of_an_admitted_sibling_set_is_admitted
#print axioms QCore.Vectors.VariadicNestedSiblingsVectors.nested_admission_vectors_hold
#print axioms QCore.Vectors.VariadicNestedSiblingsVectors.sibling_set_vectors_hold

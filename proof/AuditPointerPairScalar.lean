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

import QCore.PointerPairScalar
import QCore.Vectors.PointerPairScalarVectors

#print axioms QCore.PointerPairScalar.a_difference_names_no_object
#print axioms QCore.PointerPairScalar.a_difference_rebuilds_the_subtrahends_object
#print axioms QCore.PointerPairScalar.an_offset_never_changes_the_object
#print axioms QCore.PointerPairScalar.a_difference_with_null_is_refused
#print axioms QCore.PointerPairScalar.an_admitted_pair_holds_a_load
#print axioms QCore.PointerPairScalar.an_other_operand_is_refused
#print axioms QCore.PointerPairScalar.the_statement_changes_no_custody
#print axioms QCore.PointerPairScalar.an_admitted_statement_reads_live_roots
#print axioms QCore.PointerPairScalar.a_released_root_is_never_admitted
#print axioms QCore.PointerPairScalar.a_refused_pair_keeps_the_refusal
#print axioms QCore.Vectors.PointerPairScalarVectors.admitted_vectors_hold

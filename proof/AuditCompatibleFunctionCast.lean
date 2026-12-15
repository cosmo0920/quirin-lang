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

import QCore.CompatibleFunctionCast
import QCore.Vectors.CompatibleFunctionCastVectors

/-! Audited Lean companion to card FQ-58 (follow-up
CG22-CALLBACK-OPEN-ACTUALS, rule 11p amended).

The model states C11 6.7.6.3p15's parameter clauses over numbered types and
the admission rule 11p's resolution applies to Clang's implicit `BitCast` of
an unprototyped designator: admitted only to a prototype with no parameters,
with the same return type, of a function the unit defines and declares only as
`R ()` or `R (void)`, and then every declaration is compatible with the
destination; an admitted cast adds no candidate, and every other cast stays an
open set, `Unknown` under rule 11p's join. Faithful C type and declaration
extraction, the default argument promotions and the Rust-to-Lean
correspondence are explicit review premises, per standing constraint 28; the
generated vector theorems bind the admission to `compatible_function_cast`.
-/

#print axioms QCore.CompatibleFunctionCast.admitted_only_from_unprototyped_to_void
#print axioms QCore.CompatibleFunctionCast.an_empty_declaration_is_compatible
#print axioms QCore.CompatibleFunctionCast.an_admitted_cast_is_between_compatible_types
#print axioms QCore.CompatibleFunctionCast.a_definition_with_a_parameter_is_incompatible
#print axioms QCore.CompatibleFunctionCast.a_declaration_with_a_parameter_is_refused
#print axioms QCore.CompatibleFunctionCast.a_cast_adds_no_candidate
#print axioms QCore.CompatibleFunctionCast.a_refused_cast_stays_open
#print axioms QCore.CompatibleFunctionCast.a_refused_cast_is_unknown
#print axioms QCore.CompatibleFunctionCast.the_pthread_once_shape_resolves
#print axioms QCore.Vectors.CompatibleFunctionCastVectors.cast_admission_vectors_hold
#print axioms QCore.Vectors.CompatibleFunctionCastVectors.cast_admission_vectors_count

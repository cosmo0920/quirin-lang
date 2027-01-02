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

import QCore.OutParameterEnumResultClasses

/-! Audited Lean companion to card `OUT-PARAMETER-ENUM-RESULT-CLASSES` (gateway rule 11r(4)).

Proves the fail-closed admission boundary of rule 11r(4):
- Only plain `int` return types with plain `i32` literal returns (at least two
  distinct non-uniform classes) are admitted for exit-specific relational
  out-parameter summaries.
- Enumeration return types (`enum tag` and typedef enums), `unsigned int`,
  pointer return types, enumerator identifier returns, local variable returns,
  void returns, out-of-range literals, single-class bodies, and uniform classes
  are all refused fail-closed, keeping callers at `Unknown` (never `Safe`).
-/

#print axioms QCore.OutParameterEnumResultClasses.non_int_return_type_refused
#print axioms QCore.OutParameterEnumResultClasses.enum_tagged_return_refused
#print axioms QCore.OutParameterEnumResultClasses.enum_typedef_return_refused
#print axioms QCore.OutParameterEnumResultClasses.unsigned_int_return_refused
#print axioms QCore.OutParameterEnumResultClasses.pointer_return_refused
#print axioms QCore.OutParameterEnumResultClasses.enumerator_return_refused_even_for_int
#print axioms QCore.OutParameterEnumResultClasses.local_var_return_refused_even_for_int
#print axioms QCore.OutParameterEnumResultClasses.void_return_refused_even_for_int
#print axioms QCore.OutParameterEnumResultClasses.out_of_range_literal_refused
#print axioms QCore.OutParameterEnumResultClasses.single_literal_return_refused
#print axioms QCore.OutParameterEnumResultClasses.uniform_classes_refused
#print axioms QCore.OutParameterEnumResultClasses.refused_never_certifies_caller_safe
#print axioms QCore.OutParameterEnumResultClasses.enum_callee_caller_never_safe
#print axioms QCore.OutParameterEnumResultClasses.enum_typedef_callee_caller_never_safe
#print axioms QCore.OutParameterEnumResultClasses.enumerator_return_caller_never_safe
#print axioms QCore.OutParameterEnumResultClasses.int_two_distinct_literals_admitted
#print axioms QCore.OutParameterEnumResultClasses.admitted_discharging_caller_certifies_safe
#print axioms QCore.OutParameterEnumResultClasses.admitted_violating_caller_is_provisional_unsafe
#print axioms QCore.OutParameterEnumResultClasses.admitted_implies_int_and_no_enumerator_or_var_returns

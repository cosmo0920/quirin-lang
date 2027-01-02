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

import QCore.ConstantDoWhileZeroSpellings

/-! Card `CONSTANT-DO-WHILE-ZERO-SPELLINGS`: canonical C11 integer and character
literal zero spellings (and balanced parenthesized forms) for `do … while (<zero>)`.

Audits `QCore.ConstantDoWhileZeroSpellings` for zero `sorry` and zero project axioms.
-/

#print axioms QCore.ConstantDoWhileZeroSpellings.isLiteralZeroSpelling_sound
#print axioms QCore.ConstantDoWhileZeroSpellings.conditionIsLiteralZero_sound
#print axioms QCore.ConstantDoWhileZeroSpellings.admitted_condition_is_single_iteration
#print axioms QCore.ConstantDoWhileZeroSpellings.conservativity_widened
#print axioms QCore.ConstantDoWhileZeroSpellings.exit_edge_never_removed_widened
#print axioms QCore.ConstantDoWhileZeroSpellings.refused_condition_keeps_back_edge
#print axioms QCore.ConstantDoWhileZeroSpellings.monotonic_over_original_zero
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_empty
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_non_singleton_after_strip
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_nonzero_int_literals
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_nonzero_char_and_string_literals
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_float_literals
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_identifiers_calls_and_expressions
#print axioms QCore.ConstantDoWhileZeroSpellings.refuses_invalid_suffixes_and_malformed_tokens
#print axioms QCore.ConstantDoWhileZeroSpellings.admits_all_canonical_zero_spellings
#print axioms QCore.ConstantDoWhileZeroSpellings.admits_parenthesized_zero_spellings

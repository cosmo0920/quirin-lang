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

import QCore.ScalarRouteZeroSpellings

/-! Card `SCALAR-ROUTE-ZERO-SPELLINGS`: audit of canonical C11 integer and
character literal zero spellings on the scalar value route.

Verifies zero `sorry` and zero project axioms across:
- Soundness (`isC11ZeroLiteral_sound`): every admitted spelling parses to a
  C11 §6.4.4.1 / §6.4.4.4 zero constant with exact integer value `0`.
- Monotonicity (`legacy_implies_extended`): every pre-card `is_null_constant`
  spelling (`NULL`, `nullptr`, `0`, `(void *)0`) stays admitted.
- Canonical completeness (`canonical_integer_zeros_admitted`,
  `canonical_char_zeros_admitted`, `void_ptr_cast_zeros_admitted`).
- Fail-closed negative controls (`non_zero_integers_rejected`,
  `floats_rejected`, `non_zero_chars_and_strings_rejected`,
  `malformed_and_non_c11_tokens_rejected`,
  `compound_and_side_effecting_expressions_rejected`).
- Decoupling from `CONSTANT-DO-WHILE-ZERO-SPELLINGS`
  (`decoupled_from_constant_do_while`).
- Safety interaction with `SCALAR-ROUTE-EXIT-EDGE`
  (`widened_zero_spelling_never_removes_loop_exit_edge`).
-/

#print axioms QCore.ScalarRouteZeroSpellings.isC11ZeroLiteral_sound
#print axioms QCore.ScalarRouteZeroSpellings.zero_is_c11_zero_literal
#print axioms QCore.ScalarRouteZeroSpellings.legacy_implies_extended
#print axioms QCore.ScalarRouteZeroSpellings.canonical_integer_zeros_admitted
#print axioms QCore.ScalarRouteZeroSpellings.canonical_char_zeros_admitted
#print axioms QCore.ScalarRouteZeroSpellings.void_ptr_cast_zeros_admitted
#print axioms QCore.ScalarRouteZeroSpellings.non_zero_integers_rejected
#print axioms QCore.ScalarRouteZeroSpellings.floats_rejected
#print axioms QCore.ScalarRouteZeroSpellings.non_zero_chars_and_strings_rejected
#print axioms QCore.ScalarRouteZeroSpellings.malformed_and_non_c11_tokens_rejected
#print axioms QCore.ScalarRouteZeroSpellings.compound_and_side_effecting_expressions_rejected
#print axioms QCore.ScalarRouteZeroSpellings.decoupled_from_constant_do_while
#print axioms QCore.ScalarRouteZeroSpellings.widened_zero_spelling_never_removes_loop_exit_edge

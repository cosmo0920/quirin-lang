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

import QCore.BitCountPaths

/-! Audited companion to the K2-BUILTIN-BIT-COUNTS remainder (gateway rule 94). -/

#print axioms QCore.BitCountPaths.exact_is_conv
#print axioms QCore.BitCountPaths.the_reader_computes_c_s_value
#print axioms QCore.BitCountPaths.ice_vectors_hold
#print axioms QCore.BitCountPaths.a_read_constant_refutes_its_other_edge
#print axioms QCore.BitCountPaths.xor_eq_zero_iff
#print axioms QCore.BitCountPaths.an_unequal_pair_has_a_nonzero_xor
#print axioms QCore.BitCountPaths.unequal_is_the_xor_test
#print axioms QCore.BitCountPaths.an_exit_never_completes
#print axioms QCore.BitCountPaths.an_exit_skips_the_rest
#print axioms QCore.BitCountPaths.exit_vectors_hold
#print axioms QCore.BitCountPaths.the_path_tables_are_counted

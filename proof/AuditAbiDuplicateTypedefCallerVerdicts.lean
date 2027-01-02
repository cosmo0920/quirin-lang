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

import QCore.AbiDuplicateTypedefCallerVerdicts

/-!
Audit manifest for card `ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS`.

Verifies zero `sorry` and zero project axioms across:
1. Base (pre-FQ-44) withdrawal and monotonicity (no `Safe` → non-`Safe`
   regression from duplicate-typedef widening);
2. Exact caller verdict movement after glibc + Clang `va_list` agreement
   (`Unknown → Safe` for balanced callers, `Unknown → Unsafe` for leaking
   callers, `Unknown` preserved for unbalanced `va_list` protocol);
3. Fail-closed `Unknown` enforcement for disagreeing duplicate typedefs,
   unread/shape typedefs, pointer-to-`va_list`, and parameter ABI mismatches;
4. Soundness characterization of `Safe` and concrete control matrix.
-/

#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.base_always_withdraws_duplicate_typedef
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.base_caller_verdict_is_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.no_safe_regression_from_duplicate_typedef_widening
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.glibc_clang_va_list_agrees
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.balanced_caller_moves_unknown_to_safe
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.leaking_caller_moves_unknown_to_unsafe
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.unbalanced_va_protocol_stays_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.disagreeing_typedef_forces_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.unread_typedef_forces_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.shape_typedef_forces_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.pointer_to_va_list_forces_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.abi_mismatch_forces_unknown
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.safe_requires_agreed_va_list_and_balanced_custody
#print axioms QCore.AbiDuplicateTypedefCallerVerdicts.control_abi_duplicate_typedef_caller_verdicts_matrix

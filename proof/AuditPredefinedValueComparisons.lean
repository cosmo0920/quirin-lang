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

import QCore.PredefinedValueComparisons

/-! Audit for card **W47-PREDEFINED-VALUE-COMPARISONS**: integer comparisons
of recorded `-dM` predefined macro values in the directive reader.

Checks soundness of three-valued Kleene evaluation, multi-command agreement,
fail-closed behavior on missing/non-integer/function-like/disagreeing/modified
macros and unsupported operators, and concrete witnesses for
`#if __GNUC__ >= 4`, `#if __STDC_VERSION__ >= 201112L`,
`#if __SIZEOF_POINTER__ == 8U`, and Kleene short-circuiting. -/

#print axioms QCore.PredefinedValueComparisons.decideValue_agrees_with_command
#print axioms QCore.PredefinedValueComparisons.evalInt_sound
#print axioms QCore.PredefinedValueComparisons.eval_sound
#print axioms QCore.PredefinedValueComparisons.fail_closed_missing
#print axioms QCore.PredefinedValueComparisons.fail_closed_non_int
#print axioms QCore.PredefinedValueComparisons.fail_closed_func_like
#print axioms QCore.PredefinedValueComparisons.fail_closed_disagreeing
#print axioms QCore.PredefinedValueComparisons.fail_closed_file_modified
#print axioms QCore.PredefinedValueComparisons.fail_closed_unsupported
#print axioms QCore.PredefinedValueComparisons.fail_closed_cmp_missing
#print axioms QCore.PredefinedValueComparisons.witness_gnuc_ge_4
#print axioms QCore.PredefinedValueComparisons.witness_stdc_version_ge_201112L
#print axioms QCore.PredefinedValueComparisons.witness_sizeof_pointer_eq_8
#print axioms QCore.PredefinedValueComparisons.witness_kleene_false_and_undecided
#print axioms QCore.PredefinedValueComparisons.witness_kleene_true_or_undecided
#print axioms QCore.PredefinedValueComparisons.witness_kleene_true_and_undecided

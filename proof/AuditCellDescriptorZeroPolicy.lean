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

import QCore.CellDescriptorZeroPolicy

/-! Audited companion to CELL-RESULT-SET-DESCRIPTOR-ZERO-POLICY:
for integer descriptors in POSIX's `[0, MAX]` live set (including descriptor `0`,
stdin) with `< 0` / `-1` as the absent/error sentinel, `if (fd > 0)` leaves
`fd == 0` unhandled/leaked on the false branch and never certifies `Safe`,
untested `close_fd(fd)` stays non-`Safe`, double-closing is `Unsafe`, and
`if (fd >= 0) { close_fd(fd); }` / `if (fd < 0) return; close_fd(fd);` certify
`Safe` and soundly close every live descriptor including `0`. -/

-- Validity-fact soundness over the POSIX `{-1} ∪ [0, MAX]` creator domain.
#print axioms QCore.CellDescriptorZeroPolicy.facts_true_sound
#print axioms QCore.CellDescriptorZeroPolicy.facts_false_sound

-- Descriptor 0 boundary witnesses.
#print axioms QCore.CellDescriptorZeroPolicy.gt_zero_false_edge_is_unrefined
#print axioms QCore.CellDescriptorZeroPolicy.le_zero_true_edge_is_unrefined
#print axioms QCore.CellDescriptorZeroPolicy.eq_ne_zero_refine_nothing
#print axioms QCore.CellDescriptorZeroPolicy.exact_guards_decide_both_edges

-- Negative fail-closed controls.
#print axioms QCore.CellDescriptorZeroPolicy.gt_zero_guarded_close_never_safe
#print axioms QCore.CellDescriptorZeroPolicy.le_zero_early_return_never_safe
#print axioms QCore.CellDescriptorZeroPolicy.eq_ne_zero_never_safe
#print axioms QCore.CellDescriptorZeroPolicy.untested_close_never_safe
#print axioms QCore.CellDescriptorZeroPolicy.double_close_is_unsafe

-- Positive controls.
#print axioms QCore.CellDescriptorZeroPolicy.ge_zero_guarded_close_is_safe
#print axioms QCore.CellDescriptorZeroPolicy.lt_zero_early_return_close_is_safe
#print axioms QCore.CellDescriptorZeroPolicy.equivalent_exact_guards_are_safe

-- End-to-end concrete execution soundness and cell protocol bridge.
#print axioms QCore.CellDescriptorZeroPolicy.safe_guarded_close_is_sound
#print axioms QCore.CellDescriptorZeroPolicy.gt_zero_fails_to_close_descriptor_zero
#print axioms QCore.CellDescriptorZeroPolicy.cell_protocol_posix_zero_policy_contrast

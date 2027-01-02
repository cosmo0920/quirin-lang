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

import QCore.W45FbBacklogMapArms

/-! Audited companion to `W45-FB-BACKLOG-MAP-ARMS`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbBacklogMapArms.joinStatus_safe_left
#print axioms QCore.W45FbBacklogMapArms.joinStatus_safe_right
#print axioms QCore.W45FbBacklogMapArms.joinStatus_unknown_never_safe
#print axioms QCore.W45FbBacklogMapArms.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45FbBacklogMapArms.joinStatus_unsafe_absorbs_left

-- Three-disposition single-mode unfaithfulness.
#print axioms QCore.W45FbBacklogMapArms.no_v1_single_mode_faithful_to_map_arms

-- C04.13 return-type admission and pointer-result refusal.
#print axioms QCore.W45FbBacklogMapArms.c04_13_refuses_pointer_return
#print axioms QCore.W45FbBacklogMapArms.c04_13_refuses_owned_result
#print axioms QCore.W45FbBacklogMapArms.c04_13_admits_signed_int_return_none

-- Indistinguishable NULL failure arms refuse OB-4 / OB-5.
#print axioms QCore.W45FbBacklogMapArms.nonnull_return_arm_agrees
#print axioms QCore.W45FbBacklogMapArms.null_return_arms_disagree
#print axioms QCore.W45FbBacklogMapArms.indistinguishable_null_arms_keep_ob5_unknown
#print axioms QCore.W45FbBacklogMapArms.undeclared_map_caller_stays_unknown

-- Signed integer exit-class separation and positive controls.
#print axioms QCore.W45FbBacklogMapArms.separatedIntClasses_total
#print axioms QCore.W45FbBacklogMapArms.separatedIntClasses_disjoint
#print axioms QCore.W45FbBacklogMapArms.separatedIntClasses_select_each
#print axioms QCore.W45FbBacklogMapArms.separatedIntClasses_untested_refuses
#print axioms QCore.W45FbBacklogMapArms.separatedIntClasses_coarse_negative_test_refuses
#print axioms QCore.W45FbBacklogMapArms.positive_control_open_on_failure_close_is_safe
#print axioms QCore.W45FbBacklogMapArms.positive_control_closed_on_failure_verdicts
#print axioms QCore.W45FbBacklogMapArms.positive_control_three_class_separated_arms

-- Concrete conformance witness.
#print axioms QCore.W45FbBacklogMapArms.concrete_w45_fb_backlog_map_arms_witness

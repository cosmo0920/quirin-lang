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

import QCore.Ct24RefusalCompleteness

-- Card `PR-BOUNDARY`: audit of CT24 composed-epoch refusal completeness
-- (split invariance, non-existence of any admissible epoch-lowered/emitted
-- counterpart, and well-accountedness of CT24's own epoch plan).

#print axioms QCore.Ct24RefusalCompleteness.replayComposedFrom_eq_map
#print axioms QCore.Ct24RefusalCompleteness.split_invariance_refusal
#print axioms QCore.Ct24RefusalCompleteness.split_invariance_admission
#print axioms QCore.Ct24RefusalCompleteness.ct24_with_any_suffix_refuses
#print axioms QCore.Ct24RefusalCompleteness.ct24_has_no_admissible_composed_counterpart
#print axioms QCore.Ct24RefusalCompleteness.ct24_full_ok_arm_with_later_join_still_refuses
#print axioms QCore.Ct24RefusalCompleteness.ct24_epoch_plan_is_well_accounted
#print axioms QCore.Ct24RefusalCompleteness.ct24_after_join_admits_composed_with_same_epoch
#print axioms QCore.Ct24RefusalCompleteness.ct24_independent_owner_admits_composed_with_same_epoch

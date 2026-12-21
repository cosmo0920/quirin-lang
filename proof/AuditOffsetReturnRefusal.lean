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
import QCore.OffsetReturnRefusal

/-! Audited companion to rule 124's offset-return refusal (da68f6e89, narrowed by fix-main-tests-3). -/

#print axioms QCore.OffsetReturnRefusal.refuses_iff_a_live_base
#print axioms QCore.OffsetReturnRefusal.no_live_base_keeps_the_noop
#print axioms QCore.OffsetReturnRefusal.the_rule_never_discharges
#print axioms QCore.OffsetReturnRefusal.a_live_base_is_withdrawn_not_accused
#print axioms QCore.OffsetReturnRefusal.the_old_exit_accused_the_live_base
#print axioms QCore.OffsetReturnRefusal.the_pinned_rows

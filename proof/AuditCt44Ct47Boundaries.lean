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

import QCore.Ct44Ct47Boundaries

-- Card `PR-TASK`: CT44 second-disjunct / frame-exit refusals and CT44/CT47
-- measured language boundaries.
#print axioms QCore.Ct44Ct47Boundaries.outstanding_share_refuses_exclusive_move
#print axioms QCore.Ct44Ct47Boundaries.ct44_move_before_join_is_refused
#print axioms QCore.Ct44Ct47Boundaries.ct44_move_after_join_is_admitted
#print axioms QCore.Ct44Ct47Boundaries.ct44_frame_exit_with_lent_buffer_is_cleanup_preempted
#print axioms QCore.Ct44Ct47Boundaries.ct44_frame_exit_after_join_is_admitted
#print axioms QCore.Ct44Ct47Boundaries.no_duplicated_kind_is_shareable
#print axioms QCore.Ct44Ct47Boundaries.only_owned_buffer_protected_resource_and_stack_local_are_shareable
#print axioms QCore.Ct44Ct47Boundaries.declared_pointer_tag_is_unmodeled
#print axioms QCore.Ct44Ct47Boundaries.declared_pointer_is_refused_for_every_mode_and_parameter
#print axioms QCore.Ct44Ct47Boundaries.no_kind_is_both_duplicated_and_resource_bearing
#print axioms QCore.Ct44Ct47Boundaries.ct47_write_capture_of_owned_buffer_is_refused_by_name

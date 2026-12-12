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

import QCore.StackCapture

-- Card `PR2-LANG`: stack-capturable locals (CT44) and raw pointers (CT47).
#print axioms QCore.StackCapture.initialState_safe
#print axioms QCore.StackCapture.stepStack_preserves_safe
#print axioms QCore.StackCapture.replayStack_preserves_safe
#print axioms QCore.StackCapture.admitted_stack_capture_never_accesses_after_frame_exit
#print axioms QCore.StackCapture.frame_exit_before_join_is_refused
#print axioms QCore.StackCapture.environment_move_before_join_is_refused
#print axioms QCore.StackCapture.explicit_drop_before_join_is_refused
#print axioms QCore.StackCapture.ct44_stack_capture_frame_exit_is_refused
#print axioms QCore.StackCapture.ct44_stack_capture_move_before_join_is_refused
#print axioms QCore.StackCapture.ct44_stack_capture_drop_before_join_is_refused
#print axioms QCore.StackCapture.join_before_frame_exit_is_admitted
#print axioms QCore.StackCapture.move_after_join_is_admitted
#print axioms QCore.StackCapture.ct47_raw_pointer_copy_capture_is_refused_by_name
#print axioms QCore.StackCapture.ct47_raw_pointer_every_mode_refused
#print axioms QCore.StackCapture.ct44_refusal_digest
#print axioms QCore.StackCapture.ct47_refusal_digest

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

import QCore.FrameInteriorCustody

#print axioms QCore.FrameInteriorCustody.write_idempotent
#print axioms QCore.FrameInteriorCustody.write_repeat_sound
#print axioms QCore.FrameInteriorCustody.live_exit_is_leak
#print axioms QCore.FrameInteriorCustody.release_after_move_is_fault
#print axioms QCore.FrameInteriorCustody.write_after_move_is_fault
#print axioms QCore.FrameInteriorCustody.move_after_move_is_fault
#print axioms QCore.FrameInteriorCustody.init_write_move_exit_safe
#print axioms QCore.FrameInteriorCustody.init_write_release_exit_safe
#print axioms QCore.FrameInteriorCustody.join_comm
#print axioms QCore.FrameInteriorCustody.join_idem
#print axioms QCore.FrameInteriorCustody.join_preserves_unsafe_left

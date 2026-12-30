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

import QCore.ScalarFlagCorrelation

/-! Card **SCALAR-FLAG-ACQUIRE-BEFORE-FLAG-WRITE**: post-acquisition
non-zero scalar-flag correlation.

Audits soundness of join, acquire, release, post-acquire non-zero flag write,
flag invalidation, and zero-edge refinement; monotonicity of the abstract
domain operations; and the pinned positive and negative scenarios. -/

-- Soundness of every domain operation.
#print axioms QCore.ScalarFlagCorrelation.join_sound_left
#print axioms QCore.ScalarFlagCorrelation.join_sound_right
#print axioms QCore.ScalarFlagCorrelation.acquire_sound
#print axioms QCore.ScalarFlagCorrelation.release_sound
#print axioms QCore.ScalarFlagCorrelation.writeNonzero_sound
#print axioms QCore.ScalarFlagCorrelation.invalidate_sound
#print axioms QCore.ScalarFlagCorrelation.refineFlagZero_sound

-- Monotonicity and join upper bounds.
#print axioms QCore.ScalarFlagCorrelation.le_join_left
#print axioms QCore.ScalarFlagCorrelation.le_join_right
#print axioms QCore.ScalarFlagCorrelation.writeNonzero_mono
#print axioms QCore.ScalarFlagCorrelation.invalidate_mono
#print axioms QCore.ScalarFlagCorrelation.refineFlagZero_mono

-- Pinned positive and negative scenarios.
#print axioms QCore.ScalarFlagCorrelation.post_acquire_write_clears_zero_branch
#print axioms QCore.ScalarFlagCorrelation.conditional_write_keeps_live_on_zero_branch
#print axioms QCore.ScalarFlagCorrelation.reset_after_write_keeps_live_on_zero_branch
#print axioms QCore.ScalarFlagCorrelation.conditional_reset_keeps_live_on_zero_branch

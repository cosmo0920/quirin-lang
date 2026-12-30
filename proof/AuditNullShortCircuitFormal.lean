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

import QCore.NullShortCircuitFormal

/-! Audited companion to OTEL-NULL-SHORT-CIRCUIT-FORMAL. -/

#print axioms QCore.NullShortCircuitFormal.empty_sound
#print axioms QCore.NullShortCircuitFormal.set_sound
#print axioms QCore.NullShortCircuitFormal.forget_sound
#print axioms QCore.NullShortCircuitFormal.join_sound_left
#print axioms QCore.NullShortCircuitFormal.join_sound_right
#print axioms QCore.NullShortCircuitFormal.constInt_sound
#print axioms QCore.NullShortCircuitFormal.decideBool_sound
#print axioms QCore.NullShortCircuitFormal.shortCircuitContinues_sound
#print axioms QCore.NullShortCircuitFormal.peeled_loop_infers_formal
#print axioms QCore.NullShortCircuitFormal.non_matching_and_does_not_continue
#print axioms QCore.NullShortCircuitFormal.true_or_does_not_continue
#print axioms QCore.NullShortCircuitFormal.unknown_lhs_does_not_continue
#print axioms QCore.NullShortCircuitFormal.conditional_assign_loses_const
#print axioms QCore.NullShortCircuitFormal.vectors_hold

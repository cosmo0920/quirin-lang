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

import QCore.NullCountGuard

/-! Audited companion to NULL-COUNT-GUARD (gateway rule 105). -/

#print axioms QCore.NullCountGuard.entails_sound
#print axioms QCore.NullCountGuard.join_sound_left
#print axioms QCore.NullCountGuard.join_sound_right
#print axioms QCore.NullCountGuard.derive_sound
#print axioms QCore.NullCountGuard.forget_sound
#print axioms QCore.NullCountGuard.unsigned_bound_positive
#print axioms QCore.NullCountGuard.signed_bound_not_positive
#print axioms QCore.NullCountGuard.at_most_not_positive
#print axioms QCore.NullCountGuard.vectors_hold
#print axioms QCore.NullCountGuard.rules_disjoint
#print axioms QCore.NullCountGuard.rule_93_first
#print axioms QCore.NullCountGuard.overlap_vectors_hold

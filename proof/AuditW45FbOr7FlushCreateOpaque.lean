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

import QCore.W45FbOr7FlushCreateOpaque

/-! Audited companion to `W45-FB-OR7-FLUSH-CREATE-OPAQUE`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbOr7FlushCreateOpaque.joinStatus_safe_left
#print axioms QCore.W45FbOr7FlushCreateOpaque.joinStatus_safe_right
#print axioms QCore.W45FbOr7FlushCreateOpaque.joinStatus_unknown_never_safe
#print axioms QCore.W45FbOr7FlushCreateOpaque.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45FbOr7FlushCreateOpaque.joinStatus_unsafe_absorbs_left

-- Header-inline neutrality derivation.
#print axioms QCore.W45FbOr7FlushCreateOpaque.combineDerived_opaque_left
#print axioms QCore.W45FbOr7FlushCreateOpaque.combineDerived_opaque_right
#print axioms QCore.W45FbOr7FlushCreateOpaque.reachesUncontracted_derives_opaque
#print axioms QCore.W45FbOr7FlushCreateOpaque.inline_wrapper_preserves_derived_effect
#print axioms QCore.W45FbOr7FlushCreateOpaque.allNeutralCallees_derives_neutral

-- OR-7 clause verdicts: opaque vs neutral callee, and threaded-arm refutation.
#print axioms QCore.W45FbOr7FlushCreateOpaque.opaque_flush_create_makes_nonthreaded_fail_delta_none
#print axioms QCore.W45FbOr7FlushCreateOpaque.opaque_flush_create_minus1_never_held
#print axioms QCore.W45FbOr7FlushCreateOpaque.opaque_flush_create_nonthreaded_is_undecided
#print axioms QCore.W45FbOr7FlushCreateOpaque.opaque_flush_create_threaded_arm_still_refutes_zero
#print axioms QCore.W45FbOr7FlushCreateOpaque.neutral_flush_create_restores_decidability_safe
#print axioms QCore.W45FbOr7FlushCreateOpaque.neutral_flush_create_restores_minus1_while_threaded_refutes_zero
#print axioms QCore.W45FbOr7FlushCreateOpaque.rollbacks_owe_no_release_check

-- Concrete conformance witness.
#print axioms QCore.W45FbOr7FlushCreateOpaque.concrete_w45_fb_or7_flush_create_opaque_witness

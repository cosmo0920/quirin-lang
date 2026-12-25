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

import QCore.IntrusiveListHeadInit
import QCore.Vectors.IntrusiveListHeadInitVectors

-- Card U10 (`INTRUSIVE-LIST-HEAD-INIT`): `mk_list_init(&obj->head)`.

-- Decision-table soundness
#print axioms QCore.IntrusiveListHeadInit.local_head_admits_safe
#print axioms QCore.IntrusiveListHeadInit.live_uninit_admits_safe
#print axioms QCore.IntrusiveListHeadInit.live_empty_admits_safe
#print axioms QCore.IntrusiveListHeadInit.live_nonempty_refuses_unsafe_orphan_leak
#print axioms QCore.IntrusiveListHeadInit.released_obj_refuses_unsafe_use_after_release
#print axioms QCore.IntrusiveListHeadInit.unknown_obj_refuses_fail_closed
#print axioms QCore.IntrusiveListHeadInit.live_unknown_head_refuses_fail_closed
#print axioms QCore.IntrusiveListHeadInit.arbitrary_ptr_refuses_fail_closed
#print axioms QCore.IntrusiveListHeadInit.fail_closed_targets_never_safe
#print axioms QCore.IntrusiveListHeadInit.admit_iff_safe_target

-- Zero custody transfer (heap ledger invariance) and postcondition
#print axioms QCore.IntrusiveListHeadInit.apply_preserves_ledger
#print axioms QCore.IntrusiveListHeadInit.run_preserves_ledger
#print axioms QCore.IntrusiveListHeadInit.admitted_init_establishes_empty_head
#print axioms QCore.IntrusiveListHeadInit.admitted_init_from_clean_state_is_safe
#print axioms QCore.IntrusiveListHeadInit.idempotent_reinit_of_empty_head

-- Monotonicity of refusal and safety violation
#print axioms QCore.IntrusiveListHeadInit.apply_preserves_refused
#print axioms QCore.IntrusiveListHeadInit.run_preserves_refused
#print axioms QCore.IntrusiveListHeadInit.apply_preserves_violated
#print axioms QCore.IntrusiveListHeadInit.run_preserves_violated
#print axioms QCore.IntrusiveListHeadInit.refused_never_safe
#print axioms QCore.IntrusiveListHeadInit.violated_is_unsafe
#print axioms QCore.IntrusiveListHeadInit.unknown_target_never_safe_under_continuation
#print axioms QCore.IntrusiveListHeadInit.unsafe_target_stays_unsafe_under_continuation

-- Exhaustive decision table, and the generated vectors Rust reads
#print axioms QCore.IntrusiveListHeadInit.all_targets_complete
#print axioms QCore.IntrusiveListHeadInit.decision_vectors_cover_all_targets
#print axioms QCore.IntrusiveListHeadInit.decision_vectors_hold
#print axioms QCore.Vectors.IntrusiveListHeadInitVectors.decision_vectors_hold
#print axioms QCore.Vectors.IntrusiveListHeadInitVectors.verdict_vectors_hold

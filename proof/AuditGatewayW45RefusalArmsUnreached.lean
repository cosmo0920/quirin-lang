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

import QCore.GatewayW45RefusalArmsUnreached

/-! Audited companion to card `GATEWAY-W45-REFUSAL-ARMS-UNREACHED`. -/

#print axioms QCore.GatewayW45RefusalArmsUnreached.Verdict.join_comm
#print axioms QCore.GatewayW45RefusalArmsUnreached.Verdict.join_assoc
#print axioms QCore.GatewayW45RefusalArmsUnreached.Verdict.join_non_safe_left
#print axioms QCore.GatewayW45RefusalArmsUnreached.Verdict.join_non_safe_right
#print axioms QCore.GatewayW45RefusalArmsUnreached.counted_user_refusal_never_held
#print axioms QCore.GatewayW45RefusalArmsUnreached.counted_user_refusal_never_safe
#print axioms QCore.GatewayW45RefusalArmsUnreached.uncovered_exit_distinguishes_nonzero_and_undecided
#print axioms QCore.GatewayW45RefusalArmsUnreached.borrowed_identity_guards_reject_container_effects
#print axioms QCore.GatewayW45RefusalArmsUnreached.container_publication_refusal_never_safe
#print axioms QCore.GatewayW45RefusalArmsUnreached.projection_cannot_name_withdraws_all_tracked
#print axioms QCore.GatewayW45RefusalArmsUnreached.local_container_refusal_is_not_nullability
#print axioms QCore.GatewayW45RefusalArmsUnreached.checked_spec_unreadable_texts_fails_closed
#print axioms QCore.GatewayW45RefusalArmsUnreached.checked_spec_unreadable_premises_fails_closed
#print axioms QCore.GatewayW45RefusalArmsUnreached.gateway_w45_refusal_arms_fail_closed_complete

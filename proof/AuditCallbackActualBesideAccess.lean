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

import QCore.CallbackActualBesideAccess
#print axioms QCore.CallbackActualBesideAccess.admits_function_pointer_member_iff
#print axioms QCore.CallbackActualBesideAccess.uncontracted_callee_never_admitted
#print axioms QCore.CallbackActualBesideAccess.withheld_callee_never_admitted
#print axioms QCore.CallbackActualBesideAccess.custody_position_never_admitted
#print axioms QCore.CallbackActualBesideAccess.variadic_tail_never_admitted
#print axioms QCore.CallbackActualBesideAccess.tracked_pointer_local_never_admitted
#print axioms QCore.CallbackActualBesideAccess.qualified_function_pointer_never_admitted
#print axioms QCore.CallbackActualBesideAccess.depth_exceeded_never_admitted
#print axioms QCore.CallbackActualBesideAccess.unchecked_memory_actuals_never_admitted
#print axioms QCore.CallbackActualBesideAccess.released_root_fails_obligation
#print axioms QCore.CallbackActualBesideAccess.nullable_root_fails_obligation
#print axioms QCore.CallbackActualBesideAccess.unguarded_link_fails_obligation
#print axioms QCore.CallbackActualBesideAccess.released_link_fails_obligation
#print axioms QCore.CallbackActualBesideAccess.live_nonnull_chain_satisfies_obligation
#print axioms QCore.CallbackActualBesideAccess.callback_read_preserves_custody_state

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

import QCore.ChainCallActuals
#print axioms QCore.ChainCallActuals.admits_chain_call_actual_iff
#print axioms QCore.ChainCallActuals.admits_chain_scalar_destination_iff
#print axioms QCore.ChainCallActuals.uncontracted_callee_never_admitted
#print axioms QCore.ChainCallActuals.withheld_callee_never_admitted
#print axioms QCore.ChainCallActuals.custody_position_never_admitted
#print axioms QCore.ChainCallActuals.variadic_tail_never_admitted
#print axioms QCore.ChainCallActuals.union_link_never_admitted
#print axioms QCore.ChainCallActuals.volatile_link_never_admitted
#print axioms QCore.ChainCallActuals.incomplete_record_link_never_admitted
#print axioms QCore.ChainCallActuals.depth_exceeded_never_admitted
#print axioms QCore.ChainCallActuals.pointer_member_address_never_admitted
#print axioms QCore.ChainCallActuals.non_none_return_destination_never_admitted
#print axioms QCore.ChainCallActuals.pointer_destination_never_admitted
#print axioms QCore.ChainCallActuals.released_root_fails_obligation
#print axioms QCore.ChainCallActuals.nullable_root_fails_obligation
#print axioms QCore.ChainCallActuals.unguarded_link_fails_obligation
#print axioms QCore.ChainCallActuals.released_link_fails_obligation
#print axioms QCore.ChainCallActuals.live_nonnull_chain_satisfies_obligation
#print axioms QCore.ChainCallActuals.chain_call_read_preserves_custody_state

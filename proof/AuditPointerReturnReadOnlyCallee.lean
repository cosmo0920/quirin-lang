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

import QCore.PointerReturnReadOnlyCallee

#print axioms QCore.PointerReturnReadOnlyCallee.certified_callee_preserves_custody
#print axioms QCore.PointerReturnReadOnlyCallee.borrowed_contract_without_body_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.borrowed_contract_flag_irrelevant
#print axioms QCore.PointerReturnReadOnlyCallee.write_in_body_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.call_in_body_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.address_in_body_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.release_in_body_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.non_scalar_return_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.certified_call_preserves_pointer_return_root
#print axioms QCore.PointerReturnReadOnlyCallee.uncertified_call_refuses_pointer_return_root
#print axioms QCore.PointerReturnReadOnlyCallee.caller_write_still_refuses
#print axioms QCore.PointerReturnReadOnlyCallee.certified_call_preserves_member_pointer_return
#print axioms QCore.PointerReturnReadOnlyCallee.impure_member_chain_refuses

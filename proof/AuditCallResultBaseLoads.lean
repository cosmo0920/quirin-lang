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

import QCore.CallResultBaseLoads

/-! Audited companion to K5-CALL-RESULT-BASE-LOADS (gateway rule 77). -/

#print axioms QCore.CallResultBaseLoads.call_result_root_vectors_hold
#print axioms QCore.CallResultBaseLoads.owned_or_other_call_result_refused
#print axioms QCore.CallResultBaseLoads.derived_released_base_refused
#print axioms QCore.CallResultBaseLoads.rebound_local_refused
#print axioms QCore.CallResultBaseLoads.non_borrowed_param_refused
#print axioms QCore.CallResultBaseLoads.disallowed_use_refused
#print axioms QCore.CallResultBaseLoads.released_local_refused
#print axioms QCore.CallResultBaseLoads.admitted_call_result_root_characterization
#print axioms QCore.CallResultBaseLoads.bare_call_root_copy_withheld
#print axioms QCore.CallResultBaseLoads.load_from_admitted_call_root_is_admissible
#print axioms QCore.CallResultBaseLoads.nested_load_from_admitted_call_root_is_admissible
#print axioms QCore.CallResultBaseLoads.evalCP_untracked
#print axioms QCore.CallResultBaseLoads.an_admitted_cp_write_keeps_every_local_untracked
#print axioms QCore.CallResultBaseLoads.every_call_result_loaded_local_holds_an_untracked_value
#print axioms QCore.CallResultBaseLoads.call_result_loaded_local_cannot_leak_or_double_release

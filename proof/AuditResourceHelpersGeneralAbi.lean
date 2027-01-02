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

import QCore.ResourceHelpersGeneralAbi

/-! Audited companion to RESOURCE-HELPERS-GENERAL-ABI: soundness of the closed
resource-call ABI admission boundary in `qcore_core::resource_calls`. Admitted
parameter, argument, result, alias, and entry forms preserve ownership and
borrow invariants; out-of-profile ABI forms (unit parameters, borrowed returns,
relending/subborrowing, stale arguments, incompatible aliases, uncalled or
separately compiled boundaries, cycles, and depth overflows) fail closed. -/

#print axioms QCore.ResourceHelpersGeneralAbi.unit_param_refused
#print axioms QCore.ResourceHelpersGeneralAbi.read_borrow_return_refused
#print axioms QCore.ResourceHelpersGeneralAbi.write_borrow_return_refused
#print axioms QCore.ResourceHelpersGeneralAbi.entry_must_be_nullary_unit
#print axioms QCore.ResourceHelpersGeneralAbi.admitted_helper_has_no_unit_param
#print axioms QCore.ResourceHelpersGeneralAbi.admitted_helper_has_no_borrowed_return
#print axioms QCore.ResourceHelpersGeneralAbi.arg_match_implies_param_admitted
#print axioms QCore.ResourceHelpersGeneralAbi.move_consumes_owned_binding
#print axioms QCore.ResourceHelpersGeneralAbi.borrow_and_lend_preserve_owned_binding
#print axioms QCore.ResourceHelpersGeneralAbi.relend_and_subborrow_refused
#print axioms QCore.ResourceHelpersGeneralAbi.stale_binding_refused_at_call_abi
#print axioms QCore.ResourceHelpersGeneralAbi.shared_read_aliasing_admitted
#print axioms QCore.ResourceHelpersGeneralAbi.move_or_write_aliasing_refused
#print axioms QCore.ResourceHelpersGeneralAbi.admitted_repeated_call_args_are_read_borrows
#print axioms QCore.ResourceHelpersGeneralAbi.borrowed_signature_has_no_valid_return
#print axioms QCore.ResourceHelpersGeneralAbi.unit_call_rejects_binding
#print axioms QCore.ResourceHelpersGeneralAbi.value_call_requires_binding
#print axioms QCore.ResourceHelpersGeneralAbi.leaked_owner_refused_at_exit
#print axioms QCore.ResourceHelpersGeneralAbi.out_of_profile_abi_fails_closed
#print axioms QCore.ResourceHelpersGeneralAbi.admitted_abi_preserves_invariants

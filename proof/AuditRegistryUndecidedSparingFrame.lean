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

import QCore.RegistryUndecidedSparingFrame

/-! Audited companion to `REGISTRY-UNDECIDED-CALL-POISONS-EVERY-BINDING`
    (`QCore.RegistryUndecidedSparingFrame`). -/

#print axioms QCore.RegistryUndecidedSparingFrame.unbounded_call_always_poisons
#print axioms QCore.RegistryUndecidedSparingFrame.unprotected_binding_always_poisons
#print axioms QCore.RegistryUndecidedSparingFrame.mentioned_in_call_always_poisons
#print axioms QCore.RegistryUndecidedSparingFrame.dest_or_root_always_poisons
#print axioms QCore.RegistryUndecidedSparingFrame.address_taken_local_never_spared
#print axioms QCore.RegistryUndecidedSparingFrame.call_spared_iff
#print axioms QCore.RegistryUndecidedSparingFrame.unrelated_protected_local_spared
#print axioms QCore.RegistryUndecidedSparingFrame.call_poisons_refines_rule_10a
#print axioms QCore.RegistryUndecidedSparingFrame.refused_call_never_safe
#print axioms QCore.RegistryUndecidedSparingFrame.refusal_diagnostic_preserved

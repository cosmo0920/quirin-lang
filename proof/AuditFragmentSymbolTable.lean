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

import QCore.FragmentSymbolTable

/-! Audited companion to `QCore.FragmentSymbolTable`: symbol resolution, target
unification and opt-in non-interference. No shared vector or test ties this
model to the Rust symbol table of `fragment_symbols.rs`. -/

#print axioms QCore.FragmentSymbolTable.internal_never_resolves_cross_unit
#print axioms QCore.FragmentSymbolTable.weak_never_resolves_cross_unit
#print axioms QCore.FragmentSymbolTable.common_never_resolves_cross_unit
#print axioms QCore.FragmentSymbolTable.undefined_never_resolves_cross_unit
#print axioms QCore.FragmentSymbolTable.kind_mismatch_never_resolves
#print axioms QCore.FragmentSymbolTable.name_mismatch_never_resolves
#print axioms QCore.FragmentSymbolTable.resolves_implies_external_defined
#print axioms QCore.FragmentSymbolTable.unifyTargets_nil_none
#print axioms QCore.FragmentSymbolTable.unifyTargets_sound
#print axioms QCore.FragmentSymbolTable.unifyTargets_missing_none
#print axioms QCore.FragmentSymbolTable.unifyTargets_mismatch_none
#print axioms QCore.FragmentSymbolTable.cli_opt_in_disabled_eq_baseline
#print axioms QCore.FragmentSymbolTable.list_undefined_never_changes_verdict

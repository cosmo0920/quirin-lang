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

import QCore.DlsymSymbolLifetime

/-! Audited companion to CG25-DLSYM-SYMBOL-LIFETIME. -/
#print axioms QCore.DlsymSymbolLifetime.dlopen_acquires_live_handle
#print axioms QCore.DlsymSymbolLifetime.dlopen_handle_is_pointer_kind
#print axioms QCore.DlsymSymbolLifetime.dlsym_binds_no_identity
#print axioms QCore.DlsymSymbolLifetime.dlsym_preserves_handle_binding
#print axioms QCore.DlsymSymbolLifetime.safety_issue_classifies_defect
#print axioms QCore.DlsymSymbolLifetime.unknown_never_classifies_safe
#print axioms QCore.DlsymSymbolLifetime.dlsym_after_dlclose_accuses_useAfterClose
#print axioms QCore.DlsymSymbolLifetime.free_on_dlopen_handle_accuses_kindMismatchedRelease
#print axioms QCore.DlsymSymbolLifetime.missing_dlclose_accuses_leak
#print axioms QCore.DlsymSymbolLifetime.free_on_dlsym_return_refuses_fail_closed
#print axioms QCore.DlsymSymbolLifetime.dlclose_does_not_track_dlsym_symbol
#print axioms QCore.DlsymSymbolLifetime.use_of_dlsym_symbol_after_dlclose_is_outside_model
#print axioms QCore.DlsymSymbolLifetime.dlsym_handle_vs_symbol_boundary
#print axioms QCore.DlsymSymbolLifetime.witness_safe_control
#print axioms QCore.DlsymSymbolLifetime.witness_dlsym_after_dlclose
#print axioms QCore.DlsymSymbolLifetime.witness_free_on_dlopen_handle
#print axioms QCore.DlsymSymbolLifetime.witness_missing_dlclose
#print axioms QCore.DlsymSymbolLifetime.witness_free_on_dlsym_return
#print axioms QCore.DlsymSymbolLifetime.witness_untracked_symbol_after_dlclose

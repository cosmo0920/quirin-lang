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

import QCore.LibcDlsymHandleLifetime

/-! Audited companion to `W43-LIBC-DLSYM-HANDLE-LIFETIME`. -/

-- Verdict lattice and open-callee join theorems.
#print axioms QCore.LibcDlsymHandleLifetime.joinOver_open_is_unknown
#print axioms QCore.LibcDlsymHandleLifetime.joinOver_empty_is_unknown
#print axioms QCore.LibcDlsymHandleLifetime.safety_defect_classifies_unsafe
#print axioms QCore.LibcDlsymHandleLifetime.unknown_never_classifies_safe

-- General handle-custody & open-callee indirect-call theorems.
#print axioms QCore.LibcDlsymHandleLifetime.dlopen_acquires_live_dynamic_library
#print axioms QCore.LibcDlsymHandleLifetime.dlsym_marks_symbol_open_and_unbound
#print axioms QCore.LibcDlsymHandleLifetime.dlclose_preserves_open_symbol
#print axioms QCore.LibcDlsymHandleLifetime.indirect_call_of_open_symbol_is_unknown
#print axioms QCore.LibcDlsymHandleLifetime.indirect_call_after_dlclose_never_safe
#print axioms QCore.LibcDlsymHandleLifetime.indirect_call_before_dlclose_never_safe
#print axioms QCore.LibcDlsymHandleLifetime.leaked_dlopen_handle_accuses_leak_and_never_safe
#print axioms QCore.LibcDlsymHandleLifetime.dlsym_after_dlclose_accuses_useAfterClose_and_never_safe
#print axioms QCore.LibcDlsymHandleLifetime.free_on_dlsym_result_refuses_fail_closed
#print axioms QCore.LibcDlsymHandleLifetime.free_on_dlopen_handle_accuses_kindMismatchedRelease

-- Concrete positive and negative conformance witnesses.
#print axioms QCore.LibcDlsymHandleLifetime.witness_safe_guarded
#print axioms QCore.LibcDlsymHandleLifetime.witness_safe_null_return
#print axioms QCore.LibcDlsymHandleLifetime.witness_safe_multiple_dlsym
#print axioms QCore.LibcDlsymHandleLifetime.witness_leaked_handle
#print axioms QCore.LibcDlsymHandleLifetime.witness_dlsym_after_dlclose
#print axioms QCore.LibcDlsymHandleLifetime.witness_call_dlsym_after_dlclose
#print axioms QCore.LibcDlsymHandleLifetime.witness_free_dlsym_result
#print axioms QCore.LibcDlsymHandleLifetime.witness_free_dlopen_handle

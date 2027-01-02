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

import QCore.QrFfiRouteScope

/-! Audited parity for card `W48-QR-FFI-ROUTE-SCOPE`. -/

-- Route selection precedence and import gate.
#print axioms QCore.QrFfiRouteScope.ffi_import_always_selects_ffi_route
#print axioms QCore.QrFfiRouteScope.imported_struct_always_selects_ffi_route
#print axioms QCore.QrFfiRouteScope.missing_ffi_import_refuses_imported_struct

-- Executable mode, entry shape, and declaration scope.
#print axioms QCore.QrFfiRouteScope.library_mode_ffi_refused
#print axioms QCore.QrFfiRouteScope.parameterized_entry_refused
#print axioms QCore.QrFfiRouteScope.non_unit_entry_refused
#print axioms QCore.QrFfiRouteScope.foreign_declaration_never_admitted

-- Helper-function discipline.
#print axioms QCore.QrFfiRouteScope.flat_single_entry_needs_no_helpers
#print axioms QCore.QrFfiRouteScope.uncalled_helper_never_admitted
#print axioms QCore.QrFfiRouteScope.cyclic_or_deep_helper_never_admitted
#print axioms QCore.QrFfiRouteScope.unmodeled_helper_signature_never_admitted

-- Foreign-route statement refusal.
#print axioms QCore.QrFfiRouteScope.foreign_statements_unadmitted
#print axioms QCore.QrFfiRouteScope.foreign_entry_statement_never_admitted
#print axioms QCore.QrFfiRouteScope.foreign_helper_statement_never_admitted

-- Trust-mark parity with QCore.FfiStructImport.
#print axioms QCore.QrFfiRouteScope.admitted_ffi_module_never_plain_safe
#print axioms QCore.QrFfiRouteScope.admitted_ffi_module_passes_tripwire

-- Non-vacuity contrast witness.
#print axioms QCore.QrFfiRouteScope.flat_entry_vs_foreign_route_contrast

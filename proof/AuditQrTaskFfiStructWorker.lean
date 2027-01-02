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

import QCore.QrTaskFfiStructWorker

/-! Audited parity for card `W48-QR-TASK-FFI-STRUCT-WORKER`. -/

-- Route selection precedence and import gate.
#print axioms QCore.QrTaskFfiStructWorker.imported_struct_always_selects_ffi_route
#print axioms QCore.QrTaskFfiStructWorker.ffi_import_always_selects_ffi_route
#print axioms QCore.QrTaskFfiStructWorker.missing_ffi_import_refuses_imported_struct
#print axioms QCore.QrTaskFfiStructWorker.ffi_route_refuses_closures
#print axioms QCore.QrTaskFfiStructWorker.ffi_route_refuses_tasks
#print axioms QCore.QrTaskFfiStructWorker.ffi_route_never_admits_any_task_form

-- Worker boundary crossing gate and transferability refusal.
#print axioms QCore.QrTaskFfiStructWorker.imported_ffi_struct_classifies_unmodeled
#print axioms QCore.QrTaskFfiStructWorker.imported_ffi_struct_refused_under_all_transfer_modes
#print axioms QCore.QrTaskFfiStructWorker.imported_ffi_struct_refused_for_any_capture
#print axioms QCore.QrTaskFfiStructWorker.imported_ffi_struct_refused_in_both_directions
#print axioms QCore.QrTaskFfiStructWorker.native_scalar_admitted_and_copyable
#print axioms QCore.QrTaskFfiStructWorker.native_owned_buffer_admitted_and_movable
#print axioms QCore.QrTaskFfiStructWorker.native_records_admitted
#print axioms QCore.QrTaskFfiStructWorker.worker_crossing_admitted_iff_native

-- Trust-mark parity with QCore.FfiStructImport.
#print axioms QCore.QrTaskFfiStructWorker.ffi_task_module_never_plain_safe
#print axioms QCore.QrTaskFfiStructWorker.composed_task_with_ffi_never_plain_safe

-- Non-vacuity contrast witness.
#print axioms QCore.QrTaskFfiStructWorker.ffi_vs_native_task_worker_contrast

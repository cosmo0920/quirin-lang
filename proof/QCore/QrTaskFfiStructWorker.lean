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

import QCore.FfiStructImport
import QCore.Transferability

/-!
# Card `W48-QR-TASK-FFI-STRUCT-WORKER`: fail-closed refusal of imported C structs at `.qr` task worker boundaries

Formalizes the fail-closed conformance boundary for card
`W48-QR-TASK-FFI-STRUCT-WORKER`, corresponding to:

* `crates/qcore-frontend/src/source_ffi.rs` (`has_source_ffi`,
  `lower_source_ffi`)
* `crates/qcore-frontend/src/module_imports.rs` (`check_source_imports`)
* `crates/qcore-frontend/src/source_tasks.rs` (`lower_source_tasks`)
* `crates/qcore-verification/src/driver/source_routes.rs` (`SOURCE_ROUTES`,
  `ClosureRule::Refuses(CLOSURE_ON_FFI)`)
* `crates/qcore-core/src/transfer.rs` (`TransferKind::Unmodeled`, `admits`,
  `admits_capture`)

## What is proved

1. **Route-selection precedence (`has_source_ffi`).** Any `.qr` module that
   imports `std.ffi.unsafe` or declares `struct! { ... }` selects
   `source.ffi.v1` ahead of every task route (`imported_struct_always_selects_ffi_route`,
   `ffi_import_always_selects_ffi_route`).
2. **Fail-closed refusal of tasks and closures on `source.ffi.v1`.** Because
   `source.ffi.v1` hosts no tasks, any FFI module containing tasks is refused
   with `Q026` (`ffi_route_refuses_tasks`), and any FFI module containing a
   closure is refused by name with `Q600` (`ffi_route_refuses_closures`).
   Declaring `struct!` without `#import std.ffi.unsafe;` is refused by the
   import gate with `Q032` (`missing_ffi_import_refuses_imported_struct`).
3. **Fail-closed worker boundary refusal (`lower_source_tasks` +
   `Transferability`).** An imported C struct classifies to
   `Transferability.Kind.unmodeled`, is refused under every transfer mode and
   every received kind (`imported_ffi_struct_refused_under_all_transfer_modes`,
   `imported_ffi_struct_refused_for_any_capture`), and is refused in both
   spawn-parameter and join-result directions (`Q500`,
   `imported_ffi_struct_refused_in_both_directions`). By contrast, plain `.qr`
   scalar, owned-buffer, and native record worker values are admitted in both
   directions (`worker_crossing_admitted_iff_native`).
4. **Trust-mark parity with `QCore.FfiStructImport`.** No FFI module — and no
   composition containing an FFI part — ever publishes plain `Safe` without the
   `unsafe-ffi` assumption (`ffi_task_module_never_plain_safe`,
   `composed_task_with_ffi_never_plain_safe`).
-/

namespace QCore.QrTaskFfiStructWorker

open QCore.FfiStructImport
open QCore.Transferability
open QCore.VerdictSemigroup

/-! ## 1. Module features, import gate, and route selection -/

/-- Syntactic feature summary of a `.qr` module relevant to the FFI/task
    boundary. -/
structure ModuleFeatures where
  importsFfiUnsafe : Bool
  importsConcurrency : Bool
  declaresImportedStruct : Bool
  usesTasks : Bool
  usesClosure : Bool
  deriving DecidableEq, Repr

/-- Mirrors `source_ffi::has_source_ffi`: true when the module imports
    `std.ffi.unsafe` or declares a `struct!`. -/
def hasSourceFfi (m : ModuleFeatures) : Bool :=
  m.importsFfiUnsafe || m.declaresImportedStruct

/-- Routes relevant to the FFI vs. scoped-task selection order in
    `driver/source_routes.rs`. -/
inductive SelectedRoute where
  | sourceFfi
  | sourceTasks
  | other
  deriving DecidableEq, Repr

/-- Route selection precedence: `source.ffi.v1` is selected before every task
    route. -/
def selectRoute (m : ModuleFeatures) : SelectedRoute :=
  if hasSourceFfi m then
    .sourceFfi
  else if m.usesTasks || m.usesClosure then
    .sourceTasks
  else
    .other

/-- Fail-closed diagnostic codes at the FFI/task boundary. -/
inductive RefusalCode where
  | q015MissingConcurrencyImport
  | q026FfiRouteHostsNoTasks
  | q032MissingFfiImport
  | q500OutsideTaskProfile
  | q600ClosureOnFfiRoute
  deriving DecidableEq, Repr

/-- Outcome of the import gate (`module_imports::check_source_imports`). -/
def checkImportGate (m : ModuleFeatures) : Option RefusalCode :=
  if (m.usesTasks || m.usesClosure) && !m.importsConcurrency then
    some .q015MissingConcurrencyImport
  else if m.declaresImportedStruct && !m.importsFfiUnsafe then
    some .q032MissingFfiImport
  else
    none

/-- Outcome of the FFI route (`source.ffi.v1` + `ClosureRule::Refuses`) when
    a module is routed to `source.ffi.v1`. -/
def checkFfiRouteTasks (m : ModuleFeatures) : Option RefusalCode :=
  if m.usesClosure then
    some .q600ClosureOnFfiRoute
  else if m.usesTasks then
    some .q026FfiRouteHostsNoTasks
  else
    none

/-- Any module declaring `struct!` selects `source.ffi.v1` ahead of every task
    route, regardless of whether it uses tasks or closures. -/
theorem imported_struct_always_selects_ffi_route (m : ModuleFeatures)
    (h : m.declaresImportedStruct = true) :
    selectRoute m = .sourceFfi := by
  simp [selectRoute, hasSourceFfi, h]

/-- Any module importing `std.ffi.unsafe` selects `source.ffi.v1` ahead of
    every task route. -/
theorem ffi_import_always_selects_ffi_route (m : ModuleFeatures)
    (h : m.importsFfiUnsafe = true) :
    selectRoute m = .sourceFfi := by
  simp [selectRoute, hasSourceFfi, h]

/-- A module declaring `struct!` without `#import std.ffi.unsafe;` (when
    concurrency imports are satisfied) is refused by the import gate with
    `Q032`. -/
theorem missing_ffi_import_refuses_imported_struct (m : ModuleFeatures)
    (hstruct : m.declaresImportedStruct = true)
    (hnoffi : m.importsFfiUnsafe = false)
    (hconc : m.importsConcurrency = true) :
    checkImportGate m = some .q032MissingFfiImport := by
  simp [checkImportGate, hstruct, hnoffi, hconc]

/-- A closure in an FFI module is refused with `Q600` (`CLOSURE_ON_FFI`). -/
theorem ffi_route_refuses_closures (m : ModuleFeatures)
    (hclosure : m.usesClosure = true) :
    checkFfiRouteTasks m = some .q600ClosureOnFfiRoute := by
  simp [checkFfiRouteTasks, hclosure]

/-- A non-closure task in an FFI module is refused with `Q026`. -/
theorem ffi_route_refuses_tasks (m : ModuleFeatures)
    (htasks : m.usesTasks = true) (hnoclosure : m.usesClosure = false) :
    checkFfiRouteTasks m = some .q026FfiRouteHostsNoTasks := by
  simp [checkFfiRouteTasks, htasks, hnoclosure]

/-- No FFI module with tasks or closures passes `checkFfiRouteTasks`. -/
theorem ffi_route_never_admits_any_task_form (m : ModuleFeatures)
    (h : m.usesTasks = true ∨ m.usesClosure = true) :
    checkFfiRouteTasks m ≠ none := by
  rcases h with ht | hc
  · cases hcl : m.usesClosure <;> simp [checkFfiRouteTasks, ht, hcl]
  · simp [checkFfiRouteTasks, hc]

/-! ## 2. Worker boundary crossing gate (`lower_source_tasks` + `Transferability`) -/

/-- Value kinds that may be named at a `.qr` task worker parameter or return
    position. -/
inductive WorkerValueKind where
  /-- Plain `.qr` §G02t scalar (`i32`, `u32`, `bool`, etc.). -/
  | nativeScalar (s : Scalar)
  /-- Plain `.qr` owned buffer (`own<Buffer>`). -/
  | nativeOwnedBuffer
  /-- Plain `.qr` native `record` of scalar leaves. -/
  | nativeScalarRecord
  /-- Plain `.qr` native `record` containing an owned buffer leaf. -/
  | nativeOwnedRecord
  /-- Imported C struct (`struct! { ... }`, `DeclarationKind::ImportedStruct`). -/
  | importedFfiStruct
  deriving DecidableEq, Repr

/-- Direction across the task worker boundary. -/
inductive CrossingDirection where
  /-- Value passed into a spawned worker (`spawn s worker(...)`). -/
  | parameter
  /-- Value returned from a joined worker (`join move h`). -/
  | result
  deriving DecidableEq, Repr

/-- Classification of a worker value into `QCore.Transferability.Kind`. -/
def classifyWorkerValue : WorkerValueKind → Kind
  | .nativeScalar .i32 => .i32
  | .nativeScalar _ => .fixedScalar
  | .nativeOwnedBuffer => .ownedBuffer
  | .nativeScalarRecord => .fixedScalar
  | .nativeOwnedRecord => .ownedBuffer
  | .importedFfiStruct => .unmodeled

/-- Decision of the scoped-task worker boundary gate (`lower_source_tasks`). -/
inductive TaskBoundaryDecision where
  | admitted (kind : Kind)
  | refused (code : RefusalCode)
  deriving DecidableEq, Repr

/-- Check whether `val` may cross a `.qr` task worker boundary in direction
    `dir`. An imported C struct is refused fail-closed (`Q500`) in both
    directions; native `.qr` scalars, owned buffers, and native records are
    admitted under their transferability kinds. -/
def checkWorkerCrossing (_dir : CrossingDirection) (val : WorkerValueKind) :
    TaskBoundaryDecision :=
  match val with
  | .importedFfiStruct => .refused .q500OutsideTaskProfile
  | other => .admitted (classifyWorkerValue other)

/-- Predicate: the worker boundary admitted the crossing. -/
def isAdmitted : TaskBoundaryDecision → Bool
  | .admitted _ => true
  | .refused _ => false

/-- An imported C struct classifies to `Kind.unmodeled`. -/
theorem imported_ffi_struct_classifies_unmodeled :
    classifyWorkerValue .importedFfiStruct = .unmodeled :=
  rfl

/-- `Kind.unmodeled` (the transferability kind of an imported C struct) is
    refused under every transfer mode in `allModes`. -/
theorem imported_ffi_struct_refused_under_all_transfer_modes :
    ∀ mode ∈ allModes, admits (classifyWorkerValue .importedFfiStruct) mode = none := by
  decide

/-- An imported C struct is refused fail-closed for every transfer mode and
    every received kind. -/
theorem imported_ffi_struct_refused_for_any_capture
    (mode : Mode) (hmode : mode ∈ allModes) (received : Kind) :
    admitsCapture (classifyWorkerValue .importedFfiStruct) mode received = none := by
  have hall : ∀ m ∈ allModes, ∀ r ∈ allKinds,
      admitsCapture .unmodeled m r = none := by
    decide
  exact hall mode hmode received (kindInventoryIsComplete received)

/-- An imported C struct is refused fail-closed in both spawn-parameter and
    join-result directions. -/
theorem imported_ffi_struct_refused_in_both_directions (dir : CrossingDirection) :
    checkWorkerCrossing dir .importedFfiStruct = .refused .q500OutsideTaskProfile :=
  rfl

/-- Native `.qr` scalars cross by copy and are admitted in both directions. -/
theorem native_scalar_admitted_and_copyable (dir : CrossingDirection) (s : Scalar) :
    isAdmitted (checkWorkerCrossing dir (.nativeScalar s)) = true ∧
    (admits (classifyWorkerValue (.nativeScalar s)) .copy).isSome = true := by
  cases dir <;> cases s <;> decide

/-- Native `.qr` owned buffers cross by move and are admitted in both
    directions. -/
theorem native_owned_buffer_admitted_and_movable (dir : CrossingDirection) :
    isAdmitted (checkWorkerCrossing dir .nativeOwnedBuffer) = true ∧
    (admits (classifyWorkerValue .nativeOwnedBuffer) .move).isSome = true := by
  cases dir <;> decide

/-- Native `.qr` records (both scalar-leaf and owned-leaf) are admitted in
    both directions. -/
theorem native_records_admitted (dir : CrossingDirection) :
    isAdmitted (checkWorkerCrossing dir .nativeScalarRecord) = true ∧
    isAdmitted (checkWorkerCrossing dir .nativeOwnedRecord) = true := by
  cases dir <;> decide

/-- Exact biconditional: a worker crossing is admitted if and only if the value
    is not an imported C struct. -/
theorem worker_crossing_admitted_iff_native (dir : CrossingDirection) (val : WorkerValueKind) :
    isAdmitted (checkWorkerCrossing dir val) = true ↔ val ≠ .importedFfiStruct := by
  cases val <;> simp [checkWorkerCrossing, isAdmitted]

/-! ## 3. Trust-mark parity with `QCore.FfiStructImport` -/

/-- Any verdict published for a module with `hasSourceFfi m = true` carries
    the `unsafe-ffi` assumption and is never plain `Safe`. -/
theorem ffi_task_module_never_plain_safe (m : ModuleFeatures)
    (hffi : hasSourceFfi m = true) (v : V) (base : List String) :
    ¬ plainSafe (publish (hasSourceFfi m) v base) := by
  rw [hffi]
  exact an_ffi_file_never_publishes_plain_safe v base

/-- Any composed verdict that includes a part from an FFI module carries
    `unsafe-ffi` and is never plain `Safe`. -/
theorem composed_task_with_ffi_never_plain_safe (m : ModuleFeatures)
    (hffi : hasSourceFfi m = true) (v : V) (base : List String)
    (otherParts : List Assumed) :
    ¬ plainSafe (fold (publish (hasSourceFfi m) v base :: otherParts)) := by
  apply a_composition_with_an_ffi_part_is_never_plain_safe
  refine ⟨publish (hasSourceFfi m) v base, by simp, ?_⟩
  simp [publish, hffi]

/-! ## 4. Non-vacuity contrast witnesses -/

/-- Concrete FFI module attempting to spawn a named task worker with an
    imported C struct. -/
def ffiNamedTaskModule : ModuleFeatures :=
  { importsFfiUnsafe := true
    importsConcurrency := true
    declaresImportedStruct := true
    usesTasks := true
    usesClosure := false }

/-- Concrete FFI module attempting to spawn a closure capturing an imported C
    struct. -/
def ffiClosureTaskModule : ModuleFeatures :=
  { importsFfiUnsafe := true
    importsConcurrency := true
    declaresImportedStruct := true
    usesTasks := true
    usesClosure := true }

/-- Concrete native `.qr` task module with no FFI imports or `struct!`. -/
def nativeTaskModule : ModuleFeatures :=
  { importsFfiUnsafe := false
    importsConcurrency := true
    declaresImportedStruct := false
    usesTasks := true
    usesClosure := false }

/-- Concrete contrast: imported C struct tasks and closures are routed to
    `source.ffi.v1` and refused fail-closed (`Q026`, `Q600`, `Q500`), while
    native `.qr` scalar and owned-buffer task workers select `sourceTasks` and
    are admitted in both parameter and result positions. -/
theorem ffi_vs_native_task_worker_contrast :
    selectRoute ffiNamedTaskModule = .sourceFfi ∧
    checkFfiRouteTasks ffiNamedTaskModule = some .q026FfiRouteHostsNoTasks ∧
    selectRoute ffiClosureTaskModule = .sourceFfi ∧
    checkFfiRouteTasks ffiClosureTaskModule = some .q600ClosureOnFfiRoute ∧
    checkWorkerCrossing .parameter .importedFfiStruct = .refused .q500OutsideTaskProfile ∧
    checkWorkerCrossing .result .importedFfiStruct = .refused .q500OutsideTaskProfile ∧
    selectRoute nativeTaskModule = .sourceTasks ∧
    checkImportGate nativeTaskModule = none ∧
    isAdmitted (checkWorkerCrossing .parameter (.nativeScalar .i32)) = true ∧
    isAdmitted (checkWorkerCrossing .result (.nativeScalar .i32)) = true ∧
    isAdmitted (checkWorkerCrossing .parameter .nativeOwnedBuffer) = true ∧
    isAdmitted (checkWorkerCrossing .result .nativeOwnedBuffer) = true := by
  decide

end QCore.QrTaskFfiStructWorker

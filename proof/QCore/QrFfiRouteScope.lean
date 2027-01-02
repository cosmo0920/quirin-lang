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

/-!
# Card `W48-QR-FFI-ROUTE-SCOPE`: fail-closed route scope for `source.ffi.v1`

Formalizes the fail-closed conformance boundary for card
`W48-QR-FFI-ROUTE-SCOPE`, corresponding to:

* `crates/qcore-frontend/src/source_ffi.rs` (`has_source_ffi`,
  `lower_source_ffi`, `lower_statement`, `declared_effects`)
* `crates/qcore-frontend/src/module_imports.rs` (`check_source_imports`)
* `crates/qcore-core/src/ffi.rs` (`check_ffi_program`, `helper_order`)
* `crates/qcore-verification/src/driver/source_routes.rs` (`SOURCE_ROUTES`)
* `crates/qcore-verification/src/driver.rs` (`compile_ffi_source`)

## What is proved

1. **Route-selection precedence (`has_source_ffi`).** Any `.qr` module that
   imports `std.ffi.unsafe` or declares `struct! { ... }` selects
   `source.ffi.v1` ahead of every concurrency, task, mutex, epoch, buffer,
   record, and sequential route (`ffi_import_always_selects_ffi_route`,
   `imported_struct_always_selects_ffi_route`).
2. **Import gate (`check_source_imports`).** Declaring `struct!` without
   `#import std.ffi.unsafe;` is refused fail-closed with `Q032`
   (`missing_ffi_import_refuses_imported_struct`).
3. **Executable single-entry scope (`compile_ffi_source`, `lower_source_ffi`).**
   Library-mode (entry-free) FFI modules, modules missing an entry, entries
   taking parameters, entries returning non-`unit`, entries with unmodeled
   effects, and modules containing foreign declarations (`ConcurrencyProfile`,
   `Record`, `VerifierScope`, etc.) are each refused fail-closed with `Q026`.
4. **Helper-function scope (`lower_source_ffi`, `helper_order`).** Under the
   `W48-QR-USABLE-RECORDS` amendment, any `.qr` helper that is uncalled from
   the entry, cyclic / deeper than 16 calls, has an unmodeled parameter/return
   type or effect row, or contains any foreign-route statement is refused
   fail-closed with `Q026`. A flat single-entry module (`helpers = []`)
   vacuously satisfies the helper discipline.
5. **Flat statement scope (`lower_statement`).** Every foreign-route statement
   (value expressions, branches, loops, tasks, mutexes, epochs, buffers,
   closures) is refused fail-closed with `Q026` (`foreign_statement_refused`),
   whereas admitted flat FFI statements (`construct`, `fieldRead`, `fieldWrite`,
   `copyBinding`, `ffiCall`, `stdIoLine`, `returnStmt`) are accepted.
6. **Trust-mark parity with `QCore.FfiStructImport`.** Every admitted
   `source.ffi.v1` module publishes under the `unsafe-ffi` assumption and never
   publishes plain `Safe` (`admitted_ffi_module_never_plain_safe`).
-/

namespace QCore.QrFfiRouteScope

open QCore.FfiStructImport
open QCore.VerdictSemigroup

/-! ## 1. Declarations, statements, helpers, and route selection -/

/-- Declarations that may appear at module scope in a `.qr` file. -/
inductive DeclKind where
  | importedStruct
  | externFunction
  | function
  | concurrencyProfile
  | nativeRecord
  | verifierScope
  | typeAlias
  | resourceType
  | errorType
  | constant
  deriving DecidableEq, Repr

/-- Mirrors `lower_source_ffi`'s admitted declaration set. -/
def declAdmitted : DeclKind → Bool
  | .importedStruct => true
  | .externFunction => true
  | .function => true
  | _ => false

/-- Statement forms across QCore routes. -/
inductive StmtKind where
  -- Admitted `source.ffi.v1` statements (`lower_statement`).
  | construct
  | fieldRead
  | fieldWrite
  | copyBinding
  | ffiCall
  | stdIoLine
  | returnStmt
  -- Foreign-route / unmodeled statements refused fail-closed (`Q026`).
  | valueExpr
  | branchStmt
  | loopStmt
  | taskStmt
  | mutexStmt
  | epochStmt
  | bufferStmt
  | closureStmt
  deriving DecidableEq, Repr

/-- Mirrors `source_ffi::lower_statement`: only flat FFI statements are
    admitted. -/
def stmtAdmitted : StmtKind → Bool
  | .construct => true
  | .fieldRead => true
  | .fieldWrite => true
  | .copyBinding => true
  | .ffiCall => true
  | .stdIoLine => true
  | .returnStmt => true
  | .valueExpr => false
  | .branchStmt => false
  | .loopStmt => false
  | .taskStmt => false
  | .mutexStmt => false
  | .epochStmt => false
  | .bufferStmt => false
  | .closureStmt => false

/-- Summary of a non-entry `.qr` helper function in an FFI module. -/
structure HelperSpec where
  /-- Parameters and result are §G02t scalars or imported records by value. -/
  byValueScalarOrRecordSig : Bool
  /-- Declared effects (if any) lie within `{io, alloc, mut}`. -/
  admittedEffects : Bool
  /-- Helper is called (directly or transitively) from the entry (`helper_order`). -/
  reachableFromEntry : Bool
  /-- Helper call graph is acyclic and within `MAX_CALL_DEPTH` (16). -/
  acyclicWithinDepth : Bool
  /-- Statements in the helper body. -/
  statements : List StmtKind
  deriving DecidableEq, Repr

/-- A helper is admitted only when its signature, effects, reachability,
    acyclicity/depth bound, and every body statement are admitted. -/
def helperAdmitted (h : HelperSpec) : Bool :=
  h.byValueScalarOrRecordSig &&
  h.admittedEffects &&
  h.reachableFromEntry &&
  h.acyclicWithinDepth &&
  h.statements.all stmtAdmitted

/-- Summary of a `.qr` module checked at the `source.ffi.v1` route boundary. -/
structure FfiModuleSummary where
  importsFfiUnsafe : Bool
  declaresImportedStruct : Bool
  isExecutable : Bool
  hasEntry : Bool
  entryHasParams : Bool
  entryReturnsUnit : Bool
  entryAdmittedEffects : Bool
  entryEndsWithReturn : Bool
  declarations : List DeclKind
  helpers : List HelperSpec
  entryStatements : List StmtKind
  deriving DecidableEq, Repr

/-- Mirrors `source_ffi::has_source_ffi`. -/
def hasSourceFfi (m : FfiModuleSummary) : Bool :=
  m.importsFfiUnsafe || m.declaresImportedStruct

/-- Routes in `driver/source_routes.rs` relevant to the FFI boundary. -/
inductive SelectedRoute where
  | sourceFfi
  | sourceTasks
  | sourceMutex
  | sourceEpoch
  | sourceBuffer
  | other
  deriving DecidableEq, Repr

/-- Route selection precedence: `source.ffi.v1` precedes every concurrency,
    mutex, epoch, buffer, and sequential route. -/
def selectRoute (m : FfiModuleSummary) (fallback : SelectedRoute) : SelectedRoute :=
  if hasSourceFfi m then .sourceFfi else fallback

/-- Fail-closed outcome of checking a module against `source.ffi.v1`. -/
inductive RouteScopeOutcome where
  | admitted
  | refusedQ032MissingFfiImport
  | refusedQ026LibraryMode
  | refusedQ026InvalidEntry
  | refusedQ026UnmodeledDeclaration
  | refusedQ026UnmodeledHelper
  | refusedQ026UnmodeledStatement
  deriving DecidableEq, Repr

/-- Full fail-closed gate for `source.ffi.v1` (`check_source_imports`,
    `compile_ffi_source`, `lower_source_ffi`, `check_ffi_program`). -/
def checkFfiRouteScope (m : FfiModuleSummary) : RouteScopeOutcome :=
  if m.declaresImportedStruct && !m.importsFfiUnsafe then
    .refusedQ032MissingFfiImport
  else if !m.isExecutable then
    .refusedQ026LibraryMode
  else if !m.hasEntry || m.entryHasParams || !m.entryReturnsUnit ||
          !m.entryAdmittedEffects || !m.entryEndsWithReturn then
    .refusedQ026InvalidEntry
  else if !(m.declarations.all declAdmitted) then
    .refusedQ026UnmodeledDeclaration
  else if !(m.helpers.all helperAdmitted) then
    .refusedQ026UnmodeledHelper
  else if !(m.entryStatements.all stmtAdmitted) then
    .refusedQ026UnmodeledStatement
  else
    .admitted

/-! ## 2. Route selection precedence and import gate theorems -/

/-- Any module importing `std.ffi.unsafe` selects `source.ffi.v1` ahead of
    every other route. -/
theorem ffi_import_always_selects_ffi_route
    (m : FfiModuleSummary) (fallback : SelectedRoute)
    (h : m.importsFfiUnsafe = true) :
    selectRoute m fallback = .sourceFfi := by
  simp [selectRoute, hasSourceFfi, h]

/-- Any module declaring `struct!` selects `source.ffi.v1` ahead of every
    other route. -/
theorem imported_struct_always_selects_ffi_route
    (m : FfiModuleSummary) (fallback : SelectedRoute)
    (h : m.declaresImportedStruct = true) :
    selectRoute m fallback = .sourceFfi := by
  simp [selectRoute, hasSourceFfi, h]

/-- Declaring `struct!` without `#import std.ffi.unsafe;` is refused
    fail-closed with `Q032`. -/
theorem missing_ffi_import_refuses_imported_struct
    (m : FfiModuleSummary)
    (hstruct : m.declaresImportedStruct = true)
    (hnoffi : m.importsFfiUnsafe = false) :
    checkFfiRouteScope m = .refusedQ032MissingFfiImport := by
  simp [checkFfiRouteScope, hstruct, hnoffi]

/-! ## 3. Mode, entry, and declaration scope theorems -/

/-- A library-mode (entry-free) FFI module is refused fail-closed with `Q026`. -/
theorem library_mode_ffi_refused
    (m : FfiModuleSummary)
    (himp : !(m.declaresImportedStruct && !m.importsFfiUnsafe) = true)
    (hlib : m.isExecutable = false) :
    checkFfiRouteScope m = .refusedQ026LibraryMode := by
  simp [checkFfiRouteScope] at himp ⊢
  rcases himp with h1 | h2
  · simp [h1, hlib]
  · simp [h2, hlib]

/-- An entry with parameters is refused fail-closed with `Q026`. -/
theorem parameterized_entry_refused
    (m : FfiModuleSummary)
    (himp : !(m.declaresImportedStruct && !m.importsFfiUnsafe) = true)
    (hexec : m.isExecutable = true)
    (hparams : m.entryHasParams = true) :
    checkFfiRouteScope m = .refusedQ026InvalidEntry := by
  simp [checkFfiRouteScope] at himp ⊢
  rcases himp with h1 | h2
  · simp [h1, hexec, hparams]
  · simp [h2, hexec, hparams]

/-- An entry returning a type other than `unit` is refused fail-closed with
    `Q026`. -/
theorem non_unit_entry_refused
    (m : FfiModuleSummary)
    (himp : !(m.declaresImportedStruct && !m.importsFfiUnsafe) = true)
    (hexec : m.isExecutable = true)
    (hret : m.entryReturnsUnit = false) :
    checkFfiRouteScope m = .refusedQ026InvalidEntry := by
  simp [checkFfiRouteScope] at himp ⊢
  rcases himp with h1 | h2
  · simp [h1, hexec, hret]
  · simp [h2, hexec, hret]

/-- Any foreign declaration (`ConcurrencyProfile`, `Record`, etc.) prevents
    admission on `source.ffi.v1`. -/
theorem foreign_declaration_never_admitted
    (m : FfiModuleSummary) (d : DeclKind)
    (hmem : d ∈ m.declarations)
    (hbad : declAdmitted d = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.declarations.all declAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    split at hadm
    · cases hadm
    · split at hadm
      · cases hadm
      · split at hadm
        · cases hadm
        · split at hadm
          · cases hadm
          · rename_i hnot
            cases hdecls : m.declarations.all declAdmitted with
            | false => simp [hdecls] at hnot
            | true => rfl
  have hd := List.all_eq_true.mp hall d hmem
  rw [hbad] at hd
  cases hd

/-! ## 4. Helper-function discipline theorems -/

/-- A flat single-entry module (`helpers = []`) vacuously satisfies the helper
    discipline. -/
theorem flat_single_entry_needs_no_helpers :
    ([] : List HelperSpec).all helperAdmitted = true := by
  rfl

/-- An uncalled helper function (`reachableFromEntry = false`) is never
    admitted on `source.ffi.v1` (`Q026`, `helper_order`). -/
theorem uncalled_helper_never_admitted
    (m : FfiModuleSummary) (h : HelperSpec)
    (hmem : h ∈ m.helpers)
    (huncalled : h.reachableFromEntry = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.helpers.all helperAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    repeat (split at hadm; try cases hadm)
    rename_i hnot _
    cases hh : m.helpers.all helperAdmitted with
    | false => simp [hh] at hnot
    | true => rfl
  have hok := List.all_eq_true.mp hall h hmem
  simp [helperAdmitted, huncalled] at hok

/-- A recursive or too-deep helper (`acyclicWithinDepth = false`) is never
    admitted on `source.ffi.v1` (`Q026`, `helper_order`). -/
theorem cyclic_or_deep_helper_never_admitted
    (m : FfiModuleSummary) (h : HelperSpec)
    (hmem : h ∈ m.helpers)
    (hcyc : h.acyclicWithinDepth = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.helpers.all helperAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    repeat (split at hadm; try cases hadm)
    rename_i hnot _
    cases hh : m.helpers.all helperAdmitted with
    | false => simp [hh] at hnot
    | true => rfl
  have hok := List.all_eq_true.mp hall h hmem
  simp [helperAdmitted, hcyc] at hok

/-- A helper with an unmodeled parameter or return type (e.g. pointer, buffer,
    mutex) is never admitted on `source.ffi.v1` (`Q026`). -/
theorem unmodeled_helper_signature_never_admitted
    (m : FfiModuleSummary) (h : HelperSpec)
    (hmem : h ∈ m.helpers)
    (hsig : h.byValueScalarOrRecordSig = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.helpers.all helperAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    repeat (split at hadm; try cases hadm)
    rename_i hnot _
    cases hh : m.helpers.all helperAdmitted with
    | false => simp [hh] at hnot
    | true => rfl
  have hok := List.all_eq_true.mp hall h hmem
  simp [helperAdmitted, hsig] at hok

/-! ## 5. Foreign-route statement refusal theorems -/

/-- Every foreign-route statement (value expression, branch, loop, task,
    mutex, epoch, buffer, closure) fails `stmtAdmitted`. -/
theorem foreign_statements_unadmitted :
    stmtAdmitted .valueExpr = false ∧
    stmtAdmitted .branchStmt = false ∧
    stmtAdmitted .loopStmt = false ∧
    stmtAdmitted .taskStmt = false ∧
    stmtAdmitted .mutexStmt = false ∧
    stmtAdmitted .epochStmt = false ∧
    stmtAdmitted .bufferStmt = false ∧
    stmtAdmitted .closureStmt = false := by
  decide

/-- Any foreign-route statement in the entry body prevents admission on
    `source.ffi.v1` (`Q026`). -/
theorem foreign_entry_statement_never_admitted
    (m : FfiModuleSummary) (s : StmtKind)
    (hmem : s ∈ m.entryStatements)
    (hbad : stmtAdmitted s = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.entryStatements.all stmtAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    repeat (split at hadm; try cases hadm)
    rename_i hnot
    cases hs : m.entryStatements.all stmtAdmitted with
    | false => simp [hs] at hnot
    | true => rfl
  have hs := List.all_eq_true.mp hall s hmem
  rw [hbad] at hs
  cases hs

/-- Any foreign-route statement inside a helper body prevents admission on
    `source.ffi.v1` (`Q026`). -/
theorem foreign_helper_statement_never_admitted
    (m : FfiModuleSummary) (h : HelperSpec) (s : StmtKind)
    (hhmem : h ∈ m.helpers)
    (hsmem : s ∈ h.statements)
    (hbad : stmtAdmitted s = false) :
    checkFfiRouteScope m ≠ .admitted := by
  intro hadm
  have hall : m.helpers.all helperAdmitted = true := by
    unfold checkFfiRouteScope at hadm
    repeat (split at hadm; try cases hadm)
    rename_i hnot _
    cases hh : m.helpers.all helperAdmitted with
    | false => simp [hh] at hnot
    | true => rfl
  have hok := List.all_eq_true.mp hall h hhmem
  simp only [helperAdmitted, Bool.and_eq_true, List.all_eq_true] at hok
  have hs := hok.2 s hsmem
  rw [hbad] at hs
  cases hs

/-! ## 6. Trust-mark parity with `QCore.FfiStructImport` -/

/-- Publish a verdict for an admitted `source.ffi.v1` module: always carries
    the `unsafe-ffi` assumption. -/
def publishFfiRouteVerdict (v : V) (base : List String) : Assumed :=
  publish true v base

/-- No admitted `source.ffi.v1` module ever publishes plain `Safe`. -/
theorem admitted_ffi_module_never_plain_safe (v : V) (base : List String) :
    ¬ plainSafe (publishFfiRouteVerdict v base) :=
  an_ffi_file_never_publishes_plain_safe v base

/-- Any admitted `source.ffi.v1` publication passes the `unsafe-ffi` tripwire. -/
theorem admitted_ffi_module_passes_tripwire (v : V) (base : List String) :
    tripwire (publishFfiRouteVerdict v base) = true :=
  an_ffi_publication_passes_the_tripwire v base

/-! ## 7. Non-vacuity contrast witnesses -/

/-- A valid single flat entry FFI module with `#import std.ffi.unsafe;`. -/
def flatSingleEntryFfiModule : FfiModuleSummary :=
  { importsFfiUnsafe := true
    declaresImportedStruct := true
    isExecutable := true
    hasEntry := true
    entryHasParams := false
    entryReturnsUnit := true
    entryAdmittedEffects := true
    entryEndsWithReturn := true
    declarations := [.importedStruct, .function]
    helpers := []
    entryStatements := [.construct, .fieldRead, .fieldWrite, .copyBinding, .returnStmt] }

/-- Same module with an uncalled helper function. -/
def ffiModuleWithUncalledHelper : FfiModuleSummary :=
  { flatSingleEntryFfiModule with
    helpers := [{ byValueScalarOrRecordSig := true
                  admittedEffects := true
                  reachableFromEntry := false
                  acyclicWithinDepth := true
                  statements := [.returnStmt] }] }

/-- Same module with a foreign-route task statement. -/
def ffiModuleWithTaskStmt : FfiModuleSummary :=
  { flatSingleEntryFfiModule with
    entryStatements := [.construct, .taskStmt, .returnStmt] }

/-- Same module with a foreign-route mutex statement. -/
def ffiModuleWithMutexStmt : FfiModuleSummary :=
  { flatSingleEntryFfiModule with
    entryStatements := [.construct, .mutexStmt, .returnStmt] }

/-- Same module with a foreign-route epoch statement. -/
def ffiModuleWithEpochStmt : FfiModuleSummary :=
  { flatSingleEntryFfiModule with
    entryStatements := [.construct, .epochStmt, .returnStmt] }

/-- Same module without `#import std.ffi.unsafe;`. -/
def ffiModuleMissingImport : FfiModuleSummary :=
  { flatSingleEntryFfiModule with
    importsFfiUnsafe := false }

/-- Non-vacuity contrast: flat single-entry FFI module is admitted while
    uncalled helpers, foreign-route statements, and missing imports are each
    refused fail-closed. -/
theorem flat_entry_vs_foreign_route_contrast :
    checkFfiRouteScope flatSingleEntryFfiModule = .admitted ∧
    checkFfiRouteScope ffiModuleWithUncalledHelper = .refusedQ026UnmodeledHelper ∧
    checkFfiRouteScope ffiModuleWithTaskStmt = .refusedQ026UnmodeledStatement ∧
    checkFfiRouteScope ffiModuleWithMutexStmt = .refusedQ026UnmodeledStatement ∧
    checkFfiRouteScope ffiModuleWithEpochStmt = .refusedQ026UnmodeledStatement ∧
    checkFfiRouteScope ffiModuleMissingImport = .refusedQ032MissingFfiImport := by
  decide

end QCore.QrFfiRouteScope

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

import QCore.Closures

/-!
# Card `W48-QR-CLOSURE-EPOCH`: fail-closed refusal of closures on the epoch routes

Formalizes the fail-closed conformance boundary for `W48-QR-CLOSURE-EPOCH`,
corresponding to:

* `crates/qcore-verification/src/driver/source_routes.rs` (`ClosureRule`,
  `CLOSURE_ON_EPOCH`, `source.epoch.tasks.v1`, `source.epoch.bound.v1`)
* `crates/qcore-verification/src/driver.rs` (`compile_elaborated_source`)
* `crates/qcore-frontend/src/source_epoch.rs` (`lower`)
* `crates/qcore-frontend/src/source_epoch_tasks.rs` (`reconcile`,
  `lower_composed_epoch`)
* `crates/qcore-frontend/src/frontend_tasks.rs` (`find_closures`,
  `ENCLOSING#closureN`)

## What is proved

1. **Driver closure policy on epoch routes**
   (`epoch_routes_refuse_closures`, `closure_on_epoch_route_never_hosts`,
   `driver_refuses_closure_on_epoch_routes`):
   both `source.epoch.tasks.v1` and `source.epoch.bound.v1` carry
   `ClosurePolicy.refuses "Q600" "W48-QR-CLOSURE-EPOCH"`, never host closures,
   and refuse any module containing a lifted closure at `Q600` before route
   lowering runs.
2. **Hidden closure worker names cannot match any epoch plan row**
   (`plan_row_cannot_name_closure`, `closure_spawn_never_matches_plan_row`):
   every epoch plan row (`thread scope WORKER { ... }`) names a source
   identifier (`QCore.Closures.IsIdentifier`), whereas a lifted closure's
   hidden worker is `QCore.Closures.hiddenName enclosing ordinal`
   (`ENCLOSING#closureN`), which contains `#` and is never a source identifier
   (`QCore.Closures.aHiddenNameIsNoSourceIdentifier`). Consequently no plan
   row can account for a closure spawn.
3. **Fail-closed frontend lowering across both epoch routes**
   (`closure_on_pure_epoch_refused`, `closure_on_composed_epoch_refused`):
   * `source.epoch.bound.v1` refuses every `spawn` expression (including any
     lifted closure) at `Q600`, admitting lexical `thread scope NAME { ... }`
     workers only.
   * `source.epoch.tasks.v1` reconciles ledger spawns against plan rows by
     worker name; because a lifted closure's hidden name can never match any
     plan row, any composed epoch module spawning a closure is refused
     fail-closed at `Q600`.
4. **Positive controls and named-worker vs. closure contrast**
   (`named_worker_on_pure_epoch_admitted`,
   `named_worker_on_composed_epoch_admitted`,
   `named_vs_closure_epoch_contrast`):
   a lexical worker on `source.epoch.bound.v1` and a named `fn` worker
   matching its plan row on `source.epoch.tasks.v1` are admitted, while
   replacing the named worker with a lifted closure is refused fail-closed at
   `Q600` at both the driver and the composed-epoch reconciliation boundary.
-/

namespace QCore.QrClosureEpochBoundary

open QCore.Closures

/-! ## 1. Driver closure policy on epoch routes -/

/-- Source routes relevant to the closure/epoch boundary, mirroring
    `crates/qcore-verification/src/driver/source_routes.rs`. -/
inductive SourceRoute where
  | bitfieldConcurrency
  | epochTasks
  | epochBound
  | taskMutex
  | mutexGuard
  | stdIoTasks
  | scopedTasks
  | ffi
  deriving DecidableEq, Repr

/-- Mirrors `ClosureRule` in `source_routes.rs`. -/
inductive ClosurePolicy where
  | hosts
  | refuses (code : String) (residual : String)
  deriving DecidableEq, Repr

/-- Route-level closure policy table (`SOURCE_ROUTES`). -/
def routeClosurePolicy : SourceRoute → ClosurePolicy
  | .bitfieldConcurrency => .hosts
  | .stdIoTasks => .hosts
  | .scopedTasks => .hosts
  | .epochTasks => .refuses "Q600" "W48-QR-CLOSURE-EPOCH"
  | .epochBound => .refuses "Q600" "W48-QR-CLOSURE-EPOCH"
  | .taskMutex => .refuses "Q600" "W48-QR-CLOSURE-MUTEX"
  | .mutexGuard => .refuses "Q600" "W48-QR-CLOSURE-MUTEX"
  | .ffi => .refuses "Q600" "W48-QR-TASK-FFI-STRUCT-WORKER"

/-- Both epoch routes refuse closures at `Q600` naming `W48-QR-CLOSURE-EPOCH`. -/
theorem epoch_routes_refuse_closures :
    routeClosurePolicy .epochTasks = .refuses "Q600" "W48-QR-CLOSURE-EPOCH" ∧
    routeClosurePolicy .epochBound = .refuses "Q600" "W48-QR-CLOSURE-EPOCH" := by
  decide

/-- Neither epoch route hosts closures. -/
theorem closure_on_epoch_route_never_hosts (r : SourceRoute)
    (hr : r = .epochTasks ∨ r = .epochBound) :
    routeClosurePolicy r ≠ .hosts := by
  rcases hr with rfl | rfl <;> decide

/-- Outcome of a driver gate or frontend lowering: `ok ()` (admitted) or
    `error code` (refused). -/
abbrev LowerResult := Except String Unit

/-- Pre-lowering closure gate in `driver.rs` (`compile_elaborated_source`):
    a module carrying at least one lifted closure (`hasClosure = true`) on a
    route with `ClosurePolicy.refuses code _` is refused at `code`. -/
def driverClosureGate (r : SourceRoute) (hasClosure : Bool) : LowerResult :=
  if hasClosure then
    match routeClosurePolicy r with
    | .hosts => .ok ()
    | .refuses code _ => .error code
  else
    .ok ()

/-- The driver's pre-lowering gate refuses any module containing a closure on
    either epoch route at `Q600`. -/
theorem driver_refuses_closure_on_epoch_routes (r : SourceRoute)
    (hr : r = .epochTasks ∨ r = .epochBound) :
    driverClosureGate r true = .error "Q600" := by
  rcases hr with rfl | rfl <;> rfl

/-! ## 2. Hidden closure names vs. epoch plan rows -/

/-- A row declared inside an epoch plan (`thread scope WORKER { ... }`).
    The parser only accepts a source identifier for `WORKER`. -/
structure PlanRow where
  workerName : List Char
  validIdentifier : IsIdentifier workerName

/-- No epoch plan row can spell a lifted closure's hidden worker name
    `ENCLOSING#closureN`, because `#` is not a source identifier character. -/
theorem plan_row_cannot_name_closure (row : PlanRow) (enclosing : List Char) (ordinal : Nat) :
    row.workerName ≠ hiddenName enclosing ordinal := by
  intro heq
  apply aHiddenNameIsNoSourceIdentifier enclosing ordinal
  rw [← heq]
  exact row.validIdentifier

/-- Whether any plan row in `rows` names `spawnWorker`. -/
def planAccountsFor (rows : List PlanRow) (spawnWorker : List Char) : Bool :=
  rows.any fun row => row.workerName == spawnWorker

/-- No plan row list can account for a lifted closure's hidden worker name. -/
theorem closure_spawn_never_matches_plan_row (rows : List PlanRow)
    (enclosing : List Char) (ordinal : Nat) :
    planAccountsFor rows (hiddenName enclosing ordinal) = false := by
  unfold planAccountsFor
  cases h : rows.any (fun row => row.workerName == hiddenName enclosing ordinal)
  · rfl
  · exfalso
    obtain ⟨row, _, hmatch⟩ := List.any_eq_true.mp h
    have heq : row.workerName = hiddenName enclosing ordinal := beq_iff_eq.mp hmatch
    exact plan_row_cannot_name_closure row enclosing ordinal heq

/-! ## 3. Frontend lowering boundary across both epoch routes -/

/-- Origin of a spawned worker in a checked task ledger. -/
inductive WorkerOrigin where
  | namedFn (name : List Char) (valid : IsIdentifier name)
  | liftedClosure (enclosing : List Char) (ordinal : Nat)

/-- The worker name recorded in `LedgerSpawn.worker`. -/
def WorkerOrigin.workerName : WorkerOrigin → List Char
  | .namedFn name _ => name
  | .liftedClosure enclosing ordinal => hiddenName enclosing ordinal

/-- A member written inside a pure `source.epoch.bound.v1` module. -/
inductive PureEpochMember where
  /-- Lexical `thread scope NAME { ... }` worker block. -/
  | lexicalWorker (name : List Char) (valid : IsIdentifier name)
  /-- A `spawn` expression (named or lifted closure). -/
  | spawnTask (worker : WorkerOrigin)

/-- Abstract module shape fed to `source_epoch.rs` (`source.epoch.bound.v1`). -/
structure PureEpochModule where
  hasEpochScope : Bool
  members : List PureEpochMember

/-- `source_epoch.rs` (`source.epoch.bound.v1`): requires an epoch scope and
    refuses every `spawn` expression (`source.task_expressions()` non-empty)
    at `Q600`; only lexical worker blocks are admitted. -/
def lowerSourceEpoch (m : PureEpochModule) : LowerResult :=
  if !m.hasEpochScope then
    .error "Q600"
  else if m.members.any (fun member => match member with
      | .lexicalWorker _ _ => false
      | .spawnTask _ => true) then
    .error "Q600"
  else
    .ok ()

/-- Any pure epoch module containing a lifted closure spawn is refused at
    `Q600` by `lowerSourceEpoch`. -/
theorem closure_on_pure_epoch_refused (m : PureEpochModule)
    (enclosing : List Char) (ordinal : Nat)
    (h : PureEpochMember.spawnTask (.liftedClosure enclosing ordinal) ∈ m.members) :
    lowerSourceEpoch m = .error "Q600" := by
  unfold lowerSourceEpoch
  cases he : m.hasEpochScope
  · rfl
  · have hany :
        (m.members.any fun member => match member with
          | .lexicalWorker _ _ => false
          | .spawnTask _ => true) = true :=
      List.any_eq_true.mpr ⟨.spawnTask (.liftedClosure enclosing ordinal), h, rfl⟩
    simp [hany]

/-- Abstract module shape fed to `source_epoch_tasks.rs`
    (`source.epoch.tasks.v1`). -/
structure ComposedEpochModule where
  hasEpochScope : Bool
  hasConcurrencyChecked : Bool
  planRows : List PlanRow
  ledgerSpawns : List WorkerOrigin

/-- `source_epoch_tasks.rs` (`source.epoch.tasks.v1`): requires both an epoch
    scope and `concurrency checked;`, and reconciles every ledger spawn's
    worker name against the plan rows (and every plan row against the ledger
    spawns). Any unmatched worker name is refused at `Q600`. -/
def lowerComposedEpoch (m : ComposedEpochModule) : LowerResult :=
  if !(m.hasEpochScope && m.hasConcurrencyChecked) then
    .error "Q600"
  else
    let allSpawnsAccounted := m.ledgerSpawns.all fun spawn =>
      planAccountsFor m.planRows spawn.workerName
    let allRowsUsed := m.planRows.all fun row =>
      m.ledgerSpawns.any fun spawn => spawn.workerName == row.workerName
    if allSpawnsAccounted && allRowsUsed then .ok () else .error "Q600"

/-- Any composed epoch module whose task region spawns a lifted closure is
    refused fail-closed at `Q600` by `lowerComposedEpoch`, regardless of what
    plan rows the source writes. -/
theorem closure_on_composed_epoch_refused (m : ComposedEpochModule)
    (enclosing : List Char) (ordinal : Nat)
    (h : WorkerOrigin.liftedClosure enclosing ordinal ∈ m.ledgerSpawns) :
    lowerComposedEpoch m = .error "Q600" := by
  unfold lowerComposedEpoch
  cases hsel : (m.hasEpochScope && m.hasConcurrencyChecked)
  · rfl
  · have hnotall :
        (m.ledgerSpawns.all fun spawn => planAccountsFor m.planRows spawn.workerName) = false := by
      cases hall : (m.ledgerSpawns.all fun spawn => planAccountsFor m.planRows spawn.workerName)
      · rfl
      · exfalso
        have htrue := List.all_eq_true.mp hall (.liftedClosure enclosing ordinal) h
        have hfalse := closure_spawn_never_matches_plan_row m.planRows enclosing ordinal
        simp [WorkerOrigin.workerName, hfalse] at htrue
    simp [hnotall]

/-! ## 4. Positive controls and named-worker vs. closure contrast -/

private theorem reader_is_identifier : IsIdentifier "reader".toList := by
  intro c hc
  simp at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl <;> decide

private theorem worker_is_identifier : IsIdentifier "worker".toList := by
  intro c hc
  simp at hc
  rcases hc with rfl | rfl | rfl | rfl | rfl | rfl <;> decide

/-- A lexical `thread scope reader { ... }` worker on a pure epoch module is
    admitted by `lowerSourceEpoch`. -/
theorem named_worker_on_pure_epoch_admitted :
    lowerSourceEpoch
      { hasEpochScope := true
        members := [.lexicalWorker "reader".toList reader_is_identifier] } = .ok () :=
  rfl

/-- A named `fn worker(...)` matching its `thread scope worker { ... }` plan
    row on a composed epoch module is admitted by `lowerComposedEpoch`. -/
theorem named_worker_on_composed_epoch_admitted :
    lowerComposedEpoch
      { hasEpochScope := true
        hasConcurrencyChecked := true
        planRows := [⟨"worker".toList, worker_is_identifier⟩]
        ledgerSpawns := [.namedFn "worker".toList worker_is_identifier] } = .ok () :=
  rfl

/-- Direct contrast: on the same composed epoch module with the same plan row
    `worker`, spawning the named worker is admitted at both the driver gate and
    `lowerComposedEpoch`, whereas spawning a lifted closure `main#closure1` is
    refused fail-closed at `Q600` by both. -/
theorem named_vs_closure_epoch_contrast :
    let plan : List PlanRow := [⟨"worker".toList, worker_is_identifier⟩]
    let namedMod : ComposedEpochModule :=
      { hasEpochScope := true
        hasConcurrencyChecked := true
        planRows := plan
        ledgerSpawns := [.namedFn "worker".toList worker_is_identifier] }
    let closureMod : ComposedEpochModule :=
      { hasEpochScope := true
        hasConcurrencyChecked := true
        planRows := plan
        ledgerSpawns := [.liftedClosure "main".toList 1] }
    driverClosureGate .epochTasks false = .ok () ∧
    lowerComposedEpoch namedMod = .ok () ∧
    driverClosureGate .epochTasks true = .error "Q600" ∧
    lowerComposedEpoch closureMod = .error "Q600" := by
  refine ⟨rfl, rfl, rfl, ?_⟩
  exact closure_on_composed_epoch_refused
    { hasEpochScope := true
      hasConcurrencyChecked := true
      planRows := [⟨"worker".toList, worker_is_identifier⟩]
      ledgerSpawns := [.liftedClosure "main".toList 1] }
    "main".toList 1 (by simp)

end QCore.QrClosureEpochBoundary

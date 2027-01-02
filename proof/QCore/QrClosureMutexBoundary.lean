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
import QCore.Transferability

/-!
# Card `W48-QR-CLOSURE-MUTEX`: fail-closed refusal of closures on the mutex routes and `share … under M` captures

Formalizes the fail-closed conformance boundary for `W48-QR-CLOSURE-MUTEX`,
corresponding to:

* `crates/qcore-verification/src/driver/source_routes.rs` (`ClosureRule`,
  `CLOSURE_ON_MUTEX`, `source.task-mutex.v1`, `source.mutex.guard.v1`)
* `crates/qcore-verification/src/driver.rs` (`compile_elaborated_source`)
* `crates/qcore-frontend/src/source_mutex.rs` (`lower`)
* `crates/qcore-frontend/src/source_task_mutex.rs` (`selects_task_mutex_route`,
  `lower`, `plain_function`)
* `crates/qcore-frontend/src/source_tasks.rs` (`spawn_inputs`,
  `closure_parameter`)

## What is proved

1. **Driver closure policy on mutex routes**
   (`mutex_routes_refuse_closures`, `closure_on_mutex_route_never_hosts`):
   both `source.mutex.guard.v1` and `source.task-mutex.v1` carry
   `ClosurePolicy.refuses "Q600" "W48-QR-CLOSURE-MUTEX"` and never host
   closures.
2. **`Mode.shareUnderMutex` is outside closure capture discovery**
   (`shareUnderMutex_not_in_closureModes`,
   `closureKind_shareUnderMutex_never_admitted`):
   `Mode.shareUnderMutex` is not in `QCore.Closures.closureModes`, and for
   every `k : Kind`, `admitsCapture k .shareUnderMutex (closureKind k .shareUnderMutex) = none`.
   Closure parameter discovery can never produce a valid `shared<Buffer>`
   (`Kind.mutexShare`) parameter for a `share … under M` capture.
3. **Fail-closed frontend lowering across all three concurrency routes**
   (`closure_on_source_mutex_refused`,
   `closure_on_source_task_mutex_refused`,
   `closure_with_shareUnderMutex_refused_everywhere`):
   * `source.mutex.guard.v1` refuses every `spawn` (named or closure) because
     its child form is a lexical `thread scope` block.
   * `source.task-mutex.v1` refuses every lifted closure (including empty `||`
     and `|share … under M|`) via `plain_function`, which requires a named
     `fn NAME(...)` header.
   * `source_tasks` refuses every `share … under M` capture at `spawn_inputs`
     before closure parameter discovery or the transferability judgment.
   Hence a closure capturing `share … under M` is refused fail-closed across
   every frontend route.
4. **Positive controls and contrast**
   (`named_worker_on_task_mutex_admitted`,
   `lexical_scope_on_source_mutex_admitted`,
   `named_vs_closure_contrast`):
   a named worker function (`fn worker(p: shared<Buffer>) -> unit`) spawned
   with `share … under M` succeeds on `source.task-mutex.v1`, and a lexical
   `thread scope NAME share PLACE under MUTEX { ... }` succeeds on
   `source.mutex.guard.v1`, while replacing the named worker with a lifted
   closure carrying the identical capture list is refused fail-closed.
-/

namespace QCore.QrClosureMutexBoundary

open QCore.Transferability
open QCore.Closures

/-! ## 1. Driver closure policy on mutex routes -/

/-- Source routes relevant to the closure/mutex boundary, mirroring
    `crates/qcore-verification/src/driver/source_routes.rs`. -/
inductive SourceRoute where
  | bitfieldConcurrency
  | epoch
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
  | .taskMutex => .refuses "Q600" "W48-QR-CLOSURE-MUTEX"
  | .mutexGuard => .refuses "Q600" "W48-QR-CLOSURE-MUTEX"
  | .epoch => .refuses "Q600" "W48-QR-CLOSURE-EPOCH"
  | .ffi => .refuses "Q600" "W48-QR-TASK-FFI-STRUCT-WORKER"

/-- Both mutex routes refuse closures at `Q600` naming `W48-QR-CLOSURE-MUTEX`. -/
theorem mutex_routes_refuse_closures :
    routeClosurePolicy .mutexGuard = .refuses "Q600" "W48-QR-CLOSURE-MUTEX" ∧
    routeClosurePolicy .taskMutex = .refuses "Q600" "W48-QR-CLOSURE-MUTEX" := by
  decide

/-- Neither mutex route hosts closures. -/
theorem closure_on_mutex_route_never_hosts (r : SourceRoute)
    (hr : r = .mutexGuard ∨ r = .taskMutex) :
    routeClosurePolicy r ≠ .hosts := by
  rcases hr with rfl | rfl <;> decide

/-! ## 2. `share … under M` is outside closure capture modes -/

/-- `Mode.shareUnderMutex` is not among the closure capture modes modelled by
    `QCore.Closures`. -/
theorem shareUnderMutex_not_in_closureModes :
    Mode.shareUnderMutex ∉ closureModes := by
  decide

/-- Over the entire `Kind` vocabulary, `closureKind k .shareUnderMutex` is
    never admitted by `admitsCapture k .shareUnderMutex`:
    `closureKind` leaves `shareUnderMutex` as the identity on `Kind`, whereas
    `admitsCapture` requires `.mutexShare` for `.ownedBuffer` /
    `.protectedResource` and refuses `.mutexShare` itself as a source kind. -/
theorem closureKind_shareUnderMutex_never_admitted (k : Kind) :
    admitsCapture k .shareUnderMutex (closureKind k .shareUnderMutex) = none := by
  cases k <;> decide

/-- In particular, an `OwnedBuffer` or `ProtectedResource` cannot be lifted to
    `Kind.mutexShare` by `closureKind`. -/
theorem closureKind_shareUnderMutex_never_delivers_mutexShare :
    closureKind .ownedBuffer .shareUnderMutex ≠ .mutexShare ∧
    closureKind .protectedResource .shareUnderMutex ≠ .mutexShare := by
  decide

/-- By contrast, a named worker declaring `shared<Buffer>` (`Kind.mutexShare`)
    is admitted by the transferability judgment for an `OwnedBuffer` under
    `Mode.shareUnderMutex`. -/
theorem named_worker_shareUnderMutex_admitted_by_judgment :
    admitsCapture .ownedBuffer .shareUnderMutex .mutexShare =
      some (.shareUnderMutex .checkedMutex) := by
  decide

/-! ## 3. Frontend lowering boundary across the three concurrency routes -/

/-- Whether a spawned worker is a named `fn NAME(...)` declaration or a
    parser-lifted closure (`ENCLOSING#closureN`). -/
inductive WorkerKind where
  | namedFn
  | liftedClosure
  deriving DecidableEq, Repr

/-- A child concurrency construct inside a module. -/
inductive ChildForm where
  /-- Lexical `thread scope NAME [share PLACE under MUTEX] { ... }` block. -/
  | lexicalMutexScope
  /-- `spawn SCOPE WORKER(captures)` or `spawn SCOPE |captures| -> T { ... }`. -/
  | spawnWorker (worker : WorkerKind) (captures : List Mode)
  deriving DecidableEq, Repr

/-- Abstract module shape fed to the three frontend lowerings. -/
structure ConcurrencyModule where
  hasMutexGen : Bool
  children : List ChildForm
  deriving DecidableEq, Repr

/-- Outcome of a frontend lowering: `ok ()` (admitted) or `error code` (refused). -/
abbrev LowerResult := Except String Unit

/-- `source_mutex.rs` (`source.mutex.guard.v1`): requires a mutex generation
    and admits lexical child scopes only; any `spawn` (named or closure) is
    refused at `Q600`. -/
def lowerSourceMutex (m : ConcurrencyModule) : LowerResult :=
  if !m.hasMutexGen then
    .error "Q600"
  else if m.children.any (fun c => match c with | .spawnWorker _ _ => true | .lexicalMutexScope => false) then
    .error "Q600"
  else
    .ok ()

/-- `source_task_mutex.rs` (`source.task-mutex.v1`): requires a mutex
    generation, at least one spawn, every worker to be a plain named function
    (`plain_function` refuses every lifted closure), and every capture to be
    `Mode.shareUnderMutex` admitted into `Kind.mutexShare`. -/
def lowerSourceTaskMutex (m : ConcurrencyModule) : LowerResult :=
  if !m.hasMutexGen then
    .error "Q600"
  else
    let allValid := m.children.all fun c =>
      match c with
      | .lexicalMutexScope => false
      | .spawnWorker .liftedClosure _ => false
      | .spawnWorker .namedFn captures =>
        captures.all fun mode =>
          match mode with
          | .shareUnderMutex =>
            (admitsCapture .ownedBuffer .shareUnderMutex .mutexShare).isSome
          | _ => false
    let hasSpawn := m.children.any fun c =>
      match c with
      | .spawnWorker _ _ => true
      | .lexicalMutexScope => false
    if hasSpawn && allValid then .ok () else .error "Q600"

/-- `source_tasks.rs` (scoped-task route): `spawn_inputs` refuses any
    `Mode.shareUnderMutex` capture at `Q600` before closure discovery or the
    transferability judgment; lexical mutex scopes are outside the route. -/
def lowerSourceTasks (m : ConcurrencyModule) : LowerResult :=
  if m.hasMutexGen then
    .error "Q600"
  else
    let hasInvalid := m.children.any fun c =>
      match c with
      | .lexicalMutexScope => true
      | .spawnWorker _ captures => captures.any (· == .shareUnderMutex)
    if hasInvalid then .error "Q600" else .ok ()

/-- Any module containing a lifted closure is refused by `lowerSourceMutex`. -/
theorem closure_on_source_mutex_refused (m : ConcurrencyModule) (captures : List Mode)
    (h : ChildForm.spawnWorker .liftedClosure captures ∈ m.children) :
    lowerSourceMutex m = .error "Q600" := by
  unfold lowerSourceMutex
  cases hm : m.hasMutexGen
  · rfl
  · have hany : m.children.any (fun c => match c with | .spawnWorker _ _ => true | .lexicalMutexScope => false) = true :=
      List.any_eq_true.mpr ⟨.spawnWorker .liftedClosure captures, h, rfl⟩
    simp [hany]

/-- Any module containing a lifted closure (including zero-capture `||` or
    `|share … under M|`) is refused by `lowerSourceTaskMutex`. -/
theorem closure_on_source_task_mutex_refused (m : ConcurrencyModule) (captures : List Mode)
    (h : ChildForm.spawnWorker .liftedClosure captures ∈ m.children) :
    lowerSourceTaskMutex m = .error "Q600" := by
  unfold lowerSourceTaskMutex
  cases hm : m.hasMutexGen
  · rfl
  · have hnotall :
        (m.children.all fun c =>
          match c with
          | .lexicalMutexScope => false
          | .spawnWorker .liftedClosure _ => false
          | .spawnWorker .namedFn cs =>
            cs.all fun mode =>
              match mode with
              | .shareUnderMutex => (admitsCapture .ownedBuffer .shareUnderMutex .mutexShare).isSome
              | _ => false) = false := by
      cases hall : (m.children.all fun c =>
          match c with
          | .lexicalMutexScope => false
          | .spawnWorker .liftedClosure _ => false
          | .spawnWorker .namedFn cs =>
            cs.all fun mode =>
              match mode with
              | .shareUnderMutex => (admitsCapture .ownedBuffer .shareUnderMutex .mutexShare).isSome
              | _ => false)
      · rfl
      · exfalso
        have hfalse := List.all_eq_true.mp hall (.spawnWorker .liftedClosure captures) h
        simp at hfalse
    simp [hnotall]

/-- A closure capturing `Mode.shareUnderMutex` is refused fail-closed across
    every frontend concurrency route (`source_mutex`, `source_task_mutex`, and
    `source_tasks`). -/
theorem closure_with_shareUnderMutex_refused_everywhere (m : ConcurrencyModule)
    (captures : List Mode)
    (hchild : ChildForm.spawnWorker .liftedClosure captures ∈ m.children)
    (hshare : Mode.shareUnderMutex ∈ captures) :
    lowerSourceMutex m = .error "Q600" ∧
    lowerSourceTaskMutex m = .error "Q600" ∧
    lowerSourceTasks m = .error "Q600" := by
  refine ⟨closure_on_source_mutex_refused m captures hchild,
          closure_on_source_task_mutex_refused m captures hchild, ?_⟩
  unfold lowerSourceTasks
  cases hm : m.hasMutexGen
  · have hcap : captures.any (· == .shareUnderMutex) = true :=
      List.any_eq_true.mpr ⟨.shareUnderMutex, hshare, rfl⟩
    have hany :
        (m.children.any fun c =>
          match c with
          | .lexicalMutexScope => true
          | .spawnWorker _ cs => cs.any (· == .shareUnderMutex)) = true :=
      List.any_eq_true.mpr ⟨.spawnWorker .liftedClosure captures, hchild, hcap⟩
    simp [hany]
  · rfl

/-! ## 4. Positive controls and named-worker vs. closure contrast -/

/-- A named worker spawning with `share … under M` on a mutex-declaring module
    is admitted by `lowerSourceTaskMutex`. -/
theorem named_worker_on_task_mutex_admitted :
    lowerSourceTaskMutex
      { hasMutexGen := true
        children := [.spawnWorker .namedFn [.shareUnderMutex]] } = .ok () :=
  rfl

/-- A lexical `thread scope NAME share PLACE under MUTEX { ... }` on a
    mutex-declaring module is admitted by `lowerSourceMutex`. -/
theorem lexical_scope_on_source_mutex_admitted :
    lowerSourceMutex
      { hasMutexGen := true
        children := [.lexicalMutexScope] } = .ok () :=
  rfl

/-- Direct contrast: on the same mutex-declaring module with the same
    `[.shareUnderMutex]` capture list, a named worker is admitted on
    `source.task-mutex.v1` while a lifted closure is refused at `Q600` on both
    mutex routes. -/
theorem named_vs_closure_contrast :
    let namedMod : ConcurrencyModule :=
      { hasMutexGen := true, children := [.spawnWorker .namedFn [.shareUnderMutex]] }
    let closureMod : ConcurrencyModule :=
      { hasMutexGen := true, children := [.spawnWorker .liftedClosure [.shareUnderMutex]] }
    lowerSourceTaskMutex namedMod = .ok () ∧
    lowerSourceTaskMutex closureMod = .error "Q600" ∧
    lowerSourceMutex closureMod = .error "Q600" :=
  ⟨rfl, rfl, rfl⟩

end QCore.QrClosureMutexBoundary

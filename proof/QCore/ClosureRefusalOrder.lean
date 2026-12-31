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
# Closure First-Refusal Order

Card **W48-QR-CLOSURE-FIRST-REFUSAL-ORDER** (follow-on to `W48-QR-CLOSURES`):
deciding a closure's parameter types by pre-scanning the bindings in scope at
its `spawn` site without aborting on earlier statement refusals in the
enclosing function, so the desugared hidden worker is lowered before its
enclosing function — matching the hand-written worker twin's first-refusal
order on doubly-refused modules while keeping every admitted program
twin-identical and failing closed whenever a capture's type cannot be
determined.

This module models the lowering pipeline in
`crates/qcore-frontend/src/source_tasks.rs` (`discover_closures_in_block`,
`record_closure_discovery`, and the worker-first lowering loop).

## What is proved

* **Exact environment agreement on admitted prefixes**
  (`prescanMatchesExactEnvOnAdmittedPrefix`): when every statement before the
  `spawn` site succeeds, the resilient pre-scan computes the exact same
  binding environment as normal lowering.
* **Exact outcome and first-refusal parity with the hand-written twin**
  (`workerFirstMatchesTwinEveryOutcome`, `workerFirstOutcomeCases`): whenever
  the pre-scan determines the closure's parameter types matching the twin's,
  worker-first closure lowering produces the exact same `Except` result as
  lowering the hand-written twin across all four combinations of
  `(worker ok/err, enclosing ok/err)`.
* **Doubly-refused modules report the worker's refusal first**
  (`doublyRefusedReportsWorkerFirst`, `legacyVsWorkerFirstWitness`): when an
  enclosing function refuses before `spawn` AND the closure body also refuses,
  worker-first lowering reports the worker's refusal first (matching the twin),
  strictly improving on legacy aborting discovery.
* **Admitted modules remain admitted with identical semantics**
  (`admittedModulesRemainIdentical`, `admittedMatchesLegacyAndTwin`).
* **Fail-closed on undeterminable captures**
  (`undeterminableCaptureFailsClosed`): if any capture's type cannot be
  determined at the spawn site, lowering never returns `ok`.
-/

namespace QCore.ClosureRefusalOrder

open QCore.Transferability
open QCore.Closures

/-- A binding environment mapping variable names to their crossing types. -/
abbrev Env := List (String × Crossing)

/-- Look up the innermost binding of `name` in `env`. -/
def lookupEnv (env : Env) (name : String) : Option Crossing :=
  match env with
  | [] => none
  | (k, v) :: rest => if k = name then some v else lookupEnv rest name

/-- A single statement in the enclosing function preceding a closure's `spawn`.
- `okBind name ty`: a succeeding statement that binds `name : ty`.
- `okEffect`: a succeeding statement that binds nothing.
- `refuseWithType err name ty`: a statement that refuses with `err` during
  lowering, yet carries a syntactic/declared type `ty` for `name` (such as an
  annotated `let x: T = bad;` or `let b = qcore_buffer_new(7)?;` without
  `alloc`).
- `refuseNoBind err`: a statement that refuses with `err` and binds no usable
  type (such as `drop x;` on a scalar, or an unannotated failing `let`). -/
inductive PrefixStmt (E : Type) where
  | okBind (name : String) (ty : Crossing)
  | okEffect
  | refuseWithType (err : E) (name : String) (ty : Crossing)
  | refuseNoBind (err : E)
  deriving Repr, DecidableEq

/-- Whether a prefix statement succeeds without refusal. -/
def PrefixStmt.isOk {E : Type} : PrefixStmt E → Bool
  | .okBind _ _ => true
  | .okEffect => true
  | .refuseWithType _ _ _ => false
  | .refuseNoBind _ => false

/-- Normal (aborting) prefix lowering: stops at the first statement refusal. -/
def exactPrefixEnv {E : Type} : List (PrefixStmt E) → Env → Except E Env
  | [], env => .ok env
  | .okBind name ty :: rest, env => exactPrefixEnv rest ((name, ty) :: env)
  | .okEffect :: rest, env => exactPrefixEnv rest env
  | .refuseWithType err _ _ :: _, _ => .error err
  | .refuseNoBind err :: _, _ => .error err

/-- Resilient spawn-site pre-scan (`discover_closures_in_block`): walks every
preceding statement without aborting on refusals, recording every binding whose
type is known. -/
def prescanPrefixEnv {E : Type} : List (PrefixStmt E) → Env → Env
  | [], env => env
  | .okBind name ty :: rest, env => prescanPrefixEnv rest ((name, ty) :: env)
  | .okEffect :: rest, env => prescanPrefixEnv rest env
  | .refuseWithType _ name ty :: rest, env => prescanPrefixEnv rest ((name, ty) :: env)
  | .refuseNoBind _ :: rest, env => prescanPrefixEnv rest env

/-- A single closure capture: place name and capture mode. -/
structure CaptureSpec where
  name : String
  mode : Mode
  deriving Repr, DecidableEq

/-- Decide the closure worker's parameter list from the environment at the
spawn site. Returns `none` if any captured name has no determinable type in
`env`. -/
def decideParams (env : Env) : List CaptureSpec → Option (List Crossing)
  | [] => some []
  | c :: rest => do
    let place ← lookupEnv env c.name
    let tail ← decideParams env rest
    pure (closureParameter place c.mode :: tail)

/-- Hand-written twin lowering: the worker is declared first with explicit
parameters `twinParams`, so it is lowered before the enclosing function. -/
def lowerTwin {E W IR : Type}
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (twinParams : List Crossing) : Except E (W × IR) :=
  match lowerWorker twinParams with
  | .error err => .error err
  | .ok w =>
    match lowerEnclosing with
    | .error err => .error err
    | .ok e => .ok (w, e)

/-- Legacy closure lowering (`W48-QR-CLOSURES` before this card): lowers the
enclosing prefix first to reach the spawn site and discover parameters; an
earlier refusal in the prefix aborts before the worker is lowered. -/
def lowerClosureLegacy {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E) : Except E (W × IR) :=
  match exactPrefixEnv prefixStmts initialEnv with
  | .error err => .error err
  | .ok env =>
    match decideParams env captures with
    | none => .error undecidedErr
    | some params => lowerTwin lowerWorker lowerEnclosing params

/-- Worker-first closure lowering with spawn-site pre-scan
(`W48-QR-CLOSURE-FIRST-REFUSAL-ORDER`): pre-scans the enclosing prefix without
stopping at earlier refusals to decide the closure's parameter types; when
every capture is determinable, lowers the hidden worker BEFORE the enclosing
function (matching `lowerTwin`); otherwise fails closed without ever admitting
the module. -/
def lowerClosureWorkerFirst {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E) : Except E (W × IR) :=
  let env := prescanPrefixEnv prefixStmts initialEnv
  match decideParams env captures with
  | some params => lowerTwin lowerWorker lowerEnclosing params
  | none =>
    match lowerEnclosing with
    | .error err => .error err
    | .ok _ => .error undecidedErr

/-! ## Soundness and parity theorems -/

/-- When every statement before the spawn site succeeds, the resilient pre-scan
produces the exact same environment as normal lowering. -/
theorem prescanMatchesExactEnvOnAdmittedPrefix {E : Type}
    (stmts : List (PrefixStmt E)) (env : Env)
    (allOk : ∀ s ∈ stmts, s.isOk = true) :
    exactPrefixEnv stmts env = .ok (prescanPrefixEnv stmts env) := by
  induction stmts generalizing env with
  | nil => rfl
  | cons s rest ih =>
    have hs : s.isOk = true := allOk s (List.mem_cons_self ..)
    have hrest : ∀ x ∈ rest, x.isOk = true := fun x hx =>
      allOk x (List.mem_cons_of_mem _ hx)
    cases s with
    | okBind name ty =>
      exact ih ((name, ty) :: env) hrest
    | okEffect =>
      exact ih env hrest
    | refuseWithType _ _ _ =>
      simp [PrefixStmt.isOk] at hs
    | refuseNoBind _ =>
      simp [PrefixStmt.isOk] at hs

/-- **Main parity theorem.** Whenever the spawn-site pre-scan decides the
closure's parameter types `params`, worker-first closure lowering returns the
exact same result (admitted IR pair or exact first refusal) as lowering the
hand-written twin — across every combination of `(worker ok/err, enclosing
ok/err)`. -/
theorem workerFirstMatchesTwinEveryOutcome {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E)
    (params : List Crossing)
    (hDecided : decideParams (prescanPrefixEnv prefixStmts initialEnv) captures = some params) :
    lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
      lowerTwin lowerWorker lowerEnclosing params := by
  simp [lowerClosureWorkerFirst, lowerTwin, hDecided]

/-- Explicit 4-way case split of `workerFirstMatchesTwinEveryOutcome`:
1. `(ok w, ok e)` → `ok (w, e)`
2. `(ok w, error ee)` → `error ee`
3. `(error ew, ok e)` → `error ew`
4. `(error ew, error ee)` → `error ew` (worker refusal first, matching the twin) -/
theorem workerFirstOutcomeCases {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E)
    (params : List Crossing)
    (hDecided : decideParams (prescanPrefixEnv prefixStmts initialEnv) captures = some params) :
    (∀ w e, lowerWorker params = .ok w → lowerEnclosing = .ok e →
      lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
        .ok (w, e)) ∧
    (∀ w ee, lowerWorker params = .ok w → lowerEnclosing = .error ee →
      lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
        .error ee) ∧
    (∀ ew e, lowerWorker params = .error ew → lowerEnclosing = .ok e →
      lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
        .error ew) ∧
    (∀ ew ee, lowerWorker params = .error ew → lowerEnclosing = .error ee →
      lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
        .error ew) := by
  have hEq := workerFirstMatchesTwinEveryOutcome prefixStmts initialEnv captures
    lowerWorker lowerEnclosing undecidedErr params hDecided
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro w e hw he; rw [hEq]; simp [lowerTwin, hw, he]
  · intro w ee hw he; rw [hEq]; simp [lowerTwin, hw, he]
  · intro ew e hw _; rw [hEq]; simp [lowerTwin, hw]
  · intro ew ee hw _; rw [hEq]; simp [lowerTwin, hw]

/-- On a doubly-refused module where the worker refuses with `ew` and the
enclosing function refuses with `ee`, worker-first lowering reports `ew` first,
identical to `lowerTwin`. -/
theorem doublyRefusedReportsWorkerFirst {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr ew ee : E)
    (params : List Crossing)
    (hDecided : decideParams (prescanPrefixEnv prefixStmts initialEnv) captures = some params)
    (hWorkerErr : lowerWorker params = .error ew)
    (_hEnclosingErr : lowerEnclosing = .error ee) :
    lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
      .error ew ∧
    lowerTwin lowerWorker lowerEnclosing params = .error ew := by
  have hEq := workerFirstMatchesTwinEveryOutcome prefixStmts initialEnv captures
    lowerWorker lowerEnclosing undecidedErr params hDecided
  rw [hEq]
  simp [lowerTwin, hWorkerErr]

/-- Every admitted module (all prefix statements succeed, captures are decided,
worker and enclosing both succeed) remains admitted with identical semantics to
both the hand-written twin and legacy closure lowering. -/
theorem admittedModulesRemainIdentical {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E)
    (params : List Crossing)
    (w : W) (e : IR)
    (allOk : ∀ s ∈ prefixStmts, s.isOk = true)
    (hDecided : decideParams (prescanPrefixEnv prefixStmts initialEnv) captures = some params)
    (hWorkerOk : lowerWorker params = .ok w)
    (hEnclosingOk : lowerEnclosing = .ok e) :
    lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
      .ok (w, e) ∧
    lowerClosureLegacy prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr =
      .ok (w, e) ∧
    lowerTwin lowerWorker lowerEnclosing params = .ok (w, e) := by
  have hExact := prescanMatchesExactEnvOnAdmittedPrefix prefixStmts initialEnv allOk
  simp [lowerClosureWorkerFirst, lowerClosureLegacy, lowerTwin,
    hExact, hDecided, hWorkerOk, hEnclosingOk]

/-- **Fail-closed on undeterminable captures.** If any capture's type cannot be
determined by the spawn-site pre-scan, `lowerClosureWorkerFirst` never returns
`ok` (it always refuses). -/
theorem undeterminableCaptureFailsClosed {E W IR : Type}
    (prefixStmts : List (PrefixStmt E))
    (initialEnv : Env)
    (captures : List CaptureSpec)
    (lowerWorker : List Crossing → Except E W)
    (lowerEnclosing : Except E IR)
    (undecidedErr : E)
    (hUndecided : decideParams (prescanPrefixEnv prefixStmts initialEnv) captures = none) :
    ∀ res,
      lowerClosureWorkerFirst prefixStmts initialEnv captures lowerWorker lowerEnclosing undecidedErr ≠
        .ok res := by
  intro res
  simp only [lowerClosureWorkerFirst, hUndecided]
  cases lowerEnclosing <;> simp

/-- **Concrete witness (non-vacuity).** A doubly-refused module with
`let x = 42; drop x;` before `spawn s |copy x| -> i32 { return true; }`:
worker-first lowering matches the hand-written twin (`"worker_refusal"`), while
legacy lowering reported `"enclosing_refusal"`. -/
theorem legacyVsWorkerFirstWitness :
    let prefixStmts : List (PrefixStmt String) :=
      [.okBind "x" (.kind .i32), .refuseNoBind "enclosing_refusal"]
    let captures : List CaptureSpec := [⟨"x", .copy⟩]
    let lowerWorker : List Crossing → Except String Unit := fun _ => .error "worker_refusal"
    let lowerEnclosing : Except String Unit := .error "enclosing_refusal"
    lowerClosureWorkerFirst prefixStmts [] captures lowerWorker lowerEnclosing "undecided" =
      .error "worker_refusal" ∧
    lowerTwin lowerWorker lowerEnclosing [.kind .i32] =
      .error "worker_refusal" ∧
    lowerClosureLegacy prefixStmts [] captures lowerWorker lowerEnclosing "undecided" =
      .error "enclosing_refusal" :=
  ⟨rfl, rfl, rfl⟩

end QCore.ClosureRefusalOrder

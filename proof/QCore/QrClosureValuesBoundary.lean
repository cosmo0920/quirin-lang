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
# Card `W48-QR-CLOSURE-VALUES`: fail-closed refusal of closures as values

Formalizes the fail-closed conformance boundary for `W48-QR-CLOSURE-VALUES`
(implemented grammars §G02a, §G02v; `docs/reviews/r0_3/acceptance_matrix.json`),
corresponding to:

* `crates/qcore-frontend/src/frontend_tasks.rs` (`is_closure_head`,
  `find_closures`, `parse_task`, `parse_captures`)
* `crates/qcore-frontend/src/pipe.rs` (`check_source_operators`, `closure_bar`,
  `capture_list_shape`)

## Boundary summary

In `.qr` source, a closure (`|CAPTURES| -> TYPE [effects { ... }] { BODY }` or
`|| -> TYPE [effects { ... }] { BODY }`) is a **spawn target only**:
`spawn SCOPE |CAPTURES| -> TYPE [effects { ... }] { BODY }`.
`find_closures` lifts a closure into a hidden named worker (`enclosing#closureN`)
if and only if `is_closure_head` sees `spawn SCOPE` directly before `|` or `||`.
In every closure-as-value position, the closure is never lifted and is rejected
fail-closed:

1. **Stored in a `let` binding** (`let c = |copy x| -> i32 { return x; };`):
   not a closure head, bars are not `closure_bar`, rejected at `Q038` by
   `check_source_operators`.
2. **Passed as a named-worker spawn argument**
   (`spawn s w(|copy x| -> i32 { return x; })?`): rejected at parse time
   (`Q000`) by `parse_captures`.
3. **Passed as a regular function call argument**
   (`f(|copy x| -> i32 { return x; })`): not a closure head, rejected at `Q038`
   by `check_source_operators`.
4. **Returned as a value** (`return |copy x| -> i32 { return x; };`):
   not a closure head, rejected at `Q038` by `check_source_operators`.
5. **Called directly** (`(|copy x| -> i32 { return x; })()`,
   `|copy x| -> i32 { return x; }()`): not a closure head, rejected at `Q038`
   by `check_source_operators`.
6. **Parenthesized after `spawn SCOPE`**
   (`spawn s (|copy x| -> i32 { return x; })?`): not a closure head, rejected
   at parse time (`Q000`) by `parse_task`.

## What is proved

* **Exact head characterization.** `isClosureHead` holds if and only if the
  syntactic position is `.spawnTarget` (`isClosureHead_iff_spawnTarget`).
* **Fail-closed value-position refusal.** Every closure-as-value position is
  refused with its exact diagnostic code (`Q000` or `Q038`) for both
  non-empty and empty capture lists (`value_position_always_refused`,
  `let_binding_refused_Q038`, `worker_call_arg_refused_Q000`,
  `function_call_arg_refused_Q038`, `return_value_refused_Q038`,
  `direct_call_refused_Q038`, `parenthesized_spawn_target_refused_Q000`).
* **No lowering outside `spawnTarget`.** Combined with `QCore.Closures`, no
  non-spawn position ever lowers to a transfer (`non_spawn_never_lowered`),
  while `.spawnTarget` delegates directly to `QCore.Transferability.admits`
  (`spawn_target_delegates_to_transfer_judgment`).
* **Positive controls and contrast.** Direct `spawn` targets with `copy`
  scalar, `move` owned buffer, and empty capture list `||` are admitted
  (`spawn_target_copy_scalar_admitted`, `spawn_target_move_owned_buffer_admitted`,
  `spawn_target_empty_captures_admitted`, `spawn_vs_value_contrast`).
-/

namespace QCore.QrClosureValuesBoundary

open QCore.Transferability
open QCore.Closures

/-! ## 1. Syntactic positions and closure forms -/

/-- The syntactic positions where a `.qr` closure literal may appear. -/
inductive ClosurePosition where
  /-- Directly after `spawn SCOPE`: the only admitted position. -/
  | spawnTarget
  /-- Stored in a binding: `let c = |...| -> T { ... };`. -/
  | letBinding
  /-- Passed to a named worker in `spawn SCOPE worker(|...| -> T { ... })`. -/
  | workerCallArg
  /-- Passed as an argument to an ordinary function `f(|...| -> T { ... })`. -/
  | functionCallArg
  /-- Returned from a function: `return |...| -> T { ... };`. -/
  | returnValue
  /-- Invoked directly: `(|...| -> T { ... })()` or `|...| -> T { ... }()`. -/
  | directCall
  /-- Parenthesized after `spawn SCOPE`: `spawn SCOPE (|...| -> T { ... })`. -/
  | parenthesizedSpawnTarget
  deriving DecidableEq, Repr

/-- Every closure position in the boundary model. -/
def allPositions : List ClosurePosition :=
  [ .spawnTarget
  , .letBinding
  , .workerCallArg
  , .functionCallArg
  , .returnValue
  , .directCall
  , .parenthesizedSpawnTarget
  ]

/-- Whether a position treats the closure as a first-class value rather than a
    direct `spawn SCOPE` target. -/
def isValuePosition : ClosurePosition → Bool
  | .spawnTarget => false
  | .letBinding => true
  | .workerCallArg => true
  | .functionCallArg => true
  | .returnValue => true
  | .directCall => true
  | .parenthesizedSpawnTarget => true

/-- The two syntactic capture-list spellings of a `.qr` closure. -/
inductive ClosureForm where
  /-- Explicit non-empty capture list `|copy x, ...| -> T { ... }`. -/
  | withCaptures
  /-- Empty capture list `|| -> T { ... }`. -/
  | emptyCaptures
  deriving DecidableEq, Repr

/-- Every closure capture-list form in the boundary model. -/
def allForms : List ClosureForm := [.withCaptures, .emptyCaptures]

/-- The frontend diagnostic code issued on a closure-as-value refusal. -/
inductive ClosureDiagnosticCode where
  /-- Parse-time refusal in `frontend_tasks.rs` (`parse_captures` / `parse_task`). -/
  | Q000
  /-- Operator-gate refusal in `pipe.rs` (`check_source_operators`). -/
  | Q038
  deriving DecidableEq, Repr

/-- Outcome of the frontend closure-position gate. -/
inductive ClosureGateOutcome where
  /-- Lifted by `find_closures` into a hidden worker at its `spawn` site. -/
  | admitLiftedSpawn
  /-- Rejected fail-closed without lifting. -/
  | refuse (code : ClosureDiagnosticCode)
  deriving DecidableEq, Repr

/-! ## 2. Frontend gate transcription -/

/-- Mirrors `is_closure_head` in `crates/qcore-frontend/src/frontend_tasks.rs`:
    only a closure immediately following `spawn SCOPE` is recognized and lifted. -/
def isClosureHead : ClosurePosition → Bool
  | .spawnTarget => true
  | _ => false

/-- Mirrors the combined parser (`frontend_tasks.rs`) and operator gate
    (`pipe.rs::check_source_operators`) decision on each closure position. -/
def evaluateClosurePosition (pos : ClosurePosition) (_form : ClosureForm) : ClosureGateOutcome :=
  match pos with
  | .spawnTarget => .admitLiftedSpawn
  | .workerCallArg => .refuse .Q000
  | .parenthesizedSpawnTarget => .refuse .Q000
  | .letBinding => .refuse .Q038
  | .functionCallArg => .refuse .Q038
  | .returnValue => .refuse .Q038
  | .directCall => .refuse .Q038

/-- Combined position gate and `QCore.Closures` capture-transfer admission:
    a closure capture lowers to a transfer only when the closure stands in an
    admitted `spawnTarget` position and its capture passes `admitsCapture`
    with `closureKind`. -/
def evaluateClosureSpawn
    (pos : ClosurePosition) (form : ClosureForm) (place : Kind) (mode : Mode) : Option Transfer :=
  match evaluateClosurePosition pos form with
  | .admitLiftedSpawn => admitsCapture place mode (closureKind place mode)
  | .refuse _ => none

/-! ## 3. Boundary theorems -/

/-- `isClosureHead` holds if and only if the position is `.spawnTarget`. -/
theorem isClosureHead_iff_spawnTarget (pos : ClosurePosition) :
    isClosureHead pos = true ↔ pos = .spawnTarget := by
  cases pos <;> decide

/-- A closure is admitted and lifted if and only if it is a direct
    `.spawnTarget`. -/
theorem admit_iff_spawnTarget (pos : ClosurePosition) (form : ClosureForm) :
    evaluateClosurePosition pos form = .admitLiftedSpawn ↔ pos = .spawnTarget := by
  cases pos <;> cases form <;> decide

/-- `isValuePosition` is the exact complement of `isClosureHead`. -/
theorem isValuePosition_iff_not_closureHead (pos : ClosurePosition) :
    isValuePosition pos = true ↔ isClosureHead pos = false := by
  cases pos <;> decide

/-- Every closure-as-value position is refused fail-closed with a named
    diagnostic code (`Q000` or `Q038`). -/
theorem value_position_always_refused (pos : ClosurePosition) (form : ClosureForm)
    (h : isValuePosition pos = true) :
    ∃ code, evaluateClosurePosition pos form = .refuse code := by
  cases pos <;> cases form <;> simp_all [isValuePosition, evaluateClosurePosition]

/-- Storing a closure in a `let` binding refuses fail-closed at `Q038`. -/
theorem let_binding_refused_Q038 (form : ClosureForm) :
    evaluateClosurePosition .letBinding form = .refuse .Q038 := by
  cases form <;> rfl

/-- Passing a closure as an argument to a named worker refuses fail-closed at
    parse time (`Q000`). -/
theorem worker_call_arg_refused_Q000 (form : ClosureForm) :
    evaluateClosurePosition .workerCallArg form = .refuse .Q000 := by
  cases form <;> rfl

/-- Passing a closure as an argument to an ordinary function refuses
    fail-closed at `Q038`. -/
theorem function_call_arg_refused_Q038 (form : ClosureForm) :
    evaluateClosurePosition .functionCallArg form = .refuse .Q038 := by
  cases form <;> rfl

/-- Returning a closure from a function refuses fail-closed at `Q038`. -/
theorem return_value_refused_Q038 (form : ClosureForm) :
    evaluateClosurePosition .returnValue form = .refuse .Q038 := by
  cases form <;> rfl

/-- Invoking a closure directly refuses fail-closed at `Q038`. -/
theorem direct_call_refused_Q038 (form : ClosureForm) :
    evaluateClosurePosition .directCall form = .refuse .Q038 := by
  cases form <;> rfl

/-- Parenthesizing a closure after `spawn SCOPE` refuses fail-closed at parse
    time (`Q000`). -/
theorem parenthesized_spawn_target_refused_Q000 (form : ClosureForm) :
    evaluateClosurePosition .parenthesizedSpawnTarget form = .refuse .Q000 := by
  cases form <;> rfl

/-- No non-spawn position ever lowers to a capture transfer, regardless of
    place kind or capture mode. -/
theorem non_spawn_never_lowered (pos : ClosurePosition) (form : ClosureForm)
    (place : Kind) (mode : Mode) (h : pos ≠ .spawnTarget) :
    evaluateClosureSpawn pos form place mode = none := by
  cases pos
  · exact absurd rfl h
  · rfl
  · rfl
  · rfl
  · rfl
  · rfl
  · rfl

/-- At an admitted `.spawnTarget`, capture lowering coincides with
    `QCore.Transferability.admits` via `QCore.Closures`. -/
theorem spawn_target_delegates_to_transfer_judgment (form : ClosureForm)
    (place : Kind) (mode : Mode)
    (hp : place ∈ allKinds) (hm : mode ∈ closureModes) :
    evaluateClosureSpawn .spawnTarget form place mode = admits place mode := by
  simpa [evaluateClosureSpawn, evaluateClosurePosition] using
    flatClosureAdmissionIsTheKindJudgment place hp mode hm

/-! ## 4. Positive controls and boundary contrast -/

/-- Positive control: a closure directly in `spawn SCOPE` with `copy` of an
    `i32` scalar is admitted with `.duplicate` transfer. -/
theorem spawn_target_copy_scalar_admitted :
    evaluateClosureSpawn .spawnTarget .withCaptures .i32 .copy = some .duplicate := by
  decide

/-- Positive control: a closure directly in `spawn SCOPE` with `move` of an
    owned Buffer is admitted with `.moveCustody` transfer. -/
theorem spawn_target_move_owned_buffer_admitted :
    evaluateClosureSpawn .spawnTarget .withCaptures .ownedBuffer .move = some .moveCustody := by
  decide

/-- Positive control: an empty-capture closure `|| -> T { ... }` directly in
    `spawn SCOPE` is admitted and lifted. -/
theorem spawn_target_empty_captures_admitted :
    evaluateClosurePosition .spawnTarget .emptyCaptures = .admitLiftedSpawn := by
  rfl

/-- Contrast: every value position is refused while `.spawnTarget` is admitted
    across all capture-list forms. -/
theorem spawn_vs_value_contrast :
    (∀ form ∈ allForms, evaluateClosurePosition .spawnTarget form = .admitLiftedSpawn) ∧
    (∀ pos ∈ allPositions, isValuePosition pos = true →
      ∀ form ∈ allForms, evaluateClosurePosition pos form ≠ .admitLiftedSpawn) := by
  decide

end QCore.QrClosureValuesBoundary

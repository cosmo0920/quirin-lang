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

/-!
FB-MBL-PINNED-BODIES (gateway rule 11l(7)): route T's path budget as a
per-import value, and why a larger budget keeps the enumeration exact.

Route T runs a function's statements in order over a frontier of paths. Each
statement continues every path at least once: a returned, terminated or
jumping path passes through unchanged, an `if` (with its short-circuit
expansion) or a `switch` yields one or more continuations, and every other
statement yields exactly one. After each statement the importer refuses
when the frontier exceeds the budget. It never drops, truncates or merges a
path.

The model: a statement is a function from a path to its continuations, with
`Continues` stating that the list is never empty. `run b ss ps` is the
budgeted run, and `runAll ss ps` is the unbudgeted one. The theorems:

* `run_exact`: a run that succeeds returns `runAll`, so it holds every path;
* `run_complete`: under `Continues`, a run succeeds whenever `runAll` fits the
  budget, because the frontier never shrinks (`frontier_grows`);
* `run_mono`: a larger budget never changes a successful result;
* `run_exceeded`: past the budget the run fails, and `exceeded_never_safe`
  says a failed import is never `Safe` (route T reports `Unknown`).

The importer checks its frontier after every continuation it adds and inside
nested blocks, not only after each top-level statement. A partial or nested
frontier is a sublist of a later whole one, so those checks can only refuse
earlier than `run` does, never accept more: a success is still `runAll`
(`run_exact`), and for `flb_input_chunk_set_limits` the Rust test shows that
525 succeeds and 524 refuses.

`defaultPaths` and `maxConsumerPaths` are bound to `MAX_PATHS` and
`MAX_CONSUMER_PATHS` in `crates/qcore-c-gateway/src/typed_source_budget.rs` by
`the_budgets_are_the_lean_ones`.
-/

namespace QCore.TypedSourcePathBudget

/-- Route T's default path budget (rule 11l(7)). -/
def defaultPaths : Nat := 64

/-- The largest budget a consumer may ask for. -/
def maxConsumerPaths : Nat := 1024

/-- A budget a consumer may ask for. -/
def validBudget (b : Nat) : Bool := defaultPaths ≤ b && b ≤ maxConsumerPaths

theorem default_valid : validBudget defaultPaths = true := by decide
theorem max_valid : validBudget maxConsumerPaths = true := by decide
theorem below_default_invalid : validBudget 63 = false := by decide
theorem above_max_invalid : validBudget 1025 = false := by decide

variable {P : Type}

/-- A statement: each path's continuations. -/
abbrev Stmt (P : Type) := P → List P

/-- Every statement continues every path at least once. -/
def Continues (ss : List (Stmt P)) : Prop := ∀ s ∈ ss, ∀ p, (s p) ≠ []

/-- The unbudgeted run. -/
def runAll : List (Stmt P) → List P → List P
  | [], ps => ps
  | s :: ss, ps => runAll ss (ps.flatMap s)

/-- The budgeted run: refuse once a frontier exceeds `b`. -/
def run (b : Nat) : List (Stmt P) → List P → Option (List P)
  | [], ps => some ps
  | s :: ss, ps =>
    let next := ps.flatMap s
    if b < next.length then none else run b ss next

theorem run_exact (b : Nat) :
    ∀ (ss : List (Stmt P)) (ps qs : List P), run b ss ps = some qs → qs = runAll ss ps
  | [], ps, qs, h => by
    simp [run] at h
    simp [runAll, h]
  | s :: ss, ps, qs, h => by
    simp only [run] at h
    split at h
    · contradiction
    · simp only [runAll]
      exact run_exact b ss _ qs h

theorem flatMap_grows (s : Stmt P) (hs : ∀ p, s p ≠ []) :
    ∀ (ps : List P), ps.length ≤ (ps.flatMap s).length
  | [] => by simp
  | p :: ps => by
    have hp : 1 ≤ (s p).length := by
      cases h : s p with
      | nil => exact absurd h (hs p)
      | cons _ _ => simp
    have ih := flatMap_grows s hs ps
    rw [List.flatMap_cons, List.length_append, List.length_cons]
    omega

theorem frontier_grows :
    ∀ (ss : List (Stmt P)) (ps : List P), Continues ss → ps.length ≤ (runAll ss ps).length
  | [], ps, _ => by simp [runAll]
  | s :: ss, ps, h => by
    have hs : ∀ p, s p ≠ [] := h s (by simp)
    have rest : Continues ss := fun t ht => h t (by simp [ht])
    simp only [runAll]
    exact Nat.le_trans (flatMap_grows s hs ps) (frontier_grows ss _ rest)

theorem run_complete (b : Nat) :
    ∀ (ss : List (Stmt P)) (ps : List P), Continues ss →
      (runAll ss ps).length ≤ b → run b ss ps = some (runAll ss ps)
  | [], ps, _, _ => by simp [run, runAll]
  | s :: ss, ps, h, fits => by
    have rest : Continues ss := fun t ht => h t (by simp [ht])
    simp only [runAll] at fits ⊢
    have grow := frontier_grows ss (ps.flatMap s) rest
    simp only [run]
    split
    · omega
    · exact run_complete b ss _ rest fits

theorem run_mono (b b' : Nat) (hb : b ≤ b') :
    ∀ (ss : List (Stmt P)) (ps qs : List P), run b ss ps = some qs → run b' ss ps = some qs
  | [], ps, qs, h => by simpa [run] using h
  | s :: ss, ps, qs, h => by
    simp only [run] at h ⊢
    split at h
    · contradiction
    · split
      · omega
      · exact run_mono b b' hb ss _ qs h

theorem run_fits (b : Nat) :
    ∀ (ss : List (Stmt P)) (ps qs : List P), ps.length ≤ b → run b ss ps = some qs →
      qs.length ≤ b
  | [], ps, qs, hp, h => by
    simp [run] at h
    subst h
    exact hp
  | s :: ss, ps, qs, _, h => by
    simp only [run] at h
    split at h
    · contradiction
    · rename_i hle
      exact run_fits b ss _ qs (by omega) h

/-- Route T starts from one path, within every budget. -/
theorem run_exceeded (b : Nat) (ss : List (Stmt P)) (ps : List P) (start : ps.length ≤ b)
    (h : b < (runAll ss ps).length) : run b ss ps = none := by
  cases hr : run b ss ps with
  | none => rfl
  | some qs =>
    have exact := run_exact b ss ps qs hr
    have fits := run_fits b ss ps qs start hr
    subst exact
    omega

/-- What an import reports. -/
inductive Outcome where
  | paths
  | unknown
deriving DecidableEq, Repr

def outcome (b : Nat) (ss : List (Stmt P)) (ps : List P) : Outcome :=
  match run b ss ps with
  | some _ => .paths
  | none => .unknown

theorem exceeded_never_safe (b : Nat) (ss : List (Stmt P)) (ps : List P)
    (start : ps.length ≤ b) (h : b < (runAll ss ps).length) : outcome b ss ps = .unknown := by
  simp [outcome, run_exceeded b ss ps start h]

/-- `flb_input_chunk_set_limits` at Fluent Bit `046accf6`, whole: the memory
test (one taken path, four not taken), the storage test (the same), and the
resume test (two taken ways, each through two log arms of two paths; 13 not
taken). The count the budgeted import reports. -/
def setLimitsPaths : Nat := (1 + 4) * (1 + 4) * (2 * 4 + 13)

theorem set_limits_paths : setLimitsPaths = 525 := by decide
theorem set_limits_past_default : defaultPaths < setLimitsPaths := by decide
theorem set_limits_fits_max : setLimitsPaths ≤ maxConsumerPaths := by decide

end QCore.TypedSourcePathBudget

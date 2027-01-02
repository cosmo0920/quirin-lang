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

import QCore.InPlaceCertifiedUse

/-!
# In-place residual pairs conformance boundary

Card **CG25-IN-PLACE-RESIDUAL-PAIRS**: formalises the fail-closed boundary
between undeclared residual in-place init/destroy pairs (such as
`custom_lock_init`/`custom_lock_destroy`, `mtx_init`/`mtx_destroy`,
`pthread_mutex_init`/`pthread_mutex_destroy`,
`pthread_rwlock_init`/`pthread_rwlock_destroy`) and declared in-place
init/destroy pairs (such as `regcomp`/`regfree`,
`pthread_key_create`/`pthread_key_delete`, or a declared synthetic pair
`my_in_place_init`/`my_in_place_destroy`).

## What is proved

* **Undeclared residual pairs stay fail-closed (`indeterminate`, never `safe`)**:
  every undeclared init or undeclared destroy emits `.unknown` without
  fabricating or discharging obligations (`undeclared_init_emits_unknown`,
  `undeclared_destroy_emits_unknown`, `undeclared_init_never_safe`,
  `undeclared_destroy_never_safe`, `undeclared_pair_is_indeterminate`).
* **Declared pairs enforce the full lifecycle**:
  - missing destroy leaves the site live and reports `.leak` → `.defect`
    (`declared_missing_destroy_leaks_and_is_defect`);
  - double destroy reports `.doubleRelease` → `.defect`
    (`declared_double_destroy_is_defect`);
  - mismatched-kind destroy discharges nothing, reports `.kindMismatchedRelease`,
    and leaves the site live (`.leak`) → `.defect`
    (`declared_mismatched_destroy_is_defect`);
  - unheld or untested status refuses (`.unknown`, never `.safe`)
    (`declared_unheld_init_is_never_safe`,
    `declared_untested_destroy_is_never_safe`);
  - an undeclared destroy after a declared init never certifies `.safe`
    (`declared_init_with_undeclared_destroy_is_never_safe`).
* **Balanced declared pairs certify `.safe`**:
  both the success path (zero status edge + matching destroy) and the failure
  path (nonzero status edge) exit with no diagnostics and classify as `.safe`
  (`declared_balanced_pair_success_path_is_safe`,
  `declared_balanced_pair_failure_path_is_safe`).
* **No `.safe` verdict contains an undeclared step**
  (`safe_verdict_contains_no_undeclared_step`), and a program consisting only
  of declared instructions agrees identically with `QCore.InPlaceCertifiedUse.runC`
  (`all_declared_run_equals_runC`).

## What this is not

Not a proof of the Rust parser or Clang's ABI extraction (trust boundary 28);
those are pinned by `crates/qcore-c-gateway/tests/in_place_residual_pairs.rs`.
-/

namespace QCore.InPlaceResidualPairs

open QCore.KindedCustody
open QCore.ResourceKinds
open QCore.ThreadKeyStatic (refuse)
open QCore.InPlaceCertifiedUse (transferC runC transferC_diagnostics_grow)

/-- Instructions at the CG25 in-place residual-pairs boundary: either an
undeclared residual init/destroy call (no contract in force) or a declared
in-place instruction governed by `QCore.InPlaceCertifiedUse.transferC`. -/
inductive RInstr where
  | undeclaredInit (obj : Nat)
  | undeclaredDestroy (obj : Nat)
  | declared (instr : IInstr)
  deriving DecidableEq, Repr

/-- Whether an instruction is an undeclared residual call. -/
def RInstr.isUndeclared : RInstr → Bool
  | .undeclaredInit _ => true
  | .undeclaredDestroy _ => true
  | .declared _ => false

/-- Step relation: undeclared calls fail closed (`refuse`), declared calls
step via `transferC`. -/
def transferR (s : IState) : RInstr → IState
  | .undeclaredInit _ => refuse s
  | .undeclaredDestroy _ => refuse s
  | .declared i => transferC s i

/-- Run a sequence of boundary instructions from `s`. -/
def runR (s : IState) (program : List RInstr) : IState :=
  program.foldl transferR s

/-! ### Diagnostic monotonicity and conservative extension -/

theorem transferR_diagnostics_grow (s : IState) (i : RInstr) :
    ∃ l, (transferR s i).diagnostics = l ++ s.diagnostics := by
  cases i with
  | undeclaredInit _ => exact ⟨[.unknown], rfl⟩
  | undeclaredDestroy _ => exact ⟨[.unknown], rfl⟩
  | declared instr => exact transferC_diagnostics_grow s instr

theorem runR_keeps_diagnostics (s : IState) (program : List RInstr) (d : Diagnostic)
    (h : d ∈ s.diagnostics) : d ∈ (runR s program).diagnostics := by
  induction program generalizing s with
  | nil => exact h
  | cons i rest ih =>
      show d ∈ (runR (transferR s i) rest).diagnostics
      apply ih
      obtain ⟨l, hl⟩ := transferR_diagnostics_grow s i
      rw [hl]
      exact List.mem_append_right _ h

/-- A program of solely declared instructions runs identically to `runC`. -/
theorem all_declared_run_equals_runC (s : IState) (program : List IInstr) :
    runR s (program.map RInstr.declared) = runC s program := by
  induction program generalizing s with
  | nil => rfl
  | cons i rest ih =>
      show runR (transferC s i) (rest.map RInstr.declared) = runC (transferC s i) rest
      exact ih (transferC s i)

/-! ### Fail-closed boundary for undeclared residual pairs -/

theorem undeclared_init_emits_unknown (s : IState) (obj : Nat) :
    .unknown ∈ (transferR s (.undeclaredInit obj)).diagnostics := by
  simp [transferR, refuse]

theorem undeclared_destroy_emits_unknown (s : IState) (obj : Nat) :
    .unknown ∈ (transferR s (.undeclaredDestroy obj)).diagnostics := by
  simp [transferR, refuse]

theorem undeclared_step_in_program_emits_unknown (s : IState) (program : List RInstr)
    (i : RInstr) (hmem : i ∈ program) (hu : i.isUndeclared = true) :
    .unknown ∈ (runR s program).diagnostics := by
  induction program generalizing s with
  | nil => cases hmem
  | cons hd tl ih =>
      cases hmem with
      | head =>
          show .unknown ∈ (runR (transferR s i) tl).diagnostics
          apply runR_keeps_diagnostics
          cases i with
          | undeclaredInit obj => exact undeclared_init_emits_unknown s obj
          | undeclaredDestroy obj => exact undeclared_destroy_emits_unknown s obj
          | declared _ => cases hu
      | tail _ htl =>
          exact ih (transferR s hd) htl

/-- Any program containing an undeclared init never classifies as `.safe`. -/
theorem undeclared_init_never_safe (s : IState) (program : List RInstr) (sites : List Nat)
    (obj : Nat) (hmem : .undeclaredInit obj ∈ program) :
    classify (exitI (runR s program) sites) ≠ .safe := by
  have hu : .unknown ∈ (runR s program).diagnostics :=
    undeclared_step_in_program_emits_unknown s program (.undeclaredInit obj) hmem rfl
  exact a_refusal_is_never_safe _ (List.mem_append_right _ hu)

/-- Any program containing an undeclared destroy never classifies as `.safe`. -/
theorem undeclared_destroy_never_safe (s : IState) (program : List RInstr) (sites : List Nat)
    (obj : Nat) (hmem : .undeclaredDestroy obj ∈ program) :
    classify (exitI (runR s program) sites) ≠ .safe := by
  have hu : .unknown ∈ (runR s program).diagnostics :=
    undeclared_step_in_program_emits_unknown s program (.undeclaredDestroy obj) hmem rfl
  exact a_refusal_is_never_safe _ (List.mem_append_right _ hu)

/-- A `.safe` verdict guarantees no undeclared residual step occurred. -/
theorem safe_verdict_contains_no_undeclared_step (s : IState) (program : List RInstr)
    (sites : List Nat) (hsafe : classify (exitI (runR s program) sites) = .safe) :
    ∀ i ∈ program, i.isUndeclared = false := by
  intro i hmem
  cases hu : i.isUndeclared with
  | false => rfl
  | true =>
      have hunk : .unknown ∈ (runR s program).diagnostics :=
        undeclared_step_in_program_emits_unknown s program i hmem hu
      exact absurd hsafe (a_refusal_is_never_safe _ (List.mem_append_right _ hunk))

/-! ### General lifecycle defect theorems for declared pairs -/

/-- Any safety-issue diagnostic forces the `.defect` verdict. -/
theorem safety_issue_classifies_defect (ds : List Diagnostic) (d : Diagnostic)
    (hmem : d ∈ ds) (hissue : isSafetyIssue d = true) :
    classify ds = .defect := by
  unfold classify
  have : ds.any isSafetyIssue = true := List.any_eq_true.mpr ⟨d, hmem, hissue⟩
  simp [this]

/-- A declared init followed by a mismatched-kind destroy discharges nothing,
emits `.kindMismatchedRelease`, and classifies as `.defect`. -/
theorem declared_mismatched_destroy_emits_defect (s : IState) (obj site : Nat) (k : Kind)
    (sites : List Nat) (hb : s.storage obj = some site) (hk : s.kind site ≠ k) :
    (transferR s (.declared (.finalise obj k))).status = s.status
      ∧ .kindMismatchedRelease site ∈ (transferR s (.declared (.finalise obj k))).diagnostics
      ∧ classify (exitI (transferR s (.declared (.finalise obj k))) sites) = .defect := by
  have hstep : transferR s (.declared (.finalise obj k)) = transferI s (.finalise obj k) := rfl
  rw [hstep]
  obtain ⟨hst, hdiag⟩ := a_finaliser_of_another_kind_is_a_candidate s obj site k hb hk
  refine ⟨hst, by simp [hdiag], ?_⟩
  apply safety_issue_classifies_defect _ (.kindMismatchedRelease site)
  · exact List.mem_append_right _ (by simp [hdiag])
  · rfl

/-- A declared double destroy emits `.doubleRelease` and classifies as `.defect`. -/
theorem declared_double_destroy_emits_defect (s : IState) (obj site : Nat)
    (sites : List Nat) (hb : s.storage obj = some site) (hr : s.status site = some .released) :
    .doubleRelease site ∈ (transferR s (.declared (.finalise obj (s.kind site)))).diagnostics
      ∧ classify (exitI (transferR s (.declared (.finalise obj (s.kind site)))) sites) = .defect := by
  have hstep :
      transferR s (.declared (.finalise obj (s.kind site)))
        = transferI s (.finalise obj (s.kind site)) := rfl
  rw [hstep]
  have hmem := a_double_finalise_is_a_candidate s obj site hb hr
  refine ⟨hmem, ?_⟩
  apply safety_issue_classifies_defect _ (.doubleRelease site)
  · exact List.mem_append_right _ hmem
  · rfl

/-! ### Witness programs for CG25-IN-PLACE-RESIDUAL-PAIRS -/

/-- Undeclared `custom_lock_init(&m); custom_lock_destroy(&m);`: stays
fail-closed (`.indeterminate`, never `.safe`). -/
theorem undeclared_pair_is_indeterminate :
    classify (exitI (runR startI [.undeclaredInit 0, .undeclaredDestroy 0]) [0])
      = .indeterminate := by
  decide

/-- Declared init followed by undeclared destroy: never `.safe` (both
`.leak` and `.unknown` are recorded → `.defect`). -/
theorem declared_init_with_undeclared_destroy_is_never_safe :
    classify (exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 true),
      .undeclaredDestroy 0
    ]) [0]) ≠ .safe := by
  decide

/-- Declared init without destroy: leaks at exit → `.defect` (`Unsafe`). -/
theorem declared_missing_destroy_leaks_and_is_defect :
    exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 true)
    ]) [0] = [.leak 0]
      ∧ classify (exitI (runR startI [
        .declared (.init 0 1 0),
        .declared (.statusTest 1 true)
      ]) [0]) = .defect := by
  decide

/-- Declared init with double destroy: `.doubleRelease` → `.defect` (`Unsafe`). -/
theorem declared_double_destroy_is_defect :
    exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 true),
      .declared (.finalise 0 .regex),
      .declared (.finalise 0 .regex)
    ]) [0] = [.doubleRelease 0]
      ∧ classify (exitI (runR startI [
        .declared (.init 0 1 0),
        .declared (.statusTest 1 true),
        .declared (.finalise 0 .regex),
        .declared (.finalise 0 .regex)
      ]) [0]) = .defect := by
  decide

/-- Declared init with mismatched-kind destroy: `.kindMismatchedRelease` and
`.leak` → `.defect` (`Unsafe`). -/
theorem declared_mismatched_destroy_is_defect :
    exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 true),
      .declared (.finalise 0 .threadKey)
    ]) [0] = [.leak 0, .kindMismatchedRelease 0]
      ∧ classify (exitI (runR startI [
        .declared (.init 0 1 0),
        .declared (.statusTest 1 true),
        .declared (.finalise 0 .threadKey)
      ]) [0]) = .defect := by
  decide

/-- Declared init with discarded status: refused (`.indeterminate`, never `.safe`). -/
theorem declared_unheld_init_is_never_safe :
    classify (exitI (runR startI [.declared (.initUnheld 0)]) [0]) ≠ .safe := by
  decide

/-- Declared init with untested status before destroy: refused, never `.safe`. -/
theorem declared_untested_destroy_is_never_safe :
    classify (exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.finalise 0 .regex)
    ]) [0]) ≠ .safe := by
  decide

/-- Positive control (success path): balanced declared in-place init +
status check + matching destroy certifies `.safe`. -/
theorem declared_balanced_pair_success_path_is_safe :
    exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 true),
      .declared (.finalise 0 .regex)
    ]) [0] = []
      ∧ classify (exitI (runR startI [
        .declared (.init 0 1 0),
        .declared (.statusTest 1 true),
        .declared (.finalise 0 .regex)
      ]) [0]) = .safe := by
  decide

/-- Positive control (failure path): declared in-place init + nonzero status
edge owes nothing and certifies `.safe`. -/
theorem declared_balanced_pair_failure_path_is_safe :
    exitI (runR startI [
      .declared (.init 0 1 0),
      .declared (.statusTest 1 false)
    ]) [0] = []
      ∧ classify (exitI (runR startI [
        .declared (.init 0 1 0),
        .declared (.statusTest 1 false)
      ]) [0]) = .safe := by
  decide

end QCore.InPlaceResidualPairs

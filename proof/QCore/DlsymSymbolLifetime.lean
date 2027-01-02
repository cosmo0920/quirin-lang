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

import QCore.ResourceKinds

/-!
# `dlsym` handle custody vs. untracked symbol lifetime (Card CG25-DLSYM-SYMBOL-LIFETIME)

Formalizes the exact custody boundary of `<dlfcn.h>` as declared in
`providers/quirin-provider-libc/contracts/libc/dlfcn.qv`:

* `dlopen` returns an owned nullable handle of kind `dynamic_library`
  (`Kind.dynamicLibrary`).
* `dlclose` releases a non-null handle of kind `dynamic_library`.
* `dlsym(handle, name)` borrows `handle` (`resource_borrowed(handle)`) and
  returns an untracked pointer (`resource_return_none()`), binding no custody
  identity to the returned symbol variable.

## What is proved

1. **Handle custody is enforced:**
   * `dlopen` creates a live `dynamic_library` site bound to the handle variable.
   * `dlsym(h, ...)` after `dlclose(h)` accuses `useAfterClose` (`defect`).
   * `free(h)` on a `dlopen` handle discharges nothing and accuses
     `kindMismatchedRelease` (plus `leak` at exit).
   * Omitting `dlclose(h)` accuses `leak` at exit (`defect`).
   * `dlopen` -> null check -> `dlsym` -> `dlclose` certifies `safe`.
2. **Untracked symbol return refuses release fail-closed:**
   * `free(sym)` on a `dlsym` result records `unknown` and never certifies
     `safe` (`indeterminate`, fail-closed).
3. **Explicit untracked-symbol lifetime boundary:**
   * Under `resource_return_none()`, `dlsym` binds `none` to `sym` and creates
     no interior-pointer or lifetime link to `h`.
   * Consequently, `dlclose(h)` transitions `h`'s site to `released` while
     leaving `sym` unbound (`binding sym = none`), so a subsequent use of `sym`
     after `dlclose(h)` is outside the `resource_return_none()` handle model
     (no diagnostic), whereas a subsequent `dlsym(h, ...)` on `h` itself IS
     accused as `useAfterClose`.
-/

namespace QCore.DlsymSymbolLifetime

open QCore.KindedCustody
open QCore.ResourceKinds

/-! ### Operations for the `<dlfcn.h>` handle/symbol boundary -/

/-- Operations over `QCore.KindedCustody.State` modeling `dlopen`, `dlsym`,
`dlclose`, `free`, null checks, and borrowed uses. -/
inductive DlsymOp where
  /-- `h = dlopen(path, mode)`: acquires a nullable `dynamic_library` handle. -/
  | dlopen (h site : Nat)
  /-- Null-test edge on `h`: `isNull = true` removes the site; `false` clears `mayFail`. -/
  | nullTest (h : Nat) (isNull : Bool)
  /-- `sym = dlsym(h, name)`: borrows `h` and returns `resource_return_none()` into `sym`. -/
  | dlsym (sym h : Nat)
  /-- `dlclose(h)`: releases `h` under `Kind.dynamicLibrary`. -/
  | dlclose (h : Nat)
  /-- `free(p)`: releases `p` under `Kind.heap`. -/
  | free (p : Nat)
  /-- Borrowed use of variable `x` (e.g., passing or calling a symbol pointer). -/
  | useVar (x : Nat)
  deriving DecidableEq, Repr

/-- Single-step transfer lowering `DlsymOp` onto `QCore.KindedCustody.transfer`. -/
def step (s : State) : DlsymOp → State
  | .dlopen h site => transfer s (.acquire h site true)
  | .nullTest h isNull => transfer s (.nullTest h isNull)
  | .dlsym sym h =>
      let s1 := transfer s (.use h)
      { s1 with binding := update s1.binding sym none }
  | .dlclose h => transfer s (.release h .dynamicLibrary)
  | .free p => transfer s (.release p .heap)
  | .useVar x => transfer s (.use x)

/-- Run a sequence of `DlsymOp`s from state `s`. -/
def runOps (s : State) (ops : List DlsymOp) : State :=
  ops.foldl step s

/-! ### General handle-custody theorems -/

/-- `dlopen` creates a live site bound to `h` with `mayFail = true`. -/
theorem dlopen_acquires_live_handle (s : State) (h site : Nat) :
    (step s (.dlopen h site)).binding h = some site
      ∧ (step s (.dlopen h site)).status site = some .live
      ∧ (step s (.dlopen h site)).mayFail site = true := by
  simp [step, transfer, transferBase, update]

/-- `dynamic_library` is a pointer-carried, non-integer resource kind. -/
theorem dlopen_handle_is_pointer_kind :
    Kind.dynamicLibrary.carrier = .pointer ∧ Kind.dynamicLibrary.isInteger = false :=
  the_library_handle_is_a_pointer_kind

/-- `dlsym` returns `resource_return_none()`: it binds no custody identity to `sym`. -/
theorem dlsym_binds_no_identity (s : State) (sym h : Nat) :
    (step s (.dlsym sym h)).binding sym = none := by
  simp [step, update]

/-- When `sym ≠ h`, `dlsym sym h` preserves `h`'s binding and all site statuses. -/
theorem dlsym_preserves_handle_binding (s : State) (sym h : Nat) (hne : h ≠ sym) :
    (step s (.dlsym sym h)).binding h = s.binding h
      ∧ (step s (.dlsym sym h)).status = s.status := by
  simp only [step, update, hne, ↓reduceIte, transfer, transferBase]
  cases hb : s.binding h with
  | none => simp [hb]
  | some site =>
      simp only
      split
      · exact ⟨hb, rfl⟩
      · split
        · exact ⟨hb, rfl⟩
        · exact ⟨hb, rfl⟩

/-- Any diagnostic list containing a safety issue classifies as `.defect`. -/
theorem safety_issue_classifies_defect (ds : List Diagnostic) (d : Diagnostic)
    (hd : d ∈ ds) (hissue : isSafetyIssue d = true) :
    classify ds = .defect := by
  unfold classify
  have hany : ds.any isSafetyIssue = true := List.any_eq_true.mpr ⟨d, hd, hissue⟩
  simp [hany]

/-- Any diagnostic list containing `.unknown` never classifies as `.safe`. -/
theorem unknown_never_classifies_safe (ds : List Diagnostic) (hu : .unknown ∈ ds) :
    classify ds ≠ .safe := by
  unfold classify
  by_cases hdef : ds.any isSafetyIssue = true
  · simp [hdef]
  · simp [hdef, hu]

/-- `dlsym(h, ...)` after `dlclose(h)` accuses `useAfterClose` and classifies as `.defect`. -/
theorem dlsym_after_dlclose_accuses_useAfterClose (s : State) (sym h site : Nat)
    (sites : List Nat)
    (hb : s.binding h = some site)
    (hr : s.status site = some .released)
    (hk : s.kind site = .dynamicLibrary) :
    .useAfterClose site ∈ (step s (.dlsym sym h)).diagnostics
      ∧ classify (exitDiagnostics (step s (.dlsym sym h)) sites) = .defect := by
  have hmem : .useAfterClose site ∈ (step s (.dlsym sym h)).diagnostics := by
    simpa [step] using a_symbol_lookup_after_close_is_a_candidate s h site hb hr hk
  refine ⟨hmem, ?_⟩
  apply safety_issue_classifies_defect _ (.useAfterClose site)
  · exact List.mem_append_right _ hmem
  · rfl

/-- `free(h)` on a `dlopen` handle discharges nothing and accuses `kindMismatchedRelease`. -/
theorem free_on_dlopen_handle_accuses_kindMismatchedRelease (s : State) (h site : Nat)
    (sites : List Nat)
    (hb : s.binding h = some site)
    (hk : s.kind site = .dynamicLibrary) :
    (step s (.free h)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (step s (.free h)).diagnostics
      ∧ classify (exitDiagnostics (step s (.free h)) sites) = .defect := by
  have ⟨hstat, hmem⟩ := freeing_a_library_handle_is_a_candidate s h site hb hk
  refine ⟨hstat, hmem, ?_⟩
  apply safety_issue_classifies_defect _ (.kindMismatchedRelease site)
  · exact List.mem_append_right _ hmem
  · rfl

/-- Leaving a live handle site unclosed at exit accuses `leak` and classifies as `.defect`. -/
theorem missing_dlclose_accuses_leak (s : State) (site : Nat) (sites : List Nat)
    (hmem : site ∈ sites)
    (hlive : s.status site = some .live) :
    .leak site ∈ exitDiagnostics s sites
      ∧ classify (exitDiagnostics s sites) = .defect := by
  have hleak : .leak site ∈ exitDiagnostics s sites := by
    unfold exitDiagnostics
    apply List.mem_append_left
    exact List.mem_filterMap.mpr ⟨site, hmem, by simp [hlive]⟩
  exact ⟨hleak, safety_issue_classifies_defect _ (.leak site) hleak rfl⟩

/-- `free(sym)` on a `dlsym` return refuses fail-closed (`unknown`), changes no
site status, and never certifies `.safe`. -/
theorem free_on_dlsym_return_refuses_fail_closed (s : State) (sym h : Nat)
    (sites : List Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.free sym)
    s2.status = s1.status
      ∧ .unknown ∈ s2.diagnostics
      ∧ classify (exitDiagnostics s2 sites) ≠ .safe := by
  intro s1 s2
  have hbind : s1.binding sym = none := dlsym_binds_no_identity s sym h
  have hstat : s2.status = s1.status := by
    simp [s2, step, transfer, transferBase, hbind]
  have hunk : .unknown ∈ s2.diagnostics := by
    simp [s2, step, transfer, transferBase, hbind]
  refine ⟨hstat, hunk, ?_⟩
  exact unknown_never_classifies_safe _ (List.mem_append_right _ hunk)

/-! ### Explicit untracked-symbol lifetime boundary -/

/-- Under `resource_return_none()`, closing `h` with `dlclose(h)` does not
bind or invalidate `sym`: `sym` remains unbound (`none`). -/
theorem dlclose_does_not_track_dlsym_symbol (s : State) (sym h : Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.dlclose h)
    s2.binding sym = none := by
  intro s1 s2
  have hbind : s1.binding sym = none := dlsym_binds_no_identity s sym h
  simp only [s2, step, transfer, transferBase]
  cases hb : s1.binding h with
  | none => exact hbind
  | some site =>
      by_cases hk : s1.kind site = .dynamicLibrary
      · simp only [hk, ↓reduceIte]
        cases hs : s1.status site with
        | none => exact hbind
        | some st =>
            cases st <;> exact hbind
      · simp only [hk, ↓reduceIte]
        exact hbind

/-- Explicit CG25-DLSYM-SYMBOL-LIFETIME boundary: using `sym` after `dlclose(h)`
is a no-op in the `resource_return_none()` handle model (outside the handle
custody vocabulary). -/
theorem use_of_dlsym_symbol_after_dlclose_is_outside_model (s : State) (sym h : Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.dlclose h)
    step s2 (.useVar sym) = s2 := by
  intro s1 s2
  have hbind : s2.binding sym = none := dlclose_does_not_track_dlsym_symbol s sym h
  simp [step, transfer, hbind]

/-- Handle-vs-symbol contrast on the same post-`dlclose` state: while using the
returned symbol `sym` after `dlclose(h)` is outside the `resource_return_none()`
model, calling `dlsym(h, ...)` on the closed handle `h` itself IS accused as
`useAfterClose`. -/
theorem dlsym_handle_vs_symbol_boundary (s : State) (sym sym2 h site : Nat)
    (hne : h ≠ sym)
    (hb : s.binding h = some site)
    (hlive : s.status site = some .live)
    (hk : s.kind site = .dynamicLibrary) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.dlclose h)
    step s2 (.useVar sym) = s2
      ∧ .useAfterClose site ∈ (step s2 (.dlsym sym2 h)).diagnostics := by
  intro s1 s2
  have houtside : step s2 (.useVar sym) = s2 :=
    use_of_dlsym_symbol_after_dlclose_is_outside_model s sym h
  have ⟨hb1, hstat1⟩ := dlsym_preserves_handle_binding s sym h hne
  have hbh1 : s1.binding h = some site := by rw [hb1, hb]
  have hlive1 : s1.status site = some .live := by rw [hstat1, hlive]
  have hk1 : s1.kind site = .dynamicLibrary := by
    have hk_eq : s1.kind = s.kind := by
      simp only [s1, step, transfer, transferBase, hb, hlive]
      rfl
    rw [hk_eq, hk]
  have hb2 : s2.binding h = some site := by
    simp [s2, step, transfer, transferBase, hbh1, hk1, hlive1]
  have hrel2 : s2.status site = some .released := by
    simp [s2, step, transfer, transferBase, hbh1, hk1, hlive1, update]
  have hk2 : s2.kind site = .dynamicLibrary := by
    simp [s2, step, transfer, transferBase, hbh1, hk1, hlive1]
  have huac : .useAfterClose site ∈ (step s2 (.dlsym sym2 h)).diagnostics :=
    (dlsym_after_dlclose_accuses_useAfterClose s2 sym2 h site [] hb2 hrel2 hk2).1
  exact ⟨houtside, huac⟩

/-! ### Concrete witness programs (matching `dlsym_symbol_lifetime.rs`) -/

/-- Empty initial state with site `0` typed as `Kind.dynamicLibrary`. -/
def dlInitState : State :=
  { status := fun _ => none
    kind := fun _ => .dynamicLibrary
    binding := fun _ => none
    mayFail := fun _ => false
    diagnostics := [] }

/-- Handle variable `h = 0`, symbol variable `sym = 1`, handle site `0`. -/
def safeControlProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .dlclose 0]

def dlsymAfterDlcloseProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlclose 0, .dlsym 1 0]

def freeOnDlopenHandleProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .free 0]

def missingDlcloseProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0]

def freeOnDlsymReturnProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .free 1, .dlclose 0]

def untrackedSymbolAfterDlcloseProgram : List DlsymOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .dlclose 0, .useVar 1]

/-- Safe control: `dlopen` -> null check -> `dlsym` -> `dlclose` -> `.safe`. -/
theorem witness_safe_control :
    exitDiagnostics (runOps dlInitState safeControlProgram) [0] = []
      ∧ classify (exitDiagnostics (runOps dlInitState safeControlProgram) [0]) = .safe := by
  decide

/-- `dlsym(h, "fn")` after `dlclose(h)` -> `.defect` with `useAfterClose`. -/
theorem witness_dlsym_after_dlclose :
    .useAfterClose 0 ∈ exitDiagnostics (runOps dlInitState dlsymAfterDlcloseProgram) [0]
      ∧ classify (exitDiagnostics (runOps dlInitState dlsymAfterDlcloseProgram) [0]) = .defect := by
  decide

/-- `free(h)` on a `dlopen` handle -> `.defect` with `kindMismatchedRelease` and `leak`. -/
theorem witness_free_on_dlopen_handle :
    .kindMismatchedRelease 0 ∈ exitDiagnostics (runOps dlInitState freeOnDlopenHandleProgram) [0]
      ∧ .leak 0 ∈ exitDiagnostics (runOps dlInitState freeOnDlopenHandleProgram) [0]
      ∧ classify (exitDiagnostics (runOps dlInitState freeOnDlopenHandleProgram) [0]) = .defect := by
  decide

/-- Missing `dlclose(h)` -> `.defect` with `leak`. -/
theorem witness_missing_dlclose :
    .leak 0 ∈ exitDiagnostics (runOps dlInitState missingDlcloseProgram) [0]
      ∧ classify (exitDiagnostics (runOps dlInitState missingDlcloseProgram) [0]) = .defect := by
  decide

/-- `free(sym)` on a `dlsym` return -> `.indeterminate` (fail-closed, non-`safe`). -/
theorem witness_free_on_dlsym_return :
    .unknown ∈ exitDiagnostics (runOps dlInitState freeOnDlsymReturnProgram) [0]
      ∧ classify (exitDiagnostics (runOps dlInitState freeOnDlsymReturnProgram) [0]) = .indeterminate := by
  decide

/-- Untracked-symbol boundary witness: using `sym` after `dlclose(h)` stays
outside the `resource_return_none()` handle model. -/
theorem witness_untracked_symbol_after_dlclose :
    exitDiagnostics (runOps dlInitState untrackedSymbolAfterDlcloseProgram) [0] = []
      ∧ classify (exitDiagnostics (runOps dlInitState untrackedSymbolAfterDlcloseProgram) [0]) = .safe := by
  decide

end QCore.DlsymSymbolLifetime

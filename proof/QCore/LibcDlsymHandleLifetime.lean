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
# `dlsym` handle lifetime & indirect-call boundary (Card `W43-LIBC-DLSYM-HANDLE-LIFETIME`)

Self-contained formalization of the fail-closed soundness boundary for
`dlopen` / `dlsym` / `dlclose` handle custody and indirect invocation of
`dlsym`-returned function pointers:

* `dlopen` acquires a nullable owned handle of kind `ResourceKind.dynamicLibrary`.
* `dlclose` releases a non-null handle of kind `ResourceKind.dynamicLibrary`.
* `dlsym(handle, name)` borrows `handle` (`resource_borrowed(handle)`) and
  returns an untracked pointer (`resource_return_none()`), binding no custody
  identity to the returned variable while marking it as an open callee
  (`Open::CallResult` / `Open::Cast` in `crates/qcore-c-gateway/src/indirect_calls.rs`).
* Any indirect call through a `dlsym`-returned function pointer resolves to an
  open candidate set (`covers = false`), so `joinOver false vs = .unknown`,
  recording `.unknown` in diagnostics and preventing `.safe` certification
  whether invoked before or after `dlclose(handle)`.

## Key theorems proved (zero `sorry`, zero project axioms)

1. **Verdict lattice (`Safe < Pending < Unknown < Unsafe`):**
   `joinOver false vs = .unknown`, `unknown` never classifies as `.safe`,
   and any safety defect (`leak`, `useAfterClose`, `kindMismatchedRelease`,
   `doubleRelease`) classifies as `.unsafe_` (`≠ .safe`).
2. **Leaked `dlopen` handle is non-Safe (`unsafe_`):**
   omitting `dlclose(h)` accuses `.leak` at exit and classifies as `.unsafe_`.
3. **`dlsym` after `dlclose` is non-Safe (`unsafe_`):**
   borrowing a closed `dynamic_library` handle accuses `.useAfterClose` and
   classifies as `.unsafe_`.
4. **Indirect call through a `dlsym`-returned function pointer is non-Safe:**
   invoking `sym` obtained from `dlsym(h, ...)` — whether before or after
   `dlclose(h)` — hits an open callee set (`joinOver false [] = .unknown`),
   records `.unknown`, and never certifies `.safe`.
5. **Freeing a `dlsym` result with `free`/`q_free` is non-Safe (`unknown`):**
   releasing an untracked `resource_return_none()` pointer records `.unknown`
   and never certifies `.safe`.
6. **Freeing a `dlopen` handle with `free`/`q_free` is non-Safe (`unsafe_`):**
   kind mismatch (`dynamicLibrary` vs. `heap`) discharges nothing, accuses
   `.kindMismatchedRelease` (plus `.leak` at exit), and classifies as `.unsafe_`.
7. **Guarded `dlopen` -> null check -> `dlsym` -> `dlclose` certifies `.safe`:**
   both the normal path (one or more live `dlsym` lookups followed by `dlclose`)
   and the NULL early-return path produce zero diagnostics and classify as `.safe`.
-/

namespace QCore.LibcDlsymHandleLifetime

/-! ## 1. Four-value verdict lattice (`§L21.2`) and open-callee join -/

/-- Four-value analysis verdict ordered `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone lattice join on `Verdict`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if a.rank ≤ b.rank then b else a

/-- Indirect-call candidate-set join (mirrors `indirect_calls::join_over`):
an open (`covers = false`) or empty candidate set yields `.unknown`. -/
def joinOver (covers : Bool) : List Verdict → Verdict
  | [] => .unknown
  | v :: vs => if covers then vs.foldl joinVerdict v else .unknown

theorem joinOver_open_is_unknown (vs : List Verdict) :
    joinOver false vs = .unknown := by
  cases vs <;> rfl

theorem joinOver_empty_is_unknown (covers : Bool) :
    joinOver covers [] = .unknown := rfl

/-! ## 2. Kinded handle custody + open-callee state -/

/-- Resource kinds relevant to `<dlfcn.h>` custody. -/
inductive ResourceKind where
  | heap
  | dynamicLibrary
  deriving DecidableEq, Repr

/-- Lifecycle status of an acquired resource site. -/
inductive SiteStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- Diagnostics emitted during handle-lifetime and indirect-call analysis. -/
inductive Diagnostic where
  | leak (site : Nat)
  | doubleRelease (site : Nat)
  | useAfterClose (site : Nat)
  | kindMismatchedRelease (site : Nat)
  | unknown
  deriving DecidableEq, Repr

/-- Safety-defect predicate (maps to `Verdict.unsafe_`). -/
def isSafetyDefect : Diagnostic → Bool
  | .leak _ => true
  | .doubleRelease _ => true
  | .useAfterClose _ => true
  | .kindMismatchedRelease _ => true
  | .unknown => false

/-- Classify a diagnostic list into the four-value verdict lattice. -/
def classify (ds : List Diagnostic) : Verdict :=
  if ds.any isSafetyDefect then .unsafe_
  else if .unknown ∈ ds then .unknown
  else .safe

theorem safety_defect_classifies_unsafe (ds : List Diagnostic) (d : Diagnostic)
    (hd : d ∈ ds) (hdef : isSafetyDefect d = true) :
    classify ds = .unsafe_ := by
  unfold classify
  have hany : ds.any isSafetyDefect = true := List.any_eq_true.mpr ⟨d, hd, hdef⟩
  simp [hany]

theorem unknown_never_classifies_safe (ds : List Diagnostic) (hu : .unknown ∈ ds) :
    classify ds ≠ .safe := by
  unfold classify
  by_cases hdef : ds.any isSafetyDefect = true
  · simp [hdef]
  · simp [hdef, hu]

/-- Pointwise function update at index `k`. -/
def update {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α :=
  fun x => if x = k then v else f x

/-- Combined custody and open-callee state. -/
structure LifetimeState where
  status : Nat → Option SiteStatus
  kind : Nat → ResourceKind
  binding : Nat → Option Nat
  mayFail : Nat → Bool
  openCallee : Nat → Bool
  diagnostics : List Diagnostic

/-- Operations for the `W43-LIBC-DLSYM-HANDLE-LIFETIME` conformance boundary. -/
inductive LifetimeOp where
  /-- `h = k_dlopen(path, mode)`: acquires a nullable `dynamicLibrary` handle. -/
  | dlopen (h site : Nat)
  /-- Null-check edge on `h`: `isNull = true` takes the NULL branch; `false` clears `mayFail`. -/
  | nullTest (h : Nat) (isNull : Bool)
  /-- `sym = k_dlsym(h, name)`: borrows `h`, binds no custody to `sym`
      (`resource_return_none()`), and marks `sym` as an open callee. -/
  | dlsym (sym h : Nat)
  /-- `k_dlclose(h)`: releases `h` under `ResourceKind.dynamicLibrary`. -/
  | dlclose (h : Nat)
  /-- `q_free(p)`: releases `p` under `ResourceKind.heap`. -/
  | free (p : Nat)
  /-- Indirect call through function pointer variable `fn`: consults
      `joinOver (!openCallee fn) []`; an open callee records `.unknown`. -/
  | callIndirect (fn : Nat)
  deriving DecidableEq, Repr

/-- Borrowed use of variable `x` (checks for use-after-close on released sites). -/
def stepBorrow (s : LifetimeState) (x : Nat) : LifetimeState :=
  match s.binding x with
  | none => s
  | some site =>
      match s.status site with
      | some .released =>
          { s with diagnostics := .useAfterClose site :: s.diagnostics }
      | _ => s

/-- Kinded release of variable `x` expecting `expectedKind`. -/
def stepRelease (s : LifetimeState) (x : Nat) (expectedKind : ResourceKind) : LifetimeState :=
  match s.binding x with
  | none =>
      { s with diagnostics := .unknown :: s.diagnostics }
  | some site =>
      if s.kind site ≠ expectedKind then
        { s with diagnostics := .kindMismatchedRelease site :: s.diagnostics }
      else
        match s.status site with
        | some .live =>
            { s with status := update s.status site (some .released) }
        | some .released =>
            { s with diagnostics := .doubleRelease site :: s.diagnostics }
        | none =>
            { s with diagnostics := .unknown :: s.diagnostics }

/-- Single-step transfer for `LifetimeOp`. -/
def step (s : LifetimeState) : LifetimeOp → LifetimeState
  | .dlopen h site =>
      { s with
        status := update s.status site (some .live)
        kind := update s.kind site .dynamicLibrary
        binding := update s.binding h (some site)
        mayFail := update s.mayFail site true
        openCallee := update s.openCallee h false }
  | .nullTest h isNull =>
      match s.binding h with
      | none => s
      | some site =>
          if isNull then
            { s with
              status := update s.status site none
              binding := update s.binding h none
              mayFail := update s.mayFail site false }
          else
            { s with mayFail := update s.mayFail site false }
  | .dlsym sym h =>
      let s1 := stepBorrow s h
      { s1 with
        binding := update s1.binding sym none
        openCallee := update s1.openCallee sym true }
  | .dlclose h =>
      stepRelease s h .dynamicLibrary
  | .free p =>
      stepRelease s p .heap
  | .callIndirect fn =>
      match joinOver (!s.openCallee fn) [] with
      | .safe => s
      | .pending | .unknown | .unsafe_ =>
          { s with diagnostics := .unknown :: s.diagnostics }

/-- Execute a list of operations from state `s`. -/
def runOps (s : LifetimeState) (ops : List LifetimeOp) : LifetimeState :=
  ops.foldl step s

/-- Collect exit diagnostics: any tracked site still `.live` accuses `.leak`. -/
def exitDiagnostics (s : LifetimeState) (sites : List Nat) : List Diagnostic :=
  let leaks := sites.filterMap fun site =>
    match s.status site with
    | some .live => some (.leak site)
    | _ => none
  leaks ++ s.diagnostics

/-- Final verdict of `s` over tracked sites `sites`. -/
def lifetimeVerdict (s : LifetimeState) (sites : List Nat) : Verdict :=
  classify (exitDiagnostics s sites)

/-! ## 3. General fail-closed soundness theorems -/

/-- `dlopen` acquires a live `dynamicLibrary` handle bound to `h` with `mayFail = true`. -/
theorem dlopen_acquires_live_dynamic_library (s : LifetimeState) (h site : Nat) :
    (step s (.dlopen h site)).binding h = some site
      ∧ (step s (.dlopen h site)).status site = some .live
      ∧ (step s (.dlopen h site)).kind site = .dynamicLibrary
      ∧ (step s (.dlopen h site)).mayFail site = true := by
  simp [step, update]

/-- `dlsym` binds no custody identity to `sym` and marks `sym` as an open callee. -/
theorem dlsym_marks_symbol_open_and_unbound (s : LifetimeState) (sym h : Nat) :
    (step s (.dlsym sym h)).binding sym = none
      ∧ (step s (.dlsym sym h)).openCallee sym = true := by
  simp [step, update]

/-- `dlclose(h)` preserves `openCallee sym = true` and `binding sym = none`. -/
theorem dlclose_preserves_open_symbol (s : LifetimeState) (sym h : Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.dlclose h)
    s2.openCallee sym = true ∧ s2.binding sym = none := by
  intro s1 s2
  have ⟨hbind, hopen⟩ := dlsym_marks_symbol_open_and_unbound s sym h
  simp only [s2, step, stepRelease]
  cases hb : s1.binding h with
  | none => exact ⟨hopen, hbind⟩
  | some site =>
      by_cases hk : s1.kind site ≠ .dynamicLibrary
      · simp [hk]; exact ⟨hopen, hbind⟩
      · simp only [hk, ↓reduceIte]
        cases hs : s1.status site with
        | none => exact ⟨hopen, hbind⟩
        | some st => cases st <;> exact ⟨hopen, hbind⟩

/-- Calling an open-callee variable yields `joinOver false [] = .unknown`,
records `.unknown` in diagnostics, and never certifies `.safe`. -/
theorem indirect_call_of_open_symbol_is_unknown (s : LifetimeState) (fn : Nat)
    (sites : List Nat)
    (hopen : s.openCallee fn = true) :
    joinOver (!s.openCallee fn) [] = .unknown
      ∧ .unknown ∈ (step s (.callIndirect fn)).diagnostics
      ∧ lifetimeVerdict (step s (.callIndirect fn)) sites ≠ .safe := by
  have hjoin : joinOver (!s.openCallee fn) [] = .unknown := by
    simp [hopen, joinOver_open_is_unknown]
  have hunk : .unknown ∈ (step s (.callIndirect fn)).diagnostics := by
    simp [step, hopen, joinOver_open_is_unknown]
  refine ⟨hjoin, hunk, ?_⟩
  unfold lifetimeVerdict exitDiagnostics
  exact unknown_never_classifies_safe _ (List.mem_append_right _ hunk)

/-- Invoking a `dlsym`-returned function pointer after `dlclose(h)` records
`.unknown` and never certifies `.safe`. -/
theorem indirect_call_after_dlclose_never_safe (s : LifetimeState) (sym h : Nat)
    (sites : List Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.dlclose h)
    let s3 := step s2 (.callIndirect sym)
    .unknown ∈ s3.diagnostics
      ∧ lifetimeVerdict s3 sites ≠ .safe := by
  intro s1 s2 s3
  have hopen : s2.openCallee sym = true := (dlclose_preserves_open_symbol s sym h).1
  have ⟨_, hunk, hns⟩ := indirect_call_of_open_symbol_is_unknown s2 sym sites hopen
  exact ⟨hunk, hns⟩

/-- Invoking a `dlsym`-returned function pointer even while `h` is still live
records `.unknown` and never certifies `.safe`. -/
theorem indirect_call_before_dlclose_never_safe (s : LifetimeState) (sym h : Nat)
    (sites : List Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.callIndirect sym)
    .unknown ∈ s2.diagnostics
      ∧ lifetimeVerdict s2 sites ≠ .safe := by
  intro s1 s2
  have hopen : s1.openCallee sym = true := (dlsym_marks_symbol_open_and_unbound s sym h).2
  have ⟨_, hunk, hns⟩ := indirect_call_of_open_symbol_is_unknown s1 sym sites hopen
  exact ⟨hunk, hns⟩

/-- Leaving a live `dlopen` handle unclosed at exit accuses `.leak` and
classifies as `.unsafe_` (`≠ .safe`). -/
theorem leaked_dlopen_handle_accuses_leak_and_never_safe (s : LifetimeState)
    (site : Nat) (sites : List Nat)
    (hmem : site ∈ sites)
    (hlive : s.status site = some .live) :
    .leak site ∈ exitDiagnostics s sites
      ∧ lifetimeVerdict s sites = .unsafe_
      ∧ lifetimeVerdict s sites ≠ .safe := by
  have hleak : .leak site ∈ exitDiagnostics s sites := by
    unfold exitDiagnostics
    apply List.mem_append_left
    exact List.mem_filterMap.mpr ⟨site, hmem, by simp [hlive]⟩
  have huns : lifetimeVerdict s sites = .unsafe_ :=
    safety_defect_classifies_unsafe _ (.leak site) hleak rfl
  refine ⟨hleak, huns, ?_⟩
  rw [huns]
  decide

/-- Calling `dlsym(h, ...)` on a closed `dynamicLibrary` handle accuses
`.useAfterClose` and classifies as `.unsafe_` (`≠ .safe`). -/
theorem dlsym_after_dlclose_accuses_useAfterClose_and_never_safe (s : LifetimeState)
    (sym h site : Nat) (sites : List Nat)
    (hb : s.binding h = some site)
    (hr : s.status site = some .released) :
    .useAfterClose site ∈ (step s (.dlsym sym h)).diagnostics
      ∧ lifetimeVerdict (step s (.dlsym sym h)) sites = .unsafe_
      ∧ lifetimeVerdict (step s (.dlsym sym h)) sites ≠ .safe := by
  have huac : .useAfterClose site ∈ (step s (.dlsym sym h)).diagnostics := by
    simp [step, stepBorrow, hb, hr]
  have huns : lifetimeVerdict (step s (.dlsym sym h)) sites = .unsafe_ :=
    safety_defect_classifies_unsafe _ (.useAfterClose site) (List.mem_append_right _ huac) rfl
  refine ⟨huac, huns, ?_⟩
  rw [huns]
  decide

/-- Freeing a `dlsym`-returned symbol pointer with `free`/`q_free` refuses
fail-closed (`.unknown`), leaves all site statuses unchanged, and never
certifies `.safe`. -/
theorem free_on_dlsym_result_refuses_fail_closed (s : LifetimeState) (sym h : Nat)
    (sites : List Nat) :
    let s1 := step s (.dlsym sym h)
    let s2 := step s1 (.free sym)
    s2.status = s1.status
      ∧ .unknown ∈ s2.diagnostics
      ∧ lifetimeVerdict s2 sites ≠ .safe := by
  intro s1 s2
  have hbind : s1.binding sym = none := (dlsym_marks_symbol_open_and_unbound s sym h).1
  have hstat : s2.status = s1.status := by
    simp [s2, step, stepRelease, hbind]
  have hunk : .unknown ∈ s2.diagnostics := by
    simp [s2, step, stepRelease, hbind]
  refine ⟨hstat, hunk, ?_⟩
  unfold lifetimeVerdict exitDiagnostics
  exact unknown_never_classifies_safe _ (List.mem_append_right _ hunk)

/-- Freeing a `dlopen` handle with `free`/`q_free` discharges nothing, accuses
`.kindMismatchedRelease`, and classifies as `.unsafe_` (`≠ .safe`). -/
theorem free_on_dlopen_handle_accuses_kindMismatchedRelease (s : LifetimeState)
    (h site : Nat) (sites : List Nat)
    (hb : s.binding h = some site)
    (hk : s.kind site = .dynamicLibrary) :
    (step s (.free h)).status = s.status
      ∧ .kindMismatchedRelease site ∈ (step s (.free h)).diagnostics
      ∧ lifetimeVerdict (step s (.free h)) sites = .unsafe_
      ∧ lifetimeVerdict (step s (.free h)) sites ≠ .safe := by
  have hstat : (step s (.free h)).status = s.status := by
    simp [step, stepRelease, hb, hk]
  have hkm : .kindMismatchedRelease site ∈ (step s (.free h)).diagnostics := by
    simp [step, stepRelease, hb, hk]
  have huns : lifetimeVerdict (step s (.free h)) sites = .unsafe_ :=
    safety_defect_classifies_unsafe _ (.kindMismatchedRelease site) (List.mem_append_right _ hkm) rfl
  refine ⟨hstat, hkm, huns, ?_⟩
  rw [huns]
  decide

/-! ## 4. Concrete witness programs (matching `libc_dlsym_handle_lifetime.rs`) -/

/-- Empty initial state with site `0` typed as `ResourceKind.dynamicLibrary`. -/
def initState : LifetimeState :=
  { status := fun _ => none
    kind := fun _ => .dynamicLibrary
    binding := fun _ => none
    mayFail := fun _ => false
    openCallee := fun _ => false
    diagnostics := [] }

/-- Positive control: `k_dlopen` -> non-NULL -> `k_dlsym` -> `k_dlclose`. -/
def safeGuardedProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .dlclose 0]

/-- Positive control: `k_dlopen` -> NULL branch early return. -/
def safeNullReturnProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 true]

/-- Positive control: `k_dlopen` -> non-NULL -> two `k_dlsym` lookups -> `k_dlclose`. -/
def safeMultipleDlsymProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .dlsym 2 0, .dlclose 0]

/-- Negative control 1: leaking `k_dlopen` handle without `k_dlclose`. -/
def leakedHandleProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0]

/-- Negative control 2: calling `k_dlsym` after `k_dlclose`. -/
def dlsymAfterDlcloseProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlclose 0, .dlsym 1 0]

/-- Negative control 3: invoking a `k_dlsym`-returned function pointer after `k_dlclose`. -/
def callDlsymAfterDlcloseProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .dlclose 0, .callIndirect 1]

/-- Negative control 4: freeing a `k_dlsym` result with `q_free`. -/
def freeDlsymResultProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .dlsym 1 0, .free 1, .dlclose 0]

/-- Negative control 5: freeing a `k_dlopen` handle with `q_free`. -/
def freeDlopenHandleProgram : List LifetimeOp :=
  [.dlopen 0 0, .nullTest 0 false, .free 0]

/-- Witness: guarded `k_dlopen` -> `k_dlsym` -> `k_dlclose` certifies `.safe`. -/
theorem witness_safe_guarded :
    exitDiagnostics (runOps initState safeGuardedProgram) [0] = []
      ∧ lifetimeVerdict (runOps initState safeGuardedProgram) [0] = .safe := by
  decide

/-- Witness: NULL-branch early return after `k_dlopen` certifies `.safe`. -/
theorem witness_safe_null_return :
    exitDiagnostics (runOps initState safeNullReturnProgram) [0] = []
      ∧ lifetimeVerdict (runOps initState safeNullReturnProgram) [0] = .safe := by
  decide

/-- Witness: multiple `k_dlsym` lookups while handle is live then `k_dlclose` certifies `.safe`. -/
theorem witness_safe_multiple_dlsym :
    exitDiagnostics (runOps initState safeMultipleDlsymProgram) [0] = []
      ∧ lifetimeVerdict (runOps initState safeMultipleDlsymProgram) [0] = .safe := by
  decide

/-- Witness: leaking `k_dlopen` handle accuses `.leak` and classifies as `.unsafe_` (`≠ .safe`). -/
theorem witness_leaked_handle :
    .leak 0 ∈ exitDiagnostics (runOps initState leakedHandleProgram) [0]
      ∧ lifetimeVerdict (runOps initState leakedHandleProgram) [0] = .unsafe_
      ∧ lifetimeVerdict (runOps initState leakedHandleProgram) [0] ≠ .safe := by
  decide

/-- Witness: `k_dlsym` after `k_dlclose` accuses `.useAfterClose` and classifies as `.unsafe_` (`≠ .safe`). -/
theorem witness_dlsym_after_dlclose :
    .useAfterClose 0 ∈ exitDiagnostics (runOps initState dlsymAfterDlcloseProgram) [0]
      ∧ lifetimeVerdict (runOps initState dlsymAfterDlcloseProgram) [0] = .unsafe_
      ∧ lifetimeVerdict (runOps initState dlsymAfterDlcloseProgram) [0] ≠ .safe := by
  decide

/-- Witness: invoking a `k_dlsym`-returned function pointer after `k_dlclose`
records `.unknown` and classifies as `.unknown` (`≠ .safe`). -/
theorem witness_call_dlsym_after_dlclose :
    .unknown ∈ exitDiagnostics (runOps initState callDlsymAfterDlcloseProgram) [0]
      ∧ lifetimeVerdict (runOps initState callDlsymAfterDlcloseProgram) [0] = .unknown
      ∧ lifetimeVerdict (runOps initState callDlsymAfterDlcloseProgram) [0] ≠ .safe := by
  decide

/-- Witness: `q_free(sym)` on a `k_dlsym` result records `.unknown` and
classifies as `.unknown` (`≠ .safe`). -/
theorem witness_free_dlsym_result :
    .unknown ∈ exitDiagnostics (runOps initState freeDlsymResultProgram) [0]
      ∧ lifetimeVerdict (runOps initState freeDlsymResultProgram) [0] = .unknown
      ∧ lifetimeVerdict (runOps initState freeDlsymResultProgram) [0] ≠ .safe := by
  decide

/-- Witness: `q_free(h)` on a `k_dlopen` handle accuses `.kindMismatchedRelease`
and `.leak`, classifying as `.unsafe_` (`≠ .safe`). -/
theorem witness_free_dlopen_handle :
    .kindMismatchedRelease 0 ∈ exitDiagnostics (runOps initState freeDlopenHandleProgram) [0]
      ∧ .leak 0 ∈ exitDiagnostics (runOps initState freeDlopenHandleProgram) [0]
      ∧ lifetimeVerdict (runOps initState freeDlopenHandleProgram) [0] = .unsafe_
      ∧ lifetimeVerdict (runOps initState freeDlopenHandleProgram) [0] ≠ .safe := by
  decide

end QCore.LibcDlsymHandleLifetime

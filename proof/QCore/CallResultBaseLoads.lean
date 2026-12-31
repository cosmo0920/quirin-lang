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

import QCore.BorrowedPathLocal

/-!
# Call-result base roots for borrowed-path locals (card K5-CALL-RESULT-BASE-LOADS, gateway rule 77)

Extends `QCore.BorrowedPathLocal` (card K5-LOCAL-ORIGIN-ALIASES, gateway rule 77)
with a second root class: an automatic local whose **only** binding in the
function is a direct contracted call returning `ResourceReturnMode::None` or
`ResourceReturnMode::Derived { .. }` (with all `Borrowed` parameters, no hidden
custody clauses, never released, and for `Derived` over a live unreleased base).

Member loads through such a call-result root (`cur = thctx->contexts`,
`res = v->data.ptr`) are admitted under rule 77's existing member-load closure,
while `Owned`/`Reallocated`/uncontracted calls, `Derived` results whose base is
released, and rebound locals are refused fail-closed.

## What is proved

* **Decision table & vectors** (`call_result_root_vectors_hold`): exact parity
  with `borrowed_path_local::admits_call_result_root` and
  `borrowed_path_local::CALL_RESULT_ROOT_VECTORS`.
* **Fail-closed refusals**:
  * `owned_or_other_call_result_refused`: an `Owned` / `Reallocated` /
    uncontracted call result is refused;
  * `derived_released_base_refused`: a `Derived` call result whose base may be
    released is refused;
  * `rebound_local_refused`: a local with more than one binding (rebound on
    another path) is refused;
  * `non_borrowed_param_refused`, `disallowed_use_refused`,
    `released_local_refused`: custody-taking calls, non-read uses, and released
    locals are refused.
* **Closure soundness** (`every_call_result_loaded_local_holds_an_untracked_value`):
  given the callee contract premise that a `None` or live-base `Derived`
  contracted call result carries no owned custody, every local admitted by
  member loads from formal roots and admitted call-result roots holds an
  untracked value along any run of admitted writes.
* **No leak or double-release** (`call_result_loaded_local_cannot_leak_or_double_release`):
  for an admitted local with an untracked binding, neither a null test nor a
  `return` touches any custody obligation, and a release of it still refuses.
-/

namespace QCore.CallResultBaseLoads

open QCore.BorrowedPathLocal

/-! ## Call-result root admission table -/

/-- Return-mode classification of the single contracted call binding a candidate
call-result root (`borrowed_path_local::CallResultMode`). -/
inductive CallResultMode where
  | none
  | derivedLiveBase
  | derivedReleasedBase
  | ownedOrOther
  deriving DecidableEq, Repr

/-- Whether a return mode carries no owned custody and has a live base. -/
def modeAdmits : CallResultMode → Bool
  | .none => true
  | .derivedLiveBase => true
  | .derivedReleasedBase => false
  | .ownedOrOther => false

/-- `borrowed_path_local::admits_call_result_root`. -/
def admitsCallResultRoot
    (singleCallBinding allBorrowedParams : Bool)
    (mode : CallResultMode)
    (usesAdmitted neverReleased : Bool) : Bool :=
  singleCallBinding && allBorrowedParams && modeAdmits mode && usesAdmitted && neverReleased

/-- Representative decision vectors, mirrored by
`borrowed_path_local::CALL_RESULT_ROOT_VECTORS`. -/
def callResultRootVectors : List (Bool × Bool × CallResultMode × Bool × Bool × Bool) :=
  [ (true, true, .none, true, true, true)
  , (true, true, .derivedLiveBase, true, true, true)
  , (true, true, .derivedReleasedBase, true, true, false)
  , (true, true, .ownedOrOther, true, true, false)
  , (false, true, .none, true, true, false)
  , (false, true, .derivedLiveBase, true, true, false)
  , (true, false, .none, true, true, false)
  , (true, false, .derivedLiveBase, true, true, false)
  , (true, true, .none, false, true, false)
  , (true, true, .none, true, false, false)
  , (true, true, .derivedLiveBase, false, true, false)
  , (true, true, .derivedLiveBase, true, false, false) ]

theorem call_result_root_vectors_hold :
    callResultRootVectors.all (fun (s, b, m, u, nr, expected) =>
      admitsCallResultRoot s b m u nr == expected) = true := by
  decide

/-! ## Fail-closed refusal theorems -/

theorem owned_or_other_call_result_refused (s b u nr : Bool) :
    admitsCallResultRoot s b .ownedOrOther u nr = false := by
  cases s <;> cases b <;> cases u <;> cases nr <;> rfl

theorem derived_released_base_refused (s b u nr : Bool) :
    admitsCallResultRoot s b .derivedReleasedBase u nr = false := by
  cases s <;> cases b <;> cases u <;> cases nr <;> rfl

theorem rebound_local_refused (b : Bool) (m : CallResultMode) (u nr : Bool) :
    admitsCallResultRoot false b m u nr = false := by
  rfl

theorem non_borrowed_param_refused (s : Bool) (m : CallResultMode) (u nr : Bool) :
    admitsCallResultRoot s false m u nr = false := by
  cases s <;> rfl

theorem disallowed_use_refused (s b : Bool) (m : CallResultMode) (nr : Bool) :
    admitsCallResultRoot s b m false nr = false := by
  cases s <;> cases b <;> cases m <;> rfl

theorem released_local_refused (s b : Bool) (m : CallResultMode) (u : Bool) :
    admitsCallResultRoot s b m u false = false := by
  cases s <;> cases b <;> cases m <;> cases u <;> rfl

theorem admitted_call_result_root_characterization
    (s b : Bool) (m : CallResultMode) (u nr : Bool) :
    admitsCallResultRoot s b m u nr = true ↔
      s = true ∧ b = true ∧ (m = .none ∨ m = .derivedLiveBase) ∧ u = true ∧ nr = true := by
  cases s <;> cases b <;> cases m <;> cases u <;> cases nr <;> simp [admitsCallResultRoot, modeAdmits]

/-! ## Closure soundness with call-result roots -/

/-- Pointer expressions extended with a call-result root base (`callRoot c`). -/
inductive CPExpr where
  | formalRoot (r : Nat)
  | callRoot (c : Nat)
  | loc (l : Nat)
  | load (base : CPExpr) (field : Nat)
  deriving DecidableEq, Repr

/-- Values written to a candidate loaded local. Bare formal roots and bare
call-result roots are NOT admitted as copies: only loads through them are. -/
inductive CWExpr where
  | null
  | lit (a : Nat)
  | val (e : CPExpr)
  | other
  deriving DecidableEq, Repr

/-- Memory extended with the single value returned to each call-result root. -/
structure CallRootMemory where
  base : Memory
  callRootValue : Nat → Nat

def evalCP (m : CallRootMemory) (env : Nat → Nat) : CPExpr → Nat
  | .formalRoot r => m.base.rootValue r
  | .callRoot c => m.callRootValue c
  | .loc l => env l
  | .load e f => m.base.heap (evalCP m env e) f

/-- Every name a pointer expression reaches is an admitted formal root,
an admitted call-result root, or an admitted loaded local. -/
def CPExpr.admitted (formalRoots callRoots locals : Nat → Bool) : CPExpr → Bool
  | .formalRoot r => formalRoots r
  | .callRoot c => callRoots c
  | .loc l => locals l
  | .load e _ => e.admitted formalRoots callRoots locals

/-- Extended rule-77 value admissibility: bare formal roots and bare call-result
roots are withheld; loads through them, copies of admitted locals, null, and
literals are admitted. -/
def CWExpr.admissible (formalRoots callRoots locals : Nat → Bool) : CWExpr → Bool
  | .null => true
  | .lit _ => true
  | .val (.formalRoot _) => false
  | .val (.callRoot _) => false
  | .val e => e.admitted formalRoots callRoots locals
  | .other => false

theorem bare_call_root_copy_withheld (formalRoots callRoots locals : Nat → Bool) (c : Nat) :
    CWExpr.admissible formalRoots callRoots locals (.val (.callRoot c)) = false :=
  rfl

theorem load_from_admitted_call_root_is_admissible
    (formalRoots callRoots locals : Nat → Bool) (c f : Nat) (hc : callRoots c = true) :
    CWExpr.admissible formalRoots callRoots locals (.val (.load (.callRoot c) f)) = true := by
  simp [CWExpr.admissible, CPExpr.admitted, hc]

theorem nested_load_from_admitted_call_root_is_admissible
    (formalRoots callRoots locals : Nat → Bool) (c f1 f2 : Nat) (hc : callRoots c = true) :
    CWExpr.admissible formalRoots callRoots locals
      (.val (.load (.load (.callRoot c) f1) f2)) = true := by
  simp [CWExpr.admissible, CPExpr.admitted, hc]

def assignCP (m : CallRootMemory) (env : Nat → Nat) (l : Nat) (w : CWExpr) : Nat → Nat :=
  fun x => if x = l then
      (match w with
        | .null => 0
        | .lit a => a
        | .val e => evalCP m env e
        | .other => 0)
    else env x

/-- Callee contract premise: a `None` or live-base `Derived` contracted call
with all-borrowed parameters returns a value carrying no owned custody. -/
def CallResultUntracked (tracked : Nat → Bool) (m : CallRootMemory)
    (singleBinding allBorrowed : Nat → Bool) (mode : Nat → CallResultMode)
    (usesAdmitted neverReleased : Nat → Bool) : Prop :=
  ∀ c,
    admitsCallResultRoot (singleBinding c) (allBorrowed c) (mode c)
      (usesAdmitted c) (neverReleased c) = true →
    tracked (m.callRootValue c) = false

theorem evalCP_untracked (tracked : Nat → Bool) (m : CallRootMemory)
    (formalRoots callRoots locals : Nat → Bool) (env : Nat → Nat)
    (hp : LoadsStayUntracked tracked m.base)
    (hr : ∀ r, formalRoots r = true → tracked (m.base.rootValue r) = false)
    (hc : ∀ c, callRoots c = true → tracked (m.callRootValue c) = false)
    (hl : Untracked tracked locals env) :
    ∀ e : CPExpr, e.admitted formalRoots callRoots locals = true →
      tracked (evalCP m env e) = false := by
  intro e
  induction e with
  | formalRoot r => intro h; exact hr r h
  | callRoot c => intro h; exact hc c h
  | loc l => intro h; exact hl l h
  | load e f ih =>
      intro h
      exact hp _ f (ih h)

theorem an_admitted_cp_write_keeps_every_local_untracked (tracked : Nat → Bool)
    (m : CallRootMemory) (formalRoots callRoots locals : Nat → Bool) (env : Nat → Nat)
    (hp : LoadsStayUntracked tracked m.base)
    (hr : ∀ r, formalRoots r = true → tracked (m.base.rootValue r) = false)
    (hc : ∀ c, callRoots c = true → tracked (m.callRootValue c) = false)
    (hlit : ∀ a, tracked a = false) (h0 : tracked 0 = false)
    (hl : Untracked tracked locals env) (l : Nat) (w : CWExpr)
    (hw : w.admissible formalRoots callRoots locals = true) :
    Untracked tracked locals (assignCP m env l w) := by
  intro x hx
  unfold assignCP
  by_cases hxl : x = l
  · simp only [hxl, ite_true]
    cases w with
    | null => exact h0
    | lit a => exact hlit a
    | other => exact h0
    | val e =>
        simp only
        cases e with
        | formalRoot r => simp [CWExpr.admissible] at hw
        | callRoot c => simp [CWExpr.admissible] at hw
        | loc k =>
            exact evalCP_untracked tracked m formalRoots callRoots locals env hp hr hc hl (.loc k)
              (by simpa [CWExpr.admissible] using hw)
        | load b f =>
            exact evalCP_untracked tracked m formalRoots callRoots locals env hp hr hc hl
              (.load b f) (by simpa [CWExpr.admissible] using hw)
  · simp only [hxl, ite_false]
    exact hl x hx

/-- A run of writes to admitted locals. -/
def runCP (m : CallRootMemory) (env : Nat → Nat) : List (Nat × CWExpr) → Nat → Nat
  | [] => env
  | (l, w) :: rest => runCP m (assignCP m env l w) rest

/-- Closure soundness: along any run of admitted writes where every call-result
root satisfies `admitsCallResultRoot`, every admitted local holds an untracked
value carrying no owned custody. -/
theorem every_call_result_loaded_local_holds_an_untracked_value
    (tracked : Nat → Bool) (m : CallRootMemory)
    (formalRoots locals : Nat → Bool)
    (singleBinding allBorrowed : Nat → Bool) (mode : Nat → CallResultMode)
    (usesAdmitted neverReleased : Nat → Bool)
    (hp : LoadsStayUntracked tracked m.base)
    (hr : ∀ r, formalRoots r = true → tracked (m.base.rootValue r) = false)
    (hcall : CallResultUntracked tracked m singleBinding allBorrowed mode
      usesAdmitted neverReleased)
    (hlit : ∀ a, tracked a = false) (h0 : tracked 0 = false)
    (prog : List (Nat × CWExpr))
    (hprog : ∀ p ∈ prog,
      locals p.1 = true ∧
      p.2.admissible formalRoots
        (fun c => admitsCallResultRoot (singleBinding c) (allBorrowed c) (mode c)
          (usesAdmitted c) (neverReleased c))
        locals = true)
    (env : Nat → Nat) (hl : Untracked tracked locals env) :
    Untracked tracked locals (runCP m env prog) := by
  let callRoots : Nat → Bool := fun c =>
    admitsCallResultRoot (singleBinding c) (allBorrowed c) (mode c)
      (usesAdmitted c) (neverReleased c)
  have hc : ∀ c, callRoots c = true → tracked (m.callRootValue c) = false := hcall
  induction prog generalizing env with
  | nil => simpa [runCP] using hl
  | cons p rest ih =>
      obtain ⟨l, w⟩ := p
      simp only [runCP]
      apply ih
      · intro q hq
        exact hprog q (List.mem_cons_of_mem _ hq)
      · exact an_admitted_cp_write_keeps_every_local_untracked tracked m formalRoots callRoots
          locals env hp hr hc hlit h0 hl l w (hprog (l, w) List.mem_cons_self).2

/-- A local admitted through a call-result root cannot leak or double-release:
null-testing it leaves every custody obligation unchanged, returning it escapes
nothing, and releasing it still refuses. -/
theorem call_result_loaded_local_cannot_leak_or_double_release
    (st : State) (x : Nat) (b : Binding) (assumeNull : Bool)
    (hb : st.bindings x = some b) (ht : b.untrackedIn st = true) :
    (guard true st x assumeNull).1.obligations = st.obligations ∧
    returned true st x = ([], false) ∧
    release st x = .refused := by
  refine ⟨the_guard_touches_no_obligation true st x assumeNull,
          returning_an_untracked_local_escapes_nothing st x b hb ht,
          a_release_of_an_untracked_local_still_refuses st x b hb ht⟩

end QCore.CallResultBaseLoads

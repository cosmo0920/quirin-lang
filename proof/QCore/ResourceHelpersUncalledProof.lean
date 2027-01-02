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

import QCore.ResourceCalls

/-!
# Card `RESOURCE-HELPERS-UNCALLED-PROOF`: standalone helper contract verification independent of caller reachability

Formalizes the fail-closed soundness of standalone resource-helper contract
verification when a helper function is uncalled or public (not reached from a
closed entry), paired with:

* `QCore.ResourceCalls` (access permissions, affine owned slots, borrowed-return
  refusal, minimum-extent obligations, transitive effects),
* `crates/qcore-c-gateway/src/legacy_c.rs` and `legacy_summary.rs` (every
  defined function in the unit is checked against its contract in force and
  folded into the unit verdict regardless of caller reachability),
* `crates/qcore-c-gateway/tests/resource_helpers_uncalled_proof.rs` (LLP64-safe
  gateway conformance controls for valid, leaking, double-freeing, and
  contract-violating uncalled helpers).

## What this module proves

1. **Four-value fail-closed verdict lattice (`HelperVerdict`, `joinVerdict`, `unitVerdict`)**:
   - `safe < pending < unknown < unsafeVerdict` (§L21.2).
   - A translation unit is `safe` if and only if **every** defined function in
     the unit—including uncalled and public helpers—certifies `safe`
     (`unitVerdict_safe_iff`, `uncalled_defective_helper_poisons_unit`).
2. **Standalone universal-obligation helper verifier (`verifyStandalone`)**:
   - Seeds the symbolic entry state strictly from the helper's `HelperContract`
     (parameter custody modes + minimum-extent preconditions + declared effects),
     with zero dependence on caller sites or call-graph reachability
     (`verifyStandalone_independent_of_callers`).
   - Enforces fail-closed monotonicity (`stepOp_preserves_non_safe`,
     `runOps_preserves_non_safe`): once an operation faults or hits an
     unmodeled construct, no later operation or exit check can recover `safe`.
   - Enforces universal argument discharge (`universal_extent_discharge`):
     every symbolic access `offset < minExtent` discharged against the contract's
     minimum-extent precondition holds for every concrete caller argument
     satisfying `ArgSatisfies` (including external/unseen callers).
3. **Positive and negative controls (uncalled helpers)**:
   - Valid uncalled release helper and valid uncalled allocating-return helper
     certify `safe` (`valid_uncalled_release_helper_is_safe`,
     `valid_uncalled_alloc_return_helper_is_safe`).
   - Leaking owned parameter, leaking local allocation, double-freeing an owned
     parameter, releasing a borrowed parameter, writing through a read-only
     borrow, escaping a borrow as an owned return, and out-of-contract-bound
     access all fail closed (never `safe`) and poison `unitVerdict`.
-/

namespace QCore.ResourceHelpersUncalledProof

open QCore.ResourceCalls

/-- Four-value fail-closed verdict lattice (`safe < pending < unknown < unsafeVerdict`). -/
inductive HelperVerdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Lattice join in `safe < pending < unknown < unsafeVerdict`. -/
def joinVerdict : HelperVerdict → HelperVerdict → HelperVerdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_safe_iff (a b : HelperVerdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_non_safe_left {a : HelperVerdict} (b : HelperVerdict)
    (h : a ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).1

theorem joinVerdict_non_safe_right (a : HelperVerdict) {b : HelperVerdict}
    (h : b ≠ .safe) : joinVerdict a b ≠ .safe := by
  intro hs
  exact h ((joinVerdict_safe_iff a b).mp hs).2

/-- Whole-unit verdict folded across every defined function (called or uncalled). -/
def unitVerdict : List HelperVerdict → HelperVerdict
  | [] => .safe
  | v :: vs => joinVerdict v (unitVerdict vs)

theorem unitVerdict_safe_iff (vs : List HelperVerdict) :
    unitVerdict vs = .safe ↔ ∀ v ∈ vs, v = .safe := by
  induction vs with
  | nil => simp [unitVerdict]
  | cons v rest ih =>
    simp only [unitVerdict, joinVerdict_safe_iff, ih, List.mem_cons, forall_eq_or_imp]

theorem uncalled_defective_helper_poisons_unit (vs : List HelperVerdict) (v : HelperVerdict)
    (hmem : v ∈ vs) (hdef : v ≠ .safe) : unitVerdict vs ≠ .safe := by
  intro hs
  exact hdef ((unitVerdict_safe_iff vs).mp hs v hmem)

/-- Parameter custody & minimum-extent obligation in a standalone helper contract. -/
inductive ParamContract where
  | released (minExtent : Nat)
  | borrowedRead (minExtent : Nat)
  | borrowedWrite (minExtent : Nat)
  | scalar
  deriving DecidableEq, Repr

/-- Return custody obligation in a standalone helper contract. -/
inductive ReturnContract where
  | none
  | owned (minExtent : Nat)
  deriving DecidableEq, Repr

/-- Standalone resource-helper contract (interface only; no caller sites). -/
structure HelperContract where
  params : List ParamContract
  ret : ReturnContract
  declaredEffects : Effects
  deriving DecidableEq, Repr

/-- A concrete caller argument presented at an arbitrary (possibly external) call site. -/
structure ConcreteArg where
  mode : Mode
  slot : OwnedSlot
  extent : Nat
  deriving DecidableEq, Repr

/-- Universal argument precondition that any caller must satisfy for `p`. -/
def ArgSatisfies (p : ParamContract) (a : ConcreteArg) : Prop :=
  match p with
  | .released m => a.mode = .owned ∧ a.slot = .live ∧ m ≤ a.extent
  | .borrowedRead m => a.mode = .readLoan ∧ m ≤ a.extent
  | .borrowedWrite m => a.mode = .writeLoan ∧ m ≤ a.extent
  | .scalar => a.mode = .scalar

def ParamContract.mode : ParamContract → Mode
  | .released _ => .owned
  | .borrowedRead _ => .readLoan
  | .borrowedWrite _ => .writeLoan
  | .scalar => .scalar

def ParamContract.minExtent : ParamContract → Nat
  | .released m => m
  | .borrowedRead m => m
  | .borrowedWrite m => m
  | .scalar => 0

theorem universal_extent_discharge (p : ParamContract) (a : ConcreteArg) (offset : Nat)
    (hsat : ArgSatisfies p a) (hbound : extentAdmitted (offset + 1) p.minExtent = true)
    (hres : p ≠ .scalar) : offset < a.extent := by
  have hle : offset + 1 ≤ p.minExtent := admitted_extent_discharges_the_minimum _ _ hbound
  cases p with
  | released m =>
    have hma : m ≤ a.extent := hsat.2.2
    simp only [ParamContract.minExtent] at hle
    omega
  | borrowedRead m =>
    have hma : m ≤ a.extent := hsat.2
    simp only [ParamContract.minExtent] at hle
    omega
  | borrowedWrite m =>
    have hma : m ≤ a.extent := hsat.2
    simp only [ParamContract.minExtent] at hle
    omega
  | scalar => exact False.elim (hres rfl)

/-- Symbolic slot tracked for a formal parameter during standalone helper checking. -/
structure ParamSlot where
  mode : Mode
  slot : Option OwnedSlot
  minExtent : Nat
  deriving DecidableEq, Repr

/-- Symbolic slot tracked for a locally allocated resource. -/
structure LocalSlot where
  id : Nat
  slot : OwnedSlot
  extent : Nat
  deriving DecidableEq, Repr

/-- Operations in a standalone resource-helper body. -/
inductive HelperOp where
  | readParam (idx offset : Nat)
  | writeParam (idx offset : Nat)
  | releaseParam (idx : Nat)
  | allocLocal (id extent : Nat)
  | releaseLocal (id : Nat)
  | returnOwnedParam (idx : Nat)
  | returnOwnedLocal (id : Nat)
  | returnNone
  | unsupported
  deriving DecidableEq, Repr

/-- Abstract checker state for standalone helper verification. -/
structure HelperState where
  params : List ParamSlot
  locals : List LocalSlot
  returned : Option (Option Nat) -- `none` = not returned; `some none` = unit; `some (some ext)` = owned
  observedEffects : Effects
  verdict : HelperVerdict
  deriving DecidableEq, Repr

def seedParam : ParamContract → ParamSlot
  | .released m => { mode := .owned, slot := some .live, minExtent := m }
  | .borrowedRead m => { mode := .readLoan, slot := none, minExtent := m }
  | .borrowedWrite m => { mode := .writeLoan, slot := none, minExtent := m }
  | .scalar => { mode := .scalar, slot := none, minExtent := 0 }

/-- Seed the standalone entry state strictly from the helper contract. -/
def seedEntry (c : HelperContract) : HelperState :=
  { params := c.params.map seedParam
    locals := []
    returned := none
    observedEffects := ⟨false, false⟩
    verdict := .safe }

def updateParam (ps : List ParamSlot) (idx : Nat) (p : ParamSlot) : List ParamSlot :=
  ps.set idx p

def findLocal (ls : List LocalSlot) (id : Nat) : Option LocalSlot :=
  ls.find? (fun l => l.id == id)

def setLocalSlot (ls : List LocalSlot) (id : Nat) (s : OwnedSlot) : List LocalSlot :=
  ls.map (fun l => if l.id == id then { l with slot := s } else l)

def liveOwnerCount (st : HelperState) : Nat :=
  (st.params.filter (fun p => p.slot == some .live)).length +
  (st.locals.filter (fun l => l.slot == .live)).length

/-- Single-step transfer function for standalone helper checking. -/
def stepOp (st : HelperState) (op : HelperOp) : HelperState :=
  if st.returned.isSome then
    { st with verdict := joinVerdict st.verdict .unknown }
  else
    match op with
    | .readParam idx offset =>
      match st.params[idx]? with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some p =>
        if !permits p.mode .read then
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        else if p.mode == .owned && p.slot != some .live then
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        else if !extentAdmitted (offset + 1) p.minExtent then
          { st with verdict := joinVerdict st.verdict .unknown }
        else
          st
    | .writeParam idx offset =>
      match st.params[idx]? with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some p =>
        if !permits p.mode .write then
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        else if p.mode == .owned && p.slot != some .live then
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        else if !extentAdmitted (offset + 1) p.minExtent then
          { st with verdict := joinVerdict st.verdict .unknown }
        else
          { st with observedEffects := st.observedEffects.union ⟨false, true⟩ }
    | .releaseParam idx =>
      match st.params[idx]? with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some p =>
        match p.mode, p.slot with
        | .owned, some s =>
          match dropOwned s with
          | some s' => { st with params := updateParam st.params idx { p with slot := some s' } }
          | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        | _, _ =>
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .allocLocal id extent =>
      if extent == 0 then
        { st with verdict := joinVerdict st.verdict .unknown }
      else if (findLocal st.locals id).isSome then
        { st with verdict := joinVerdict st.verdict .unknown }
      else
        { st with
          locals := { id := id, slot := .live, extent := extent } :: st.locals
          observedEffects := st.observedEffects.union ⟨true, false⟩ }
    | .releaseLocal id =>
      match findLocal st.locals id with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some l =>
        match dropOwned l.slot with
        | some s' => { st with locals := setLocalSlot st.locals id s' }
        | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .returnOwnedParam idx =>
      match st.params[idx]? with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some p =>
        if !canReturnOwned p.mode then
          { st with verdict := joinVerdict st.verdict .unsafeVerdict }
        else
          match p.slot with
          | some s =>
            match moveOwned s with
            | some s' =>
              { st with
                params := updateParam st.params idx { p with slot := some s' }
                returned := some (some p.minExtent) }
            | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
          | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .returnOwnedLocal id =>
      match findLocal st.locals id with
      | none => { st with verdict := joinVerdict st.verdict .unknown }
      | some l =>
        match moveOwned l.slot with
        | some s' =>
          { st with
            locals := setLocalSlot st.locals id s'
            returned := some (some l.extent) }
        | none => { st with verdict := joinVerdict st.verdict .unsafeVerdict }
    | .returnNone =>
      { st with returned := some none }
    | .unsupported =>
      { st with verdict := joinVerdict st.verdict .unknown }

def runOps (st : HelperState) : List HelperOp → HelperState
  | [] => st
  | op :: ops => runOps (stepOp st op) ops

/-- Exit check: zero live owned slots, return contract discharged, declared effects admit observed. -/
def finalizeHelper (c : HelperContract) (st : HelperState) : HelperVerdict :=
  let vLeak :=
    if liveOwnerCount st == 0 then st.verdict
    else joinVerdict st.verdict .unsafeVerdict
  let vRet :=
    match c.ret, st.returned with
    | .none, some none => vLeak
    | .owned reqExt, some (some actExt) =>
      if extentAdmitted reqExt actExt then vLeak
      else joinVerdict vLeak .unknown
    | _, _ => joinVerdict vLeak .unsafeVerdict
  if Effects.admits c.declaredEffects st.observedEffects then vRet
  else joinVerdict vRet .unknown

/-- Standalone helper verifier: depends solely on `(c, ops)`, never on caller reachability. -/
def verifyStandalone (c : HelperContract) (ops : List HelperOp) : HelperVerdict :=
  finalizeHelper c (runOps (seedEntry c) ops)

/-! ### Fail-closed monotonicity -/

theorem stepOp_preserves_non_safe (st : HelperState) (op : HelperOp)
    (h : st.verdict ≠ .safe) : (stepOp st op).verdict ≠ .safe := by
  unfold stepOp
  split
  · exact joinVerdict_non_safe_left .unknown h
  · cases op with
    | readParam idx offset =>
      dsimp only
      cases hget : st.params[idx]? with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some p =>
        dsimp only
        split
        · exact joinVerdict_non_safe_left .unsafeVerdict h
        · split
          · exact joinVerdict_non_safe_left .unsafeVerdict h
          · split
            · exact joinVerdict_non_safe_left .unknown h
            · exact h
    | writeParam idx offset =>
      dsimp only
      cases hget : st.params[idx]? with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some p =>
        dsimp only
        split
        · exact joinVerdict_non_safe_left .unsafeVerdict h
        · split
          · exact joinVerdict_non_safe_left .unsafeVerdict h
          · split
            · exact joinVerdict_non_safe_left .unknown h
            · exact h
    | releaseParam idx =>
      dsimp only
      cases hget : st.params[idx]? with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some p =>
        dsimp only
        cases hm : p.mode <;> cases hs : p.slot <;> dsimp only
        all_goals
          first
          | exact joinVerdict_non_safe_left .unsafeVerdict h
          | (rename_i s; cases hd : dropOwned s with
             | none => exact joinVerdict_non_safe_left .unsafeVerdict h
             | some s' => exact h)
    | allocLocal id extent =>
      dsimp only
      split
      · exact joinVerdict_non_safe_left .unknown h
      · split
        · exact joinVerdict_non_safe_left .unknown h
        · exact h
    | releaseLocal id =>
      dsimp only
      cases hf : findLocal st.locals id with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some l =>
        dsimp only
        cases hd : dropOwned l.slot with
        | none => exact joinVerdict_non_safe_left .unsafeVerdict h
        | some s' => exact h
    | returnOwnedParam idx =>
      dsimp only
      cases hget : st.params[idx]? with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some p =>
        dsimp only
        split
        · exact joinVerdict_non_safe_left .unsafeVerdict h
        · cases hs : p.slot with
          | none => exact joinVerdict_non_safe_left .unsafeVerdict h
          | some s =>
            dsimp only
            cases hm : moveOwned s with
            | none => exact joinVerdict_non_safe_left .unsafeVerdict h
            | some s' => exact h
    | returnOwnedLocal id =>
      dsimp only
      cases hf : findLocal st.locals id with
      | none => exact joinVerdict_non_safe_left .unknown h
      | some l =>
        dsimp only
        cases hm : moveOwned l.slot with
        | none => exact joinVerdict_non_safe_left .unsafeVerdict h
        | some s' => exact h
    | returnNone => exact h
    | unsupported => exact joinVerdict_non_safe_left .unknown h

theorem runOps_preserves_non_safe (st : HelperState) (ops : List HelperOp)
    (h : st.verdict ≠ .safe) : (runOps st ops).verdict ≠ .safe := by
  induction ops generalizing st with
  | nil => exact h
  | cons op rest ih =>
    exact ih (stepOp st op) (stepOp_preserves_non_safe st op h)

theorem finalizeHelper_preserves_non_safe (c : HelperContract) (st : HelperState)
    (h : st.verdict ≠ .safe) : finalizeHelper c st ≠ .safe := by
  unfold finalizeHelper
  dsimp only
  have hvLeak :
      (if liveOwnerCount st == 0 then st.verdict
       else joinVerdict st.verdict .unsafeVerdict) ≠ .safe := by
    split
    · exact h
    · exact joinVerdict_non_safe_left .unsafeVerdict h
  generalize (if liveOwnerCount st == 0 then st.verdict
              else joinVerdict st.verdict .unsafeVerdict) = vLeak at hvLeak ⊢
  have hvRet :
      (match c.ret, st.returned with
       | .none, some none => vLeak
       | .owned reqExt, some (some actExt) =>
         if extentAdmitted reqExt actExt then vLeak
         else joinVerdict vLeak .unknown
       | _, _ => joinVerdict vLeak .unsafeVerdict) ≠ .safe := by
    cases c.ret <;> cases st.returned with
    | none => exact joinVerdict_non_safe_left .unsafeVerdict hvLeak
    | some r =>
      cases r with
      | none =>
        dsimp only
        first
        | exact hvLeak
        | exact joinVerdict_non_safe_left .unsafeVerdict hvLeak
      | some ext =>
        dsimp only
        first
        | exact joinVerdict_non_safe_left .unsafeVerdict hvLeak
        | (split
           · exact hvLeak
           · exact joinVerdict_non_safe_left .unknown hvLeak)
  generalize (match c.ret, st.returned with
              | .none, some none => vLeak
              | .owned reqExt, some (some actExt) =>
                if extentAdmitted reqExt actExt then vLeak
                else joinVerdict vLeak .unknown
              | _, _ => joinVerdict vLeak .unsafeVerdict) = vRet at hvRet ⊢
  split
  · exact hvRet
  · exact joinVerdict_non_safe_left .unknown hvRet

/-! ### Reachability independence -/

/-- A translation unit entry pairing a helper contract and body with the list
    of callers that invoke it (empty for an uncalled/public helper). -/
structure HelperDecl where
  contract : HelperContract
  body : List HelperOp
  callers : List String
  deriving DecidableEq, Repr

/-- Standalone verification of a declared helper ignores `decl.callers`. -/
def verifyDecl (decl : HelperDecl) : HelperVerdict :=
  verifyStandalone decl.contract decl.body

theorem verifyStandalone_independent_of_callers (c : HelperContract) (body : List HelperOp)
    (callers₁ callers₂ : List String) :
    verifyDecl { contract := c, body := body, callers := callers₁ } =
    verifyDecl { contract := c, body := body, callers := callers₂ } := rfl

theorem uncalled_helper_checked_identically_to_called (c : HelperContract) (body : List HelperOp)
    (callers : List String) :
    verifyDecl { contract := c, body := body, callers := [] } =
    verifyDecl { contract := c, body := body, callers := callers } := rfl

/-! ### Positive and negative controls -/

def releaseHelperContract : HelperContract :=
  { params := [.released 1]
    ret := .none
    declaredEffects := ⟨false, false⟩ }

def allocReturnContract : HelperContract :=
  { params := []
    ret := .owned 8
    declaredEffects := ⟨true, false⟩ }

def borrowReadContract : HelperContract :=
  { params := [.borrowedRead 1]
    ret := .none
    declaredEffects := ⟨false, false⟩ }

def borrowEscapeContract : HelperContract :=
  { params := [.borrowedRead 1]
    ret := .owned 1
    declaredEffects := ⟨false, false⟩ }

/-- Positive control 1: a valid uncalled release helper certifies `safe`. -/
theorem valid_uncalled_release_helper_is_safe :
    verifyDecl
      { contract := releaseHelperContract
        body := [.readParam 0 0, .releaseParam 0, .returnNone]
        callers := [] } = .safe := by decide

/-- Positive control 2: a valid uncalled allocating-return helper certifies `safe`. -/
theorem valid_uncalled_alloc_return_helper_is_safe :
    verifyDecl
      { contract := allocReturnContract
        body := [.allocLocal 0 8, .returnOwnedLocal 0]
        callers := [] } = .safe := by decide

/-- Negative control 1: an uncalled helper that leaks its owned parameter is `unsafeVerdict`. -/
theorem uncalled_leaking_helper_is_unsafe :
    verifyDecl
      { contract := releaseHelperContract
        body := [.readParam 0 0, .returnNone]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 2: an uncalled helper that leaks a local allocation is `unsafeVerdict`. -/
theorem uncalled_local_leak_helper_is_unsafe :
    verifyDecl
      { contract := { params := [], ret := .none, declaredEffects := ⟨true, false⟩ }
        body := [.allocLocal 0 8, .returnNone]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 3: an uncalled helper that double-frees its owned parameter is `unsafeVerdict`. -/
theorem uncalled_double_free_helper_is_unsafe :
    verifyDecl
      { contract := releaseHelperContract
        body := [.releaseParam 0, .releaseParam 0, .returnNone]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 4: an uncalled helper that releases a borrowed parameter is `unsafeVerdict`. -/
theorem uncalled_borrow_release_helper_is_unsafe :
    verifyDecl
      { contract := borrowReadContract
        body := [.releaseParam 0, .returnNone]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 5: an uncalled helper that writes through a read-only borrow is `unsafeVerdict`. -/
theorem uncalled_borrow_write_helper_is_unsafe :
    verifyDecl
      { contract := borrowReadContract
        body := [.writeParam 0 0, .returnNone]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 6: an uncalled helper that returns a borrowed parameter as owned is `unsafeVerdict`. -/
theorem uncalled_borrow_escape_helper_is_unsafe :
    verifyDecl
      { contract := borrowEscapeContract
        body := [.returnOwnedParam 0]
        callers := [] } = .unsafeVerdict := by decide

/-- Negative control 7: an uncalled helper reading beyond its declared minimum extent fails closed. -/
theorem uncalled_out_of_bounds_helper_is_non_safe :
    verifyDecl
      { contract := releaseHelperContract
        body := [.readParam 0 1, .releaseParam 0, .returnNone]
        callers := [] } ≠ .safe := by decide

/-- Whole-unit composition: a safe entry paired with a leaking uncalled helper is never `safe`. -/
theorem safe_entry_with_leaking_uncalled_helper_is_non_safe :
    unitVerdict
      [ .safe
      , verifyDecl
          { contract := releaseHelperContract
            body := [.readParam 0 0, .returnNone]
            callers := [] }
      ] ≠ .safe := by decide

/-- Whole-unit composition: a safe entry paired with a double-freeing uncalled helper is never `safe`. -/
theorem safe_entry_with_double_free_uncalled_helper_is_non_safe :
    unitVerdict
      [ .safe
      , verifyDecl
          { contract := releaseHelperContract
            body := [.releaseParam 0, .releaseParam 0, .returnNone]
            callers := [] }
      ] ≠ .safe := by decide

/-- Whole-unit composition: a safe entry paired with a valid uncalled helper certifies `safe`. -/
theorem safe_entry_with_valid_uncalled_helper_is_safe :
    unitVerdict
      [ .safe
      , verifyDecl
          { contract := releaseHelperContract
            body := [.readParam 0 0, .releaseParam 0, .returnNone]
            callers := [] }
      ] = .safe := by decide

end QCore.ResourceHelpersUncalledProof

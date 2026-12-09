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
# Reallocated-result return-call wrappers (card R134-3, gateway rule 115)

Models the admission and re-targeted summary inference for direct
`return f(args);` wrappers of callees with
`ResourceReturnMode::Reallocated { parameter, nullable: true }`
(`crates/qcore-c-gateway/src/legacy_reallocated_summary.rs`,
`crates/qcore-c-gateway/src/legacy_return_routes.rs`).

## What is proved

* **Ordinary CFGs keep refusing `Reallocated`**
  (`ordinary_cfg_refuses_reallocated`).
* **Every refused shape is refused** (`missing_premise_refuses`): non-bare
  formal, cast rewrite, preceding custody event, pointer store, out-slot write,
  non-borrowed sibling parameter, or non-nullable reallocation all yield `none`.
* **Composition with the identity on the formal**
  (`retarget_pending_is_direct_call`, `retarget_resolved_is_direct_call`):
  applying the wrapper's re-targeted `Reallocated` summary at a caller passing
  `args` (where formal `P` receives `oldSite`) produces the exact same abstract
  and concrete custody state as calling `f` directly on `oldSite`.
* **Guarded NULL early return** (`guarded_null_branch_matches_failure_outcome`):
  a pure guard returning `NULL` leaves `oldSite` live, matching the failure arm
  of `f`'s `Reallocated` contract.
* **Caller obligation witnesses** (`caller_unhandled_null_keeps_old_live`,
  `caller_handled_both_outcomes_releases_all`).

Rust–Lean correspondence is premise 28, maintained by review.
-/

namespace QCore.ReallocatedReturnWrapper

/-- Abstract custody status of a heap allocation site. -/
inductive SiteStatus where
  | live
  | released
  | escaped
  deriving DecidableEq, Repr

/-- Parameter custody mode in a summary contract. -/
inductive ParamMode where
  | borrowed
  | owned (nullable : Bool)
  | released
  | consumed
  deriving DecidableEq, Repr

/-- Return custody mode in a summary contract. -/
inductive ReturnMode where
  | none
  | owned (nullable : Bool)
  | reallocated (parameter : Nat) (nullable : Bool)
  | derived (parameter : Nat)
  deriving DecidableEq, Repr

/-- Custody contract of a function. -/
structure Contract where
  parameters : List ParamMode
  result : ReturnMode
  deriving DecidableEq, Repr

/-- Structural and parse-time premises checked by rule 115. -/
structure WrapperFacts where
  admitReallocated : Bool
  bareFormal : Bool
  noCastRewrite : Bool
  noPrecedingCustody : Bool
  noPointerStore : Bool
  noOutSlot : Bool
  allOtherParamsBorrowed : Bool
  nullableRealloc : Bool
  formalIndex : Nat
  calleeParam : Nat
  deriving DecidableEq, Repr

/-- Rule 115's admission predicate. -/
def admitsWrapper (w : WrapperFacts) : Bool :=
  w.admitReallocated && w.bareFormal && w.noCastRewrite &&
    w.noPrecedingCustody && w.noPointerStore && w.noOutSlot &&
    w.allOtherParamsBorrowed && w.nullableRealloc

/-- Parameter mode vector with `owned false` at `target` and `borrowed` elsewhere. -/
def wrapperParamModes (arity target : Nat) : List ParamMode :=
  (List.range arity).map (fun i => if i == target then .owned false else .borrowed)

/-- Re-targeted `Reallocated` summary published when every premise holds. -/
def retargetSummary (w : WrapperFacts) (wrapperArity : Nat) : Option Contract :=
  if admitsWrapper w && decide (w.formalIndex < wrapperArity) then
    some {
      parameters := wrapperParamModes wrapperArity w.formalIndex
      result := .reallocated w.formalIndex true
    }
  else
    none

theorem ordinary_cfg_refuses_reallocated (w : WrapperFacts) (arity : Nat)
    (h : w.admitReallocated = false) :
    admitsWrapper w = false ∧ retargetSummary w arity = none := by
  simp [admitsWrapper, retargetSummary, h]

theorem missing_premise_refuses (w : WrapperFacts) (arity : Nat)
    (h : w.admitReallocated = false ∨ w.bareFormal = false ∨ w.noCastRewrite = false ∨
      w.noPrecedingCustody = false ∨ w.noPointerStore = false ∨ w.noOutSlot = false ∨
      w.allOtherParamsBorrowed = false ∨ w.nullableRealloc = false) :
    admitsWrapper w = false ∧ retargetSummary w arity = none := by
  rcases h with h | h | h | h | h | h | h | h <;> simp [admitsWrapper, retargetSummary, h]

theorem retarget_summary_mode (w : WrapperFacts) (arity : Nat)
    (hAdmit : admitsWrapper w = true) (hBound : w.formalIndex < arity) :
    retargetSummary w arity =
      some { parameters := wrapperParamModes arity w.formalIndex
           , result := .reallocated w.formalIndex true } := by
  simp [retargetSummary, hAdmit, hBound]

/-- Caller custody state: map from site id to status, plus pending conditional
    replacements `(newSite, oldSite)`. -/
structure CallerState where
  status : Nat → Option SiteStatus
  pending : List (Nat × Nat)

def updateStatus (f : Nat → Option SiteStatus) (site : Nat) (st : Option SiteStatus) :
    Nat → Option SiteStatus :=
  fun s => if s == site then st else f s

/-- Abstract transfer of a nullable `Reallocated` call (`apply_contract_call`):
    mints fresh `newSite` as `live` and records `(newSite, oldSite)` pending,
    leaving `oldSite`'s status unchanged until the caller tests `newSite`. -/
def applyPendingRealloc (st : CallerState) (oldSite newSite : Nat) : CallerState :=
  { status := updateStatus st.status newSite (some .live)
  , pending := (newSite, oldSite) :: st.pending }

/-- Concrete outcome of a nullable `Reallocated` call once null-tested:
    `succeeded = true` releases `oldSite` and hands over `newSite` live;
    `succeeded = false` leaves `oldSite` live and hands back nothing. -/
def applyResolvedRealloc (st : CallerState) (oldSite newSite : Nat) (succeeded : Bool) :
    CallerState :=
  if succeeded then
    { status := updateStatus (updateStatus st.status oldSite (some .released)) newSite (some .live)
    , pending := st.pending }
  else
    st

/-- Apply a `Reallocated` contract at a caller given the caller's actual site
    vector `actuals`. -/
def applyContractPending (c : Contract) (actuals : List Nat) (newSite : Nat)
    (st : CallerState) : Option CallerState :=
  match c.result with
  | .reallocated p true =>
      match actuals[p]? with
      | some oldSite => some (applyPendingRealloc st oldSite newSite)
      | none => none
  | _ => none

def applyContractResolved (c : Contract) (actuals : List Nat) (newSite : Nat)
    (succeeded : Bool) (st : CallerState) : Option CallerState :=
  match c.result with
  | .reallocated p true =>
      match actuals[p]? with
      | some oldSite => some (applyResolvedRealloc st oldSite newSite succeeded)
      | none => none
  | _ => none

/-- Pure forwarding wrapper passes formal `P` unmodified (`id`) to callee `f`'s
    replaced parameter `k`: calling the wrapper with `wrapperActuals` (where
    `wrapperActuals[P]? = some oldSite`) applies the exact same pending transfer
    as calling `f` directly with `calleeActuals` (where `calleeActuals[k]? = some oldSite`). -/
theorem retarget_pending_is_direct_call
    (w : WrapperFacts) (arity : Nat)
    (hAdmit : admitsWrapper w = true) (hBound : w.formalIndex < arity)
    (callee : Contract) (hCallee : callee.result = .reallocated w.calleeParam true)
    (wrapperActuals calleeActuals : List Nat) (oldSite newSite : Nat)
    (hWrapperArg : wrapperActuals[w.formalIndex]? = some oldSite)
    (hCalleeArg : calleeActuals[w.calleeParam]? = some oldSite)
    (st : CallerState) :
    (retargetSummary w arity).bind (fun c => applyContractPending c wrapperActuals newSite st) =
      applyContractPending callee calleeActuals newSite st := by
  simp [retargetSummary, hAdmit, hBound, applyContractPending, hCallee, hWrapperArg, hCalleeArg]

/-- Same equivalence for both concrete outcomes (`succeeded = true` and `false`):
    the re-targeted summary is the composition of `callee`'s contract with the
    identity on formal `w.formalIndex`. -/
theorem retarget_resolved_is_direct_call
    (w : WrapperFacts) (arity : Nat)
    (hAdmit : admitsWrapper w = true) (hBound : w.formalIndex < arity)
    (callee : Contract) (hCallee : callee.result = .reallocated w.calleeParam true)
    (wrapperActuals calleeActuals : List Nat) (oldSite newSite : Nat)
    (succeeded : Bool)
    (hWrapperArg : wrapperActuals[w.formalIndex]? = some oldSite)
    (hCalleeArg : calleeActuals[w.calleeParam]? = some oldSite)
    (st : CallerState) :
    (retargetSummary w arity).bind
        (fun c => applyContractResolved c wrapperActuals newSite succeeded st) =
      applyContractResolved callee calleeActuals newSite succeeded st := by
  simp [retargetSummary, hAdmit, hBound, applyContractResolved, hCallee, hWrapperArg, hCalleeArg]

/-- A pure guard branch returning `NULL` leaves `st` unchanged, which is
    identical to the failure outcome (`succeeded = false`) of `applyResolvedRealloc`. -/
theorem guarded_null_branch_matches_failure_outcome
    (st : CallerState) (oldSite newSite : Nat) :
    st = applyResolvedRealloc st oldSite newSite false := by
  rfl

/-- Witness: a caller that ignores a `NULL` return from the wrapper leaves
    `oldSite` live (a leak), matching direct `realloc`. -/
theorem caller_unhandled_null_keeps_old_live (oldSite newSite : Nat) :
    let st0 : CallerState := { status := updateStatus (fun _ => none) oldSite (some .live), pending := [] }
    let stFail := applyResolvedRealloc st0 oldSite newSite false
    stFail.status oldSite = some .live := by
  simp [applyResolvedRealloc, updateStatus]

/-- Witness: a caller that frees `oldSite` on `NULL` and frees `newSite` on
    non-`NULL` releases both sites on every outcome (for distinct `oldSite ≠ newSite`). -/
theorem caller_handled_both_outcomes_releases_all (oldSite newSite : Nat)
    (hNe : oldSite ≠ newSite) :
    let st0 : CallerState := { status := updateStatus (fun _ => none) oldSite (some .live), pending := [] }
    let stOk := applyResolvedRealloc st0 oldSite newSite true
    let stOkFreed := updateStatus stOk.status newSite (some .released)
    let stFail := applyResolvedRealloc st0 oldSite newSite false
    let stFailFreed := updateStatus stFail.status oldSite (some .released)
    stOkFreed oldSite = some .released ∧
      stOkFreed newSite = some .released ∧
      stFailFreed oldSite = some .released := by
  have hNe' : (oldSite == newSite) = false := beq_false_of_ne hNe
  simp [applyResolvedRealloc, updateStatus, hNe']

end QCore.ReallocatedReturnWrapper

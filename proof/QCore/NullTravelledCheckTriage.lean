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

import QCore.NullTriagePaths
import QCore.NullConfigurationTravel

/-!
# Path-search triage of travelled caller checks (card NULL-TRAVELLED-CHECK-TRIAGE, gateway rules 14r, 14v, 15q–15t)

Formalizes the 3-way path-search triage soundness for strong-source candidates
on travelled cross-unit caller checks (`crates/qcore-c-gateway/src/null_deref.rs`,
`crates/qcore-c-gateway/src/null_deref/witness.rs`,
`crates/qcore-audit/src/null_fold.rs`).

## Main results

* **Infeasible → Safe soundness** (`infeasible_travelled_check_sound`): when a
  confirmed cross-unit travelled check with a strong `NULL` source is
  exhaustively searched by a sound decider and no explored leaf reaches the
  travelled call `NULL`, triage concludes `.infeasible` (`Safe`) and no concrete
  valuation consistent with the collected facts reaches the travelled call
  `NULL`.
* **Validated witness → Unsafe soundness** (`validated_witness_travelled_check_sound`):
  when an exact witness path reaches the confirmed travelled call `NULL`, triage
  concludes `.finding` (`Unsafe`, provisional) and every valuation agreeing with
  the witness on entry values takes every branch arm regardless of call results.
* **Unresolved → Unknown fail-closed soundness** (`unresolved_travelled_check_fail_closed`):
  when no exact witness is found and either an inexact path reaches `NULL` or
  exploration is incomplete (correlated condition, budget, unread form), triage
  concludes `.unresolved` (`Unknown`), never `Safe` and never `Unsafe`.
* **3-way partition and monotonicity**:
  * `triage_three_way_classification`: every strong-source travelled check
    lands in exactly one of `{Safe (infeasible), Unsafe (finding), Unknown (unresolved/indeterminate)}`.
  * `non_infeasible_never_safe`: only `.infeasible` discharges a candidate to `Safe`.
  * `only_exact_witness_produces_unsafe`: `Unsafe` is emitted only for an exact
    validated witness (`exactReach = true`).
  * `inexact_reach_never_safe_or_unsafe` and `incomplete_search_never_safe`:
    inexact reaches and incomplete explorations always fail closed to `Unknown`.
  * `weak_source_not_searched_fails_closed`: candidates without a strong source
    are not discharged to `Safe` and remain `Unknown`.
  * `withdrawn_dependency_demotes_infeasible`: withdrawing any consulted
    dependency demotes an infeasible `Safe` row to `Unknown`.
  * `unexported_definition_cannot_fire`: unconfirmed (`travelExport ≠ .exported`)
    definitions never fire a travelled caller check.

## What this is not

A model of C or Clang's AST: that `walk.rs` and `witness.rs` map C expressions,
calls, and travelled exports to these abstract states is a review premise
(trust boundary 28), pinned by the LLP64 integration controls in
`crates/qcore-c-gateway/tests/null_travelled_check_triage.rs`.
-/

namespace QCore.NullTravelledCheckTriage

open QCore.NullDeref (Verdict)
open QCore.NullTriage (Step validated takes choose)
open QCore.NullTriagePaths (Origin exactWitness Prog run sat SoundDecider search
  exhaustive_search_is_sound a_witness_holds_whatever_the_callees_return)
open QCore.NullConfigurationTravel (TravelExport travelExport)

/-- Gate governing whether a confirmed cross-unit callee precondition fires at a
caller site (`null_deref.rs::confirmed_travelled_callees`, `walk.rs`, `witness.rs`). -/
structure TravelGate where
  /-- Export confirmed by `travelExport = .exported` and free of withdrawn dependencies. -/
  confirmed : Bool
  /-- Call argument count equals the callee's exported parameter count. -/
  arityMatches : Bool
  /-- Caller unit does not itself define the callee (rule 14v home-unit guard). -/
  externalToCallerUnit : Bool
  /-- Exported callee has an inferred `quant null-deref` clause at this parameter position. -/
  calleeHasClause : Bool
  deriving DecidableEq, Repr

/-- Whether the travelled caller check fires at the call site. -/
def TravelGate.fires (g : TravelGate) : Bool :=
  g.confirmed && g.arityMatches && g.externalToCallerUnit && g.calleeHasClause

/-- Whether a candidate check carries a strong NULL source (`STRONG_SOURCE_KINDS`:
`allocation`, `nullable-result`, `lookup`, `null-literal`, `uninitialized`, `global`). -/
inductive SourceStrength where
  | strong
  | weak
  deriving DecidableEq, Repr

/-- Finding class for a validated witness (`qcore_core::null_triage::FindingClass`). -/
inductive FindingClass where
  | allocationFailure
  | normalPath
  deriving DecidableEq, Repr

/-- Triage result of path search on a strong-source candidate (`qcore_core::null_triage::Triage`). -/
inductive Triage where
  | finding (cls : FindingClass)
  | infeasible
  | unresolved
  | indeterminate
  deriving DecidableEq, Repr

/-- Summary of a candidate's two-phase path exploration (`qcore_core::null_paths::Explored`). -/
structure Explored where
  exactReach : Bool
  inexactReach : Bool
  complete : Bool
  deriving DecidableEq, Repr

/-- Pure search conclusion (`qcore_core::null_paths::conclude`). -/
def conclude (e : Explored) (cls : FindingClass) : Triage :=
  if e.exactReach then
    .finding cls
  else if e.inexactReach || !e.complete then
    .unresolved
  else
    .infeasible

/-- Whether triage removes the candidate check (`qcore_core::null_paths::removes`). -/
def removes : Triage → Bool
  | .infeasible => true
  | _ => false

/-- Verdict contributed by a single travelled caller candidate check after triage. -/
def checkVerdict (strength : SourceStrength) (t : Triage) : Verdict :=
  match strength with
  | .weak => .unknown
  | .strong =>
      match t with
      | .infeasible => .safe
      | .finding _ => .unsafe
      | .unresolved => .unknown
      | .indeterminate => .unknown

/-- Demotion when a consulted dependency is withdrawn by the run fold
(`qcore_core::null_triage::demote`). -/
def demote (v : Verdict) (withdrawn : Bool) : Verdict :=
  if withdrawn then
    match v with
    | .unsafe => .unsafe
    | _ => .unknown
  else
    v

/-! ## 3-way triage soundness theorems -/

/-- **1. Infeasible → Safe soundness**: when a firing travelled caller check
with a strong source is exhaustively explored under a sound decider and no
explored leaf reaches the call `NULL` (`search dec fs prog = false`), triage
concludes `.infeasible`, the check discharges to `.safe`, and no concrete
valuation consistent with `fs` reaches the call `NULL`. -/
theorem infeasible_travelled_check_sound
    (g : TravelGate) (hg : g.fires = true)
    (dec : List (((Nat → Int) → Bool) × Bool) → ((Nat → Int) → Bool) → Option Bool)
    (hdec : SoundDecider dec)
    (prog : Prog) (fs : List (((Nat → Int) → Bool) × Bool))
    (hsearch : search dec fs prog = false)
    (cls : FindingClass) :
    let e : Explored := { exactReach := false, inexactReach := false, complete := true }
    g.fires = true ∧
    conclude e cls = .infeasible ∧
    removes (conclude e cls) = true ∧
    checkVerdict .strong (conclude e cls) = .safe ∧
    (∀ σ, sat fs σ → run σ prog = false) := by
  refine ⟨hg, rfl, rfl, rfl, ?_⟩
  exact exhaustive_search_is_sound dec hdec prog fs hsearch

/-- **2. Validated witness → Unsafe soundness**: when a firing travelled caller
check with a strong source has an exact validated witness path to the travelled
call, triage concludes `.finding`, the check yields `.unsafe` (provisional),
and every valuation agreeing with the witness on entry values takes every arm
along the path regardless of callee return values. -/
theorem validated_witness_travelled_check_sound
    (g : TravelGate) (hg : g.fires = true)
    (origin : Nat → Origin) (path : List Step)
    (hwit : exactWitness origin path)
    (e : Explored) (hexact : e.exactReach = true)
    (cls : FindingClass) :
    g.fires = true ∧
    conclude e cls = .finding cls ∧
    removes (conclude e cls) = false ∧
    checkVerdict .strong (conclude e cls) = .unsafe ∧
    (∀ σ, (∀ a, origin a = .entry → σ a = choose path a) → ∀ s ∈ path, takes σ s) := by
  refine ⟨hg, ?_, ?_, ?_, ?_⟩
  · simp [conclude, hexact]
  · simp [conclude, hexact, removes]
  · simp [conclude, hexact, checkVerdict]
  · intro σ hσ
    exact a_witness_holds_whatever_the_callees_return origin path hwit σ hσ

/-- **3. Unresolved → Unknown fail-closed soundness**: when no exact witness is
found and either an inexact path reaches `NULL` or exploration is incomplete,
triage concludes `.unresolved` and fails closed to `.unknown` (never `.safe`,
never `.unsafe`). -/
theorem unresolved_travelled_check_fail_closed
    (g : TravelGate) (hg : g.fires = true)
    (e : Explored)
    (hnoExact : e.exactReach = false)
    (hunres : e.inexactReach = true ∨ e.complete = false)
    (cls : FindingClass) :
    g.fires = true ∧
    conclude e cls = .unresolved ∧
    removes (conclude e cls) = false ∧
    checkVerdict .strong (conclude e cls) = .unknown := by
  rcases hunres with hinexact | hincomplete
  · refine ⟨hg, ?_, ?_, ?_⟩ <;> simp [conclude, hnoExact, hinexact, removes, checkVerdict]
  · refine ⟨hg, ?_, ?_, ?_⟩ <;> simp [conclude, hnoExact, hincomplete, removes, checkVerdict]

/-! ## Complete 3-way partition and fail-closed invariants -/

/-- Every strong-source travelled check lands in exactly one of the three
verdict outcomes: `Safe` (iff infeasible), `Unsafe` (iff finding), or
`Unknown` (unresolved or indeterminate). -/
theorem triage_three_way_classification (t : Triage) :
    (t = .infeasible ∧ checkVerdict .strong t = .safe) ∨
    ((∃ cls, t = .finding cls) ∧ checkVerdict .strong t = .unsafe) ∨
    ((t = .unresolved ∨ t = .indeterminate) ∧ checkVerdict .strong t = .unknown) := by
  cases t with
  | infeasible => exact Or.inl ⟨rfl, rfl⟩
  | finding cls => exact Or.inr (Or.inl ⟨⟨cls, rfl⟩, rfl⟩)
  | unresolved => exact Or.inr (Or.inr ⟨Or.inl rfl, rfl⟩)
  | indeterminate => exact Or.inr (Or.inr ⟨Or.inr rfl, rfl⟩)

/-- Only `.infeasible` on a strong source can discharge a travelled candidate
to `.safe`. -/
theorem non_infeasible_never_safe (strength : SourceStrength) (t : Triage)
    (h : checkVerdict strength t = .safe) :
    strength = .strong ∧ t = .infeasible := by
  cases strength <;> cases t <;> simp [checkVerdict] at h ⊢

/-- `.unsafe` is produced only for a validated exact witness (`exactReach = true`). -/
theorem only_exact_witness_produces_unsafe (strength : SourceStrength)
    (e : Explored) (cls : FindingClass)
    (h : checkVerdict strength (conclude e cls) = .unsafe) :
    strength = .strong ∧ e.exactReach = true := by
  cases strength with
  | weak => simp [checkVerdict] at h
  | strong =>
      cases hex : e.exactReach with
      | true => exact ⟨rfl, rfl⟩
      | false =>
          cases hin : e.inexactReach <;> cases hco : e.complete <;>
            simp [conclude, hex, hin, hco, checkVerdict] at h

/-- An inexact reach without an exact witness never discharges to `.safe` and
never validates `.unsafe`. -/
theorem inexact_reach_never_safe_or_unsafe (e : Explored) (cls : FindingClass)
    (hnoExact : e.exactReach = false) (hinexact : e.inexactReach = true) :
    checkVerdict .strong (conclude e cls) = .unknown := by
  simp [conclude, hnoExact, hinexact, checkVerdict]

/-- An incomplete search without an exact witness never discharges to `.safe`. -/
theorem incomplete_search_never_safe (e : Explored) (cls : FindingClass)
    (hnoExact : e.exactReach = false) (hincomplete : e.complete = false) :
    checkVerdict .strong (conclude e cls) = .unknown := by
  simp [conclude, hnoExact, hincomplete, checkVerdict]

/-- A candidate without a strong source is never discharged to `.safe` and
never validated to `.unsafe` (remains `.unknown`). -/
theorem weak_source_not_searched_fails_closed (t : Triage) :
    checkVerdict .weak t = .unknown := rfl

/-- Withdrawing any consulted dependency demotes an infeasible `Safe` verdict
back to `Unknown`. -/
theorem withdrawn_dependency_demotes_infeasible (strength : SourceStrength) (t : Triage)
    (h : checkVerdict strength t = .safe) :
    demote (checkVerdict strength t) true = .unknown := by
  rw [h]
  rfl

/-- An unconfirmed cross-unit definition (`travelExport ≠ .exported`) cannot
confirm a travelled gate, so the gate does not fire. -/
theorem unexported_definition_cannot_fire
    (defs ext : Nat) (oneId agree : Bool)
    (h : travelExport defs ext oneId agree ≠ .exported)
    (g : TravelGate)
    (hconf : g.confirmed = decide (travelExport defs ext oneId agree = .exported)) :
    g.fires = false := by
  have hc : g.confirmed = false := by
    rw [hconf]
    exact decide_eq_false h
  simp [TravelGate.fires, hc]

end QCore.NullTravelledCheckTriage

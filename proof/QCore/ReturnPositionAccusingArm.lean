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

import QCore.ReturnPositionEscape

/-!
# Return-position accusing arm (card RETURN-POSITION-ACCUSING-UNEXERCISED-IN-CORPUS)

Lean 4 parity companion to the held-out accusing-arm corpus suite
(`crates/qcore-c-gateway/tests/return_position_accusing_arm.rs`) and to
`QCore.ReturnPositionEscape` (card C-GATEWAY-RETURN-POSITION, wave 33, amended
by FQ-74).

In `crates/qcore-c-gateway/src/legacy_c.rs`, a `return` expression that fails
the strict `Returned` check (`strictAdmits = false`) and is admitted only by
the pointer-leaf `Decides` widening (`decidesAdmits = true`) — such as
`return ctx->chunk;` or `return ctx->backlog->head;` on an unbound base `ctx`
— is forced to `returned_place := None`, lowering to `LegacyInstruction::NoOp`
at the exit node.

This module formalizes the full exit-level and multi-exit body semantics of
that accusing arm:

* **Accusing return-position arm**: when an acquiring body holds a live owned
  allocation at an exit whose return expression is admitted only by the
  pointer-leaf widening, the exit lowers to `noop`, leaves the allocation
  `live`, reports both `leak` (`report_leaks`) and `residual`
  (`observe_residual`), and produces `unsafeLeak` (never `safe`).
* **Conditional / early-exit composition**: combining exit verdicts across a
  multi-exit body follows the §L21.2 lattice `safe < unknown < unsafeLeak`. A
  single accusing early-exit path dominates every clean sibling exit and yields
  `unsafeLeak`.
* **Safe controls**: returning the owned allocation itself (`escape` on the
  owned place), freeing the allocation before returning the field/chain pointer
  (`released`), or consuming/transferring it before the return (`escaped`) all
  discharge the obligation and yield `safe`.
* **Fail-closed negative controls**: any refused return (`widened pos = .refuse`,
  e.g. a bound/acquired base chain, uncontracted call, or interior address) or
  released base yields non-`safe` (`unsafeLeak` if a live obligation remains,
  `unknown` otherwise), never `safe`.
-/

namespace QCore.ReturnPositionAccusingArm

open QCore.ChainedAccess
open QCore.ReturnPositionEscape

/-- Custody status of a locally acquired allocation at an exit node. -/
inductive SiteStatus where
  | live
  | released
  | escaped
  deriving DecidableEq, Repr

/-- Residual observation at an exit node (`ExitCustody` in `legacy_c.rs`). -/
inductive ExitCustody where
  | discharged
  | residual
  | unknown
  deriving DecidableEq, Repr

/-- Exit-level and body-level verdict for the accusing return-position arm. -/
inductive ExitVerdict where
  | safe
  | unknown
  | unsafeLeak
  deriving DecidableEq, Repr

/-- One exit node of an acquiring body. -/
structure ExitNode where
  /-- Return-position classification (`strictAdmits`, `decidesAdmits`, `canonicalPlace`). -/
  returnPos : ReturnPosition
  /-- Whether `strictAdmits && canonicalPlace` names the locally owned site itself. -/
  returnsOwnedPlace : Bool
  /-- Status of the locally acquired site immediately before executing the `return`. -/
  siteAtEntry : SiteStatus
  /-- Whether a base dereferenced by the return expression is already released. -/
  baseReleased : Bool
  /-- Whether an earlier statement on this path poisoned `state.unmodeled`. -/
  unmodeledBeforeExit : Bool
  deriving DecidableEq

/-- Lowered CFG instruction for the `return` node (`QCore.ReturnPositionEscape.widened`). -/
def exitInstruction (e : ExitNode) : ReturnInstruction :=
  widened e.returnPos

/-- Status of the locally acquired site after the `return` transfer executes.
    Only `.escape` on the owned place discharges a `live` site. -/
def siteAfterExit (e : ExitNode) : SiteStatus :=
  match exitInstruction e with
  | .escape =>
      if e.returnsOwnedPlace && e.siteAtEntry == .live then .escaped
      else e.siteAtEntry
  | .noop => e.siteAtEntry
  | .refuse => e.siteAtEntry

/-- Whether `report_leaks` accuses a `Leak` at this exit node.
    Matches FQ-74: `report_leaks` runs at every exit, refused or not. -/
def exitLeaks (e : ExitNode) : Bool :=
  siteAfterExit e == .live

/-- Residual observation produced by `observe_residual` at this exit node. -/
def exitResidual (e : ExitNode) : ExitCustody :=
  if e.unmodeledBeforeExit || exitInstruction e == .refuse || e.baseReleased then
    .unknown
  else if siteAfterExit e == .live then
    .residual
  else
    .discharged

/-- Single-exit verdict: `Leak` accuses `unsafeLeak`; otherwise an indeterminate
    residual or refused/released base is `unknown`; only a clean discharged
    exit is `safe`. -/
def evaluateExit (e : ExitNode) : ExitVerdict :=
  if exitLeaks e then .unsafeLeak
  else if exitResidual e == .unknown then .unknown
  else .safe

/-- Lattice join of verdicts across exits (`safe < unknown < unsafeLeak`,
    matching §L21.2). -/
def combineVerdict : ExitVerdict → ExitVerdict → ExitVerdict
  | .unsafeLeak, _ => .unsafeLeak
  | _, .unsafeLeak => .unsafeLeak
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Multi-exit body verdict over all exit nodes of a function. -/
def evaluateBody (exits : List ExitNode) : ExitVerdict :=
  exits.foldl (fun acc e => combineVerdict acc (evaluateExit e)) .safe

/-! ## Core properties of the accusing return-position arm -/

/-- A return expression admitted only by the pointer-leaf `Decides` widening
    lowers to `noop`, regardless of `canonicalPlace`. -/
theorem accusing_arm_lowers_to_noop (p : ReturnPosition)
    (hStrict : p.strictAdmits = false) (hDecides : p.decidesAdmits = true) :
    widened p = .noop := by
  simp [widened, hStrict, hDecides]

/-- The accusing arm never discharges a live locally acquired site. -/
theorem accusing_arm_never_discharges_live_site (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hLive : e.siteAtEntry = .live) :
    siteAfterExit e = .live := by
  simp [siteAfterExit, exitInstruction, accusing_arm_lowers_to_noop _ hStrict hDecides, hLive]

/-- On a clean path with a live owned allocation, the accusing arm reports both
    a `Leak` and a `residual` exit observation, yielding `unsafeLeak`. -/
theorem accusing_arm_reports_leak_and_residual (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hLive : e.siteAtEntry = .live)
    (hBase : e.baseReleased = false)
    (hMod : e.unmodeledBeforeExit = false) :
    exitLeaks e = true ∧ exitResidual e = .residual ∧ evaluateExit e = .unsafeLeak := by
  have hInstr : exitInstruction e = .noop :=
    accusing_arm_lowers_to_noop e.returnPos hStrict hDecides
  have hSite : siteAfterExit e = .live :=
    accusing_arm_never_discharges_live_site e hStrict hDecides hLive
  refine ⟨?_, ?_, ?_⟩
  · simp [exitLeaks, hSite]
  · simp [exitResidual, hMod, hInstr, hBase, hSite]
  · simp [evaluateExit, exitLeaks, hSite]

/-- Whenever a locally acquired allocation is live on the accusing arm, the
    verdict is never `safe` (even if an earlier statement was unmodeled or a
    base was released). -/
theorem accusing_arm_never_safe_when_live (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hLive : e.siteAtEntry = .live) :
    evaluateExit e ≠ .safe := by
  have hSite : siteAfterExit e = .live :=
    accusing_arm_never_discharges_live_site e hStrict hDecides hLive
  simp [evaluateExit, exitLeaks, hSite]

/-- Parity link to `QCore.ReturnPositionEscape`: on a clean path whose return
    does not escape the owned site (including the accusing arm), `exitLeaks`
    equals `leakReported` and `exitResidual == .residual` equals
    `residualReported`. -/
theorem accusing_arm_matches_return_position_escape (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hBase : e.baseReleased = false)
    (hMod : e.unmodeledBeforeExit = false) :
    exitLeaks e = leakReported (widened e.returnPos) { liveObligation := e.siteAtEntry == .live }
      ∧ (exitResidual e == .residual) =
        residualReported (widened e.returnPos) { liveObligation := e.siteAtEntry == .live } := by
  have hW : widened e.returnPos = .noop :=
    accusing_arm_lowers_to_noop e.returnPos hStrict hDecides
  cases hEntry : e.siteAtEntry <;>
    simp [exitLeaks, exitResidual, siteAfterExit, exitInstruction, hW, hBase, hMod, hEntry,
      leakReported, residualReported] <;>
    decide

/-! ## Safe controls -/

/-- Returning the owned allocation itself (strict `Returned` + `canonicalPlace`
    naming the owned site) escapes the site and yields `safe`. -/
theorem transfer_control_discharges_live_site (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = true)
    (hPlace : e.returnPos.canonicalPlace = true)
    (hOwn : e.returnsOwnedPlace = true)
    (hLive : e.siteAtEntry = .live)
    (hBase : e.baseReleased = false)
    (hMod : e.unmodeledBeforeExit = false) :
    siteAfterExit e = .escaped
      ∧ exitLeaks e = false
      ∧ exitResidual e = .discharged
      ∧ evaluateExit e = .safe := by
  have hInstr : exitInstruction e = .escape := by
    simp [exitInstruction, widened, hStrict, hPlace]
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp [siteAfterExit, hInstr, hOwn, hLive]
  · simp [exitLeaks, siteAfterExit, hInstr, hOwn, hLive]
  · simp [exitResidual, hMod, hInstr, hBase, siteAfterExit, hOwn, hLive]
  · simp [evaluateExit, exitLeaks, exitResidual, siteAfterExit, hInstr, hOwn, hLive, hMod, hBase]

/-- Freeing the locally acquired allocation before returning a field/chain
    pointer on the accusing arm discharges the obligation and yields `safe`. -/
theorem released_before_accusing_return_is_safe (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hRel : e.siteAtEntry = .released)
    (hBase : e.baseReleased = false)
    (hMod : e.unmodeledBeforeExit = false) :
    exitLeaks e = false ∧ exitResidual e = .discharged ∧ evaluateExit e = .safe := by
  have hInstr : exitInstruction e = .noop :=
    accusing_arm_lowers_to_noop e.returnPos hStrict hDecides
  simp [exitLeaks, exitResidual, evaluateExit, siteAfterExit, hInstr, hRel, hBase, hMod]

/-- Transferring/consuming the locally acquired allocation before returning a
    field/chain pointer on the accusing arm also yields `safe`. -/
theorem escaped_before_accusing_return_is_safe (e : ExitNode)
    (hStrict : e.returnPos.strictAdmits = false)
    (hDecides : e.returnPos.decidesAdmits = true)
    (hEsc : e.siteAtEntry = .escaped)
    (hBase : e.baseReleased = false)
    (hMod : e.unmodeledBeforeExit = false) :
    exitLeaks e = false ∧ exitResidual e = .discharged ∧ evaluateExit e = .safe := by
  have hInstr : exitInstruction e = .noop :=
    accusing_arm_lowers_to_noop e.returnPos hStrict hDecides
  simp [exitLeaks, exitResidual, evaluateExit, siteAfterExit, hInstr, hEsc, hBase, hMod]

/-! ## Fail-closed negative controls -/

/-- Any refused return expression (`widened pos = .refuse`) is never `safe`. -/
theorem refused_return_never_safe (e : ExitNode)
    (hRefuse : exitInstruction e = .refuse) :
    evaluateExit e ≠ .safe := by
  cases hEntry : e.siteAtEntry <;>
    simp [evaluateExit, exitLeaks, exitResidual, siteAfterExit, hRefuse, hEntry]

/-- Any exit whose return expression dereferences a released base is never `safe`. -/
theorem released_base_never_safe (e : ExitNode)
    (hBase : e.baseReleased = true) :
    evaluateExit e ≠ .safe := by
  cases hLeaks : exitLeaks e with
  | true => simp [evaluateExit, hLeaks]
  | false => simp [evaluateExit, hLeaks, exitResidual, hBase]

/-- A chain with a bound base is never admitted by `admitsChain`, so a bound or
    locally acquired base in a `return` stays refused fail-closed. -/
theorem bound_base_chain_refused (c : Chain) (hBound : c.baseBound = true) :
    admitsChain c = false :=
  a_bound_root_never_admits_a_chain c hBound

/-! ## Multi-exit (conditional / early-exit) body composition -/

theorem combineVerdict_comm (a b : ExitVerdict) :
    combineVerdict a b = combineVerdict b a := by
  cases a <;> cases b <;> rfl

theorem combineVerdict_assoc (a b c : ExitVerdict) :
    combineVerdict (combineVerdict a b) c = combineVerdict a (combineVerdict b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem combineVerdict_unsafe_left (v : ExitVerdict) :
    combineVerdict .unsafeLeak v = .unsafeLeak := by
  cases v <;> rfl

theorem combineVerdict_unsafe_right (v : ExitVerdict) :
    combineVerdict v .unsafeLeak = .unsafeLeak := by
  cases v <;> rfl

theorem foldl_unsafe_propagates (exits : List ExitNode) :
    exits.foldl (fun acc e => combineVerdict acc (evaluateExit e)) .unsafeLeak = .unsafeLeak := by
  induction exits with
  | nil => rfl
  | cons e rest ih =>
    simp only [List.foldl_cons, combineVerdict_unsafe_left]
    exact ih

/-- If any exit of a multi-exit body (e.g. a conditional early exit) triggers
    the accusing return-position arm with a live allocation, the whole body's
    verdict is `unsafeLeak`. -/
theorem body_with_accusing_early_exit_is_unsafe (exits : List ExitNode) (e : ExitNode)
    (hMem : e ∈ exits) (hUnsafe : evaluateExit e = .unsafeLeak) :
    evaluateBody exits = .unsafeLeak := by
  unfold evaluateBody
  suffices ∀ acc, exits.foldl (fun acc x => combineVerdict acc (evaluateExit x)) acc = .unsafeLeak by
    exact this .safe
  induction exits with
  | nil => cases hMem
  | cons x rest ih =>
    intro acc
    simp only [List.foldl_cons]
    cases hMem with
    | head =>
      rw [hUnsafe, combineVerdict_unsafe_right]
      exact foldl_unsafe_propagates rest
    | tail _ hTail =>
      exact ih hTail (combineVerdict acc (evaluateExit x))

theorem foldl_safe_iff (exits : List ExitNode) (acc : ExitVerdict) :
    exits.foldl (fun a e => combineVerdict a (evaluateExit e)) acc = .safe ↔
      acc = .safe ∧ ∀ e ∈ exits, evaluateExit e = .safe := by
  induction exits generalizing acc with
  | nil =>
    simp
  | cons x rest ih =>
    simp only [List.foldl_cons, List.mem_cons]
    rw [ih]
    constructor
    · rintro ⟨hComb, hRest⟩
      have ⟨hAcc, hX⟩ : acc = .safe ∧ evaluateExit x = .safe := by
        cases acc <;> cases hx : evaluateExit x <;> simp_all [combineVerdict]
      refine ⟨hAcc, ?_⟩
      intro e he
      cases he with
      | inl hEq => rw [hEq]; exact hX
      | inr hIn => exact hRest e hIn
    · rintro ⟨hAcc, hAll⟩
      have hX : evaluateExit x = .safe := hAll x (Or.inl rfl)
      refine ⟨by simp [hAcc, hX, combineVerdict], ?_⟩
      intro e he
      exact hAll e (Or.inr he)

/-- A multi-exit body is `safe` if and only if every exit is `safe`. -/
theorem body_safe_iff_all_exits_safe (exits : List ExitNode) :
    evaluateBody exits = .safe ↔ ∀ e ∈ exits, evaluateExit e = .safe := by
  unfold evaluateBody
  rw [foldl_safe_iff]
  simp

/-! ## Concrete non-vacuity witnesses matching the held-out fixture suite -/

private def accusingPos : ReturnPosition :=
  { strictAdmits := false, decidesAdmits := true, canonicalPlace := true }

private def transferPos : ReturnPosition :=
  { strictAdmits := true, decidesAdmits := true, canonicalPlace := true }

private def refusedPos : ReturnPosition :=
  { strictAdmits := false, decidesAdmits := false, canonicalPlace := true }

/-- Witness 1: acquiring body returning `ctx->backlog->head` while dropping an
    owned allocation accuses `unsafeLeak` with a `residual` observation. -/
theorem witness_backlog_chunk_leak :
    let e : ExitNode :=
      { returnPos := accusingPos
        returnsOwnedPlace := false
        siteAtEntry := .live
        baseReleased := false
        unmodeledBeforeExit := false }
    evaluateExit e = .unsafeLeak ∧ exitResidual e = .residual := by
  decide

/-- Witness 2: conditional early-exit body where the early exit drops the owned
    allocation at `return ctx->chunk;` while the normal exit frees it before
    `return ctx->backlog->head;` yields `unsafeLeak`. -/
theorem witness_conditional_early_exit_leak :
    let earlyLeak : ExitNode :=
      { returnPos := accusingPos
        returnsOwnedPlace := false
        siteAtEntry := .live
        baseReleased := false
        unmodeledBeforeExit := false }
    let cleanExit : ExitNode :=
      { returnPos := accusingPos
        returnsOwnedPlace := false
        siteAtEntry := .released
        baseReleased := false
        unmodeledBeforeExit := false }
    evaluateBody [earlyLeak, cleanExit] = .unsafeLeak := by
  decide

/-- Witness 3: safe control returning the owned allocation itself (`return tmp;`)
    discharges the obligation and yields `safe`. -/
theorem witness_transfer_control_safe :
    let e : ExitNode :=
      { returnPos := transferPos
        returnsOwnedPlace := true
        siteAtEntry := .live
        baseReleased := false
        unmodeledBeforeExit := false }
    evaluateExit e = .safe := by
  decide

/-- Witness 4: safe control freeing the owned allocation before returning
    `ctx->backlog->head` yields `safe`. -/
theorem witness_freed_before_chain_return_safe :
    let e : ExitNode :=
      { returnPos := accusingPos
        returnsOwnedPlace := false
        siteAtEntry := .released
        baseReleased := false
        unmodeledBeforeExit := false }
    evaluateExit e = .safe := by
  decide

/-- Witness 5: fail-closed negative control (refused bound/uncontracted return
    with no live leak) yields `unknown`, never `safe`. -/
theorem witness_refused_bound_base_unknown :
    let e : ExitNode :=
      { returnPos := refusedPos
        returnsOwnedPlace := false
        siteAtEntry := .released
        baseReleased := false
        unmodeledBeforeExit := false }
    evaluateExit e = .unknown := by
  decide

end QCore.ReturnPositionAccusingArm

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

import QCore.ListIteration

/-!
# Intrusive-list iteration premises & residual leaf refusals (card `W45-ILI-PREMISES`)

Formalizes the stated premises of gateway constraint 5l (`legacy_list_iteration.rs`)
and the fail-closed refusal of header and element-read leaves whenever any premise
or structural requirement fails:

1. **Stated rule 5l premises (`IliPremises`).**
   Admitting an `mk_list`/`cfl_list` header requires:
   * `P-ILI-BODY` (`bodyLeavesCursors`): the body does not write, step, or take
     the address of `C`/`N` (including parenthesised writes, FQ-75);
   * `P-ILI-UNTRACKED` (`untrackedGuardHolds`): the lexical guard holds (no call
     receives both `&X->…`/`&X.…` of a possibly tracked `X` and the iterated head);
   * `P-ILI-CALLEE-FRAME` (`calleeFrameHolds`): a callee handed the container does
     not unlink the protected node;
   * `P-ILI-BRACED` (`bodyBraced`): the loop body is a braced block;
   * typed head chain (`headTyped`: `head_read` succeeds) and non-formal cursors
     (`cursorNotFormal`).
   Violation of **any** premise declines the header (`HeaderDecision.declinedListInit`),
   refuses the ordinary `for` init lowering (`QCore.ListIteration.ordinaryInitRead`),
   and yields `AnalysisStatus.unknown` (never `.safe`).

2. **Rule 4 frame protection (`plain` vs `safe`).**
   Even when all premises hold, a plain iteration refuses unlinking its current
   node (`Body.unlinkCurrent`) and a safe iteration refuses unlinking its saved
   successor (`Body.unlinkSuccessor`), both yielding `AnalysisStatus.unknown`.
   Every admitted `(kind, body)` pair with all premises holding runs to completion
   on every well-formed ring without reading a cleared link
   (`QCore.ListIteration.an_admitted_body_never_reads_a_cleared_link`).

3. **Element-read leaf admission & refusal (`ElementOrigin`).**
   A `container_of` element read is admitted only when its shape matches, its
   destination is not a formal parameter, and its pointer operand is one of:
   * an active cursor or saved successor of an **admitted** iteration frame;
   * an unwritten, never-bound formal parameter (the callback idiom);
   * `(H)->next` / `(H)->prev` of a typed head `H`.
   Element reads over declined-iteration cursors, untyped head chains, written or
   bound formals, arbitrary pointers, formal destinations, or malformed shapes
   stay refused (`AnalysisStatus.unknown`, never `.safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_list_iteration.rs` (`begin_list_iteration`,
  `declined_list_init`, `list_element_binding`, `frame_refusal`, `function_facts`)
* `crates/qcore-c-gateway/tests/w45_ili_premises.rs`
-/

namespace QCore.W45IliPremises

open QCore.ListIteration

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

/-! ## 2. Rule 5l stated premises and header-leaf admission -/

/-- The premises and structural guards required by gateway constraint 5l
    before admitting an `mk_list`/`cfl_list` iteration header. -/
structure IliPremises where
  /-- `P-ILI-BODY`: body does not write, step, or address `C`/`N`. -/
  bodyLeavesCursors : Bool
  /-- `P-ILI-UNTRACKED`: lexical guard holds (no call links a possibly tracked
      object into the iterated head). -/
  untrackedGuardHolds : Bool
  /-- `P-ILI-CALLEE-FRAME`: callees handed the container do not unlink the
      protected node. -/
  calleeFrameHolds : Bool
  /-- `P-ILI-BRACED`: loop body is a braced block. -/
  bodyBraced : Bool
  /-- `head_read` succeeds on the head spelling `H` (typed root and chain). -/
  headTyped : Bool
  /-- Neither cursor `C` nor successor `N` is a formal parameter. -/
  cursorNotFormal : Bool
  deriving DecidableEq, Repr

/-- All six rule-5l admission conditions hold simultaneously. -/
def allPremisesHold (p : IliPremises) : Bool :=
  p.bodyLeavesCursors &&
  p.untrackedGuardHolds &&
  p.calleeFrameHolds &&
  p.bodyBraced &&
  p.headTyped &&
  p.cursorNotFormal

/-- The header-level routing decision in `Parser::begin_list_iteration` /
    `Parser::declined_list_init`. -/
inductive HeaderDecision where
  /-- All premises hold: push `Frame` and model the iteration. -/
  | admitted
  /-- Recognised list header, but at least one premise failed: decline and
      refuse the init via `declined_list_init`. -/
  | declinedListInit
  /-- Not a recognised `mk_list`/`cfl_list` header: leave to ordinary `for`. -/
  | otherHeader
  deriving DecidableEq, Repr

/-- Route a `for` header according to `recognise_header` and `IliPremises`. -/
def headerDecision (headerRecognised : Bool) (p : IliPremises) : HeaderDecision :=
  if !headerRecognised then
    .otherHeader
  else if allPremisesHold p then
    .admitted
  else
    .declinedListInit

/-- Verdict contribution of a recognised list-iteration header and its body. -/
def headerVerdict (k : Kind) (b : Body) (headerRecognised : Bool) (p : IliPremises) :
    AnalysisStatus :=
  match headerDecision headerRecognised p with
  | .admitted => if admitted k b then .safe else .unknown
  | .declinedListInit => .unknown
  | .otherHeader => .unknown

theorem header_declined_when_body_writes_cursor (p : IliPremises)
    (h : p.bodyLeavesCursors = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

theorem header_declined_when_untracked_guard_fails (p : IliPremises)
    (h : p.untrackedGuardHolds = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

theorem header_declined_when_callee_frame_unproved (p : IliPremises)
    (h : p.calleeFrameHolds = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

theorem header_declined_when_unbraced (p : IliPremises)
    (h : p.bodyBraced = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

theorem header_declined_when_head_untyped (p : IliPremises)
    (h : p.headTyped = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

theorem header_declined_when_cursor_formal (p : IliPremises)
    (h : p.cursorNotFormal = false) :
    headerDecision true p = .declinedListInit := by
  simp [headerDecision, allPremisesHold, h]

/-- A declined list header never falls back to the ordinary `for` init reader
    (`QCore.ListIteration.ordinaryInitRead`). -/
theorem declined_header_ordinary_init_refused (p : IliPremises) (typedRead : Bool)
    (h : headerDecision true p = .declinedListInit) :
    ordinaryInitRead true typedRead = false ∧
      ∀ k b, headerVerdict k b true p = .unknown := by
  refine ⟨a_declined_list_header_is_refused typedRead, ?_⟩
  intro k b
  simp [headerVerdict, h]

/-- `headerVerdict` is `.safe` iff the header is recognised, every premise
    holds, and rule 4 admits `(k, b)`. -/
theorem headerVerdict_safe_iff (k : Kind) (b : Body) (headerRecognised : Bool) (p : IliPremises) :
    headerVerdict k b headerRecognised p = .safe ↔
      headerRecognised = true ∧ allPremisesHold p = true ∧ admitted k b = true := by
  cases headerRecognised with
  | false => simp [headerVerdict, headerDecision]
  | true =>
    cases hprem : allPremisesHold p with
    | false => simp [headerVerdict, headerDecision, hprem]
    | true =>
      cases hadm : admitted k b with
      | false => simp [headerVerdict, headerDecision, hprem, hadm]
      | true => simp [headerVerdict, headerDecision, hprem, hadm]

/-- Any `Safe` header verdict guarantees the modeled loop runs to completion
    on every well-formed ring without reading a cleared link. -/
theorem admitted_header_runs_without_cleared_link (k : Kind) (b : Body)
    (headerRecognised : Bool) (p : IliPremises) (r : Ring)
    (hsafe : headerVerdict k b headerRecognised p = .safe) (hd : distinct r) :
    ∃ v, run k b (r.length + 1) r r.head? = some v := by
  have ⟨_, _, hadm⟩ := (headerVerdict_safe_iff k b headerRecognised p).mp hsafe
  exact an_admitted_body_never_reads_a_cleared_link k b r hadm hd

/-- Rule 4 refuses unlinking the current element of a plain iteration even when
    all premises hold. -/
theorem plain_unlink_current_unknown (p : IliPremises) :
    headerVerdict .plain .unlinkCurrent true p = .unknown := by
  cases hprem : allPremisesHold p <;> simp [headerVerdict, headerDecision, hprem, admitted]

/-- Rule 4 admits unlinking the current element of a safe iteration when all
    premises hold. -/
theorem safe_unlink_current_safe_under_premises (p : IliPremises)
    (hprem : allPremisesHold p = true) :
    headerVerdict .safe .unlinkCurrent true p = .safe := by
  simp [headerVerdict, headerDecision, hprem, admitted]

/-- Rule 4 refuses unlinking the saved successor of a safe iteration even when
    all premises hold. -/
theorem safe_unlink_successor_unknown (p : IliPremises) :
    headerVerdict .safe .unlinkSuccessor true p = .unknown := by
  cases hprem : allPremisesHold p <;> simp [headerVerdict, headerDecision, hprem, admitted]

/-! ## 3. Element-read (`container_of`) leaf admission & refusal -/

/-- The pointer operand category of a `container_of` element read in
    `Parser::list_element_binding`. -/
inductive ElementOrigin where
  /-- Active cursor or saved successor of a loop frame whose header was
      admitted (`frameAdmitted = true`) or declined (`frameAdmitted = false`). -/
  | loopCursor (frameAdmitted : Bool)
  /-- Callback idiom: a formal parameter never written and never bound. -/
  | formalParam (isFormal unwritten neverBound : Bool)
  /-- First/last element read `(H)->next` or `(H)->prev` of a head `H`. -/
  | headFirstOrLast (headTyped : Bool)
  /-- Any other local pointer or expression. -/
  | otherPointer
  deriving DecidableEq, Repr

/-- Whether `Parser::list_element_binding` admits an element-read leaf. -/
def elementAdmitted (shapeValid destNotFormal : Bool) (orig : ElementOrigin) : Bool :=
  if !shapeValid || !destNotFormal then
    false
  else
    match orig with
    | .loopCursor frameAdmitted => frameAdmitted
    | .formalParam isFormal unwritten neverBound => isFormal && unwritten && neverBound
    | .headFirstOrLast headTyped => headTyped
    | .otherPointer => false

/-- Verdict contribution of an element-read (`container_of`) leaf. -/
def elementVerdict (shapeValid destNotFormal : Bool) (orig : ElementOrigin) : AnalysisStatus :=
  if elementAdmitted shapeValid destNotFormal orig then .safe else .unknown

/-- An element read over a cursor whose iteration was declined stays refused
    (`Unknown`, never `Safe`). -/
theorem element_over_declined_cursor_unknown (shapeValid destNotFormal : Bool) :
    elementVerdict shapeValid destNotFormal (.loopCursor false) = .unknown := by
  cases shapeValid <;> cases destNotFormal <;> rfl

/-- An element read over an untyped head chain stays refused (`Unknown`). -/
theorem element_over_untyped_head_unknown (shapeValid destNotFormal : Bool) :
    elementVerdict shapeValid destNotFormal (.headFirstOrLast false) = .unknown := by
  cases shapeValid <;> cases destNotFormal <;> rfl

/-- An element read over a written formal parameter stays refused (`Unknown`). -/
theorem element_over_written_formal_unknown (shapeValid destNotFormal isFormal neverBound : Bool) :
    elementVerdict shapeValid destNotFormal (.formalParam isFormal false neverBound) = .unknown := by
  cases shapeValid <;> cases destNotFormal <;> cases isFormal <;> cases neverBound <;> rfl

/-- An element read over a bound formal parameter stays refused (`Unknown`). -/
theorem element_over_bound_formal_unknown (shapeValid destNotFormal isFormal unwritten : Bool) :
    elementVerdict shapeValid destNotFormal (.formalParam isFormal unwritten false) = .unknown := by
  cases shapeValid <;> cases destNotFormal <;> cases isFormal <;> cases unwritten <;> rfl

/-- An element read whose destination is a formal parameter stays refused (`Unknown`). -/
theorem element_formal_dest_unknown (shapeValid : Bool) (orig : ElementOrigin) :
    elementVerdict shapeValid false orig = .unknown := by
  cases shapeValid <;> simp [elementVerdict, elementAdmitted]

/-- A malformed `container_of` statement expression stays refused (`Unknown`). -/
theorem element_malformed_shape_unknown (destNotFormal : Bool) (orig : ElementOrigin) :
    elementVerdict false destNotFormal orig = .unknown := by
  simp [elementVerdict, elementAdmitted]

/-- An element read over an arbitrary non-cursor pointer stays refused (`Unknown`). -/
theorem element_other_pointer_unknown (shapeValid destNotFormal : Bool) :
    elementVerdict shapeValid destNotFormal .otherPointer = .unknown := by
  cases shapeValid <;> cases destNotFormal <;> rfl

/-- A valid element read over an admitted iteration cursor is `Safe` and moves
    no resource custody (`QCore.ListIteration.element_binding_moves_no_custody`). -/
theorem element_over_admitted_cursor_safe (s : State) (x : Nat) :
    elementVerdict true true (.loopCursor true) = .safe ∧
      (bindElement s x).status = s.status ∧ (bindElement s x).binding x = none := by
  have hcust := element_binding_moves_no_custody s x
  exact ⟨rfl, hcust.1, hcust.2.1⟩

/-! ## 4. Function-level composition of header and element leaves -/

/-- Composed verdict for a function containing an intrusive-list iteration
    header and an element-read leaf. -/
def functionVerdict (k : Kind) (b : Body) (headerRecognised : Bool) (p : IliPremises)
    (shapeValid destNotFormal : Bool) (orig : ElementOrigin) : AnalysisStatus :=
  joinStatus
    (headerVerdict k b headerRecognised p)
    (elementVerdict shapeValid destNotFormal orig)

/-- If the header leaf is refused (`Unknown`), the function is never `Safe`. -/
theorem refused_header_never_safe (k : Kind) (b : Body) (headerRecognised : Bool)
    (p : IliPremises) (shapeValid destNotFormal : Bool) (orig : ElementOrigin)
    (h : headerVerdict k b headerRecognised p = .unknown) :
    functionVerdict k b headerRecognised p shapeValid destNotFormal orig ≠ .safe := by
  unfold functionVerdict
  rw [h]
  exact joinStatus_unknown_left_never_safe _

/-- If the element-read leaf is refused (`Unknown`), the function is never `Safe`. -/
theorem refused_element_never_safe (k : Kind) (b : Body) (headerRecognised : Bool)
    (p : IliPremises) (shapeValid destNotFormal : Bool) (orig : ElementOrigin)
    (h : elementVerdict shapeValid destNotFormal orig = .unknown) :
    functionVerdict k b headerRecognised p shapeValid destNotFormal orig ≠ .safe := by
  unfold functionVerdict
  rw [h]
  exact joinStatus_unknown_never_safe _

/-! ## 5. Concrete conformance witness -/

/-- All premises satisfied. -/
def satisfiedPremises : IliPremises :=
  { bodyLeavesCursors := true
    untrackedGuardHolds := true
    calleeFrameHolds := true
    bodyBraced := true
    headTyped := true
    cursorNotFormal := true }

/-- Concrete witness exercising every branch of `W45-ILI-PREMISES`:
    1. Valid plain keep + admitted cursor element → `Safe`.
    2. Valid safe unlink-current + admitted cursor element → `Safe`.
    3. Unbraced body (`P-ILI-BRACED` violated) → `Unknown`.
    4. Written cursor (`P-ILI-BODY` violated) → `Unknown`.
    5. Failed untracked guard (`P-ILI-UNTRACKED` violated) → `Unknown`.
    6. Untyped head chain → `Unknown`.
    7. Plain iteration unlinking current node (rule 4) → `Unknown`.
    8. Safe iteration unlinking saved successor (rule 4) → `Unknown`.
    9. Element read over declined cursor / arbitrary pointer → `Unknown`. -/
theorem concrete_w45_ili_premises_witness :
    functionVerdict .plain .keep true satisfiedPremises true true (.loopCursor true) = .safe ∧
    functionVerdict .safe .unlinkCurrent true satisfiedPremises true true (.loopCursor true) = .safe ∧
    functionVerdict .plain .keep true { satisfiedPremises with bodyBraced := false }
      true true (.loopCursor false) = .unknown ∧
    functionVerdict .plain .keep true { satisfiedPremises with bodyLeavesCursors := false }
      true true (.loopCursor false) = .unknown ∧
    functionVerdict .plain .keep true { satisfiedPremises with untrackedGuardHolds := false }
      true true (.loopCursor false) = .unknown ∧
    functionVerdict .plain .keep true { satisfiedPremises with headTyped := false }
      true true (.loopCursor false) = .unknown ∧
    functionVerdict .plain .unlinkCurrent true satisfiedPremises true true (.loopCursor true) = .unknown ∧
    functionVerdict .safe .unlinkSuccessor true satisfiedPremises true true (.loopCursor true) = .unknown ∧
    functionVerdict .plain .keep true satisfiedPremises true true .otherPointer = .unknown := by
  decide

end QCore.W45IliPremises

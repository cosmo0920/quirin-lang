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
# Interior result mode custody boundary (`CTX-C5-INTERIOR-RESULT-MODE`)

Formalizes the fail-closed custody boundary for card
**CTX-C5-INTERIOR-RESULT-MODE** (`resource_return_interior(owner, nullable|nonnull)`),
covering borrowed elements or members returned from a held container/element:

1. **Verdict lattice (`Verdict`, `joinVerdict`)**:
   * `safe < unknown < unsafe_` with monotone, associative, commutative join.
2. **Interior handle custody (`ParentState`, `InteriorAction`, `interiorActionVerdict`)**:
   * An interior result carries no ownership obligation for the caller:
     discarding it or using it in a `resource_borrowed` position (including
     chained `resource_return_interior` projection) while its parent is live
     certifies `Verdict.safe`.
   * Releasing (`freeInterior`) an interior result NEVER releases the parent
     and NEVER certifies `Verdict.safe`: it yields `Verdict.unsafe_`
     (`InvalidRelease` when the parent is locally owned and live, or
     `UseAfterRelease` when the parent is already released) and
     `Verdict.unknown` (`UnknownAlias`) when the parent is an opaque/formal
     parameter.
   * Consuming/escaping (`consumeInterior`) an interior result NEVER certifies
     `Verdict.safe`: it yields `Verdict.unsafe_` when the parent is already
     released and `Verdict.unknown` otherwise.
   * Using (`borrowUse`, `deriveChained`) or releasing (`freeInterior`) an
     interior result after its parent container has been released yields
     `Verdict.unsafe_` (`UseAfterRelease`), never `Verdict.safe`.
3. **Lifecycle trace model (`State`, `Event`, `step`, `runTrace`, `exitVerdict`)**:
   * Valid borrowed use while the parent is live followed by releasing the
     parent certifies `Verdict.safe`.
   * Releasing the interior pointer does not discharge the parent's custody
     obligation, and any non-`Safe` step is sticky across all subsequent events.
   * Freeing the interior pointer, using the interior pointer after parent
     release, or leaking the parent all remain strictly non-`Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`DerivedExtent::Interior`,
  `derive_pointer`, `derived_release_is_accusable`, `derived_custody_refusal`,
  `report_derived_pointer_violations`, `report_indirect_scalar_violations`)
* `crates/qcore-c-gateway/tests/ctx_interior_result_mode.rs`
-/

namespace QCore.CtxInteriorResultMode

/-! ## 1. Verdict lattice (`Safe < Unknown < Unsafe`) -/

/-- Three-point projection of the four-value verdict lattice
    (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join in the verdict lattice (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_safe_left (v : Verdict) :
    joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) :
    joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_comm (a b : Verdict) :
    joinVerdict a b = joinVerdict b a := by
  cases a <;> cases b <;> rfl

theorem joinVerdict_assoc (a b c : Verdict) :
    joinVerdict (joinVerdict a b) c = joinVerdict a (joinVerdict b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem joinVerdict_non_safe_left (a b : Verdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : Verdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

/-! ## 2. Parent custody state and interior actions -/

/-- Custody state of the parent container/element from which an interior
    pointer was derived via `resource_return_interior`. -/
inductive ParentState where
  /-- Locally acquired container/element that is currently live. -/
  | liveOwned
  /-- Locally acquired container/element that has already been released. -/
  | released
  /-- Opaque borrowed formal parameter (not locally owned by this frame). -/
  | borrowedFormal
  deriving DecidableEq, Repr

/-- Operations performed on a `resource_return_interior` result handle. -/
inductive InteriorAction where
  /-- Read/write or pass the interior handle to a `resource_borrowed` callee. -/
  | borrowUse
  /-- Derive a further interior member from the interior handle via another
      `resource_return_interior` callee. -/
  | deriveChained
  /-- Pass the interior handle to a release callee (`free`/`q_free`/`ctx_destroy`). -/
  | freeInterior
  /-- Pass the interior handle to an ownership-consuming / escape position. -/
  | consumeInterior
  /-- Discard the interior handle without custody transfer or use. -/
  | discard
  deriving DecidableEq, Repr

/-- Single-step fail-closed verdict for an action on an interior result,
    matching `derived_release_is_accusable`, `derived_custody_refusal`,
    `report_derived_pointer_violations`, and `report_indirect_scalar_violations`. -/
def interiorActionVerdict (parent : ParentState) (action : InteriorAction) : Verdict :=
  match action with
  | .discard => .safe
  | .borrowUse | .deriveChained =>
    match parent with
    | .liveOwned | .borrowedFormal => .safe
    | .released => .unsafe_
  | .freeInterior =>
    match parent with
    | .liveOwned => .unsafe_
    | .released => .unsafe_
    | .borrowedFormal => .unknown
  | .consumeInterior =>
    match parent with
    | .released => .unsafe_
    | .liveOwned | .borrowedFormal => .unknown

/-! ## 3. Single-step fail-closed theorems -/

theorem free_interior_never_safe (p : ParentState) :
    interiorActionVerdict p .freeInterior ≠ .safe := by
  cases p <;> simp [interiorActionVerdict]

theorem free_interior_of_live_parent_is_unsafe :
    interiorActionVerdict .liveOwned .freeInterior = .unsafe_ := rfl

theorem free_interior_of_released_parent_is_unsafe :
    interiorActionVerdict .released .freeInterior = .unsafe_ := rfl

theorem free_interior_of_formal_parent_is_unknown :
    interiorActionVerdict .borrowedFormal .freeInterior = .unknown := rfl

theorem consume_interior_never_safe (p : ParentState) :
    interiorActionVerdict p .consumeInterior ≠ .safe := by
  cases p <;> simp [interiorActionVerdict]

theorem use_after_parent_release_is_unsafe :
    interiorActionVerdict .released .borrowUse = .unsafe_ := rfl

theorem use_after_parent_release_never_safe :
    interiorActionVerdict .released .borrowUse ≠ .safe := by
  simp [interiorActionVerdict]

theorem chained_derive_after_parent_release_is_unsafe :
    interiorActionVerdict .released .deriveChained = .unsafe_ := rfl

theorem borrow_use_while_parent_live_is_safe :
    interiorActionVerdict .liveOwned .borrowUse = .safe := rfl

theorem chained_derive_while_parent_live_is_safe :
    interiorActionVerdict .liveOwned .deriveChained = .safe := rfl

theorem borrow_use_of_formal_parent_is_safe :
    interiorActionVerdict .borrowedFormal .borrowUse = .safe := rfl

theorem discard_interior_is_safe (p : ParentState) :
    interiorActionVerdict p .discard = .safe := rfl

theorem safe_iff_action_characterization (p : ParentState) (a : InteriorAction) :
    interiorActionVerdict p a = .safe ↔
      a = .discard ∨
      ((a = .borrowUse ∨ a = .deriveChained) ∧
        (p = .liveOwned ∨ p = .borrowedFormal)) := by
  cases p <;> cases a <;> simp [interiorActionVerdict]

/-! ## 4. Lifecycle trace model (parent custody + interior handle) -/

/-- Abstract custody state for a single parent container and a derived
    interior handle (`resource_return_interior`). -/
structure State where
  parent : ParentState
  hasInterior : Bool
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Initial state for a function that allocates its own parent container. -/
def State.initOwned : State :=
  { parent := .liveOwned, hasInterior := false, verdict := .safe }

/-- Initial state for a function receiving a borrowed formal parent. -/
def State.initFormal : State :=
  { parent := .borrowedFormal, hasInterior := false, verdict := .safe }

/-- Trace events over the parent container and its interior handle. -/
inductive Event where
  /-- Obtain an interior pointer from the parent (`resource_return_interior`). -/
  | takeInterior
  /-- Perform a borrowed use or dereference on the interior pointer. -/
  | useInterior
  /-- Chain a second `resource_return_interior` projection from the interior pointer. -/
  | deriveChained
  /-- Attempt to free the interior pointer directly. -/
  | freeInterior
  /-- Attempt to pass the interior pointer to an ownership-consuming sink. -/
  | consumeInterior
  /-- Release the parent container (`ctx_destroy` / `q_free`). -/
  | freeParent
  deriving DecidableEq, Repr

/-- Transition function for a single lifecycle event. -/
def step (st : State) : Event → State
  | .takeInterior =>
    let v := interiorActionVerdict st.parent .borrowUse
    { st with hasInterior := true, verdict := joinVerdict st.verdict v }
  | .useInterior =>
    let v := if st.hasInterior then interiorActionVerdict st.parent .borrowUse else .unknown
    { st with verdict := joinVerdict st.verdict v }
  | .deriveChained =>
    let v := if st.hasInterior then interiorActionVerdict st.parent .deriveChained else .unknown
    { st with verdict := joinVerdict st.verdict v }
  | .freeInterior =>
    -- Freeing an interior handle NEVER releases the parent container.
    let v := if st.hasInterior then interiorActionVerdict st.parent .freeInterior else .unknown
    { st with verdict := joinVerdict st.verdict v }
  | .consumeInterior =>
    -- Consuming an interior handle NEVER releases the parent container.
    let v := if st.hasInterior then interiorActionVerdict st.parent .consumeInterior else .unknown
    { st with verdict := joinVerdict st.verdict v }
  | .freeParent =>
    match st.parent with
    | .liveOwned => { st with parent := .released }
    | .released => { st with verdict := joinVerdict st.verdict .unsafe_ }
    | .borrowedFormal => { st with verdict := joinVerdict st.verdict .unknown }

/-- Execute a sequence of lifecycle events. -/
def runTrace (st : State) (events : List Event) : State :=
  events.foldl step st

/-- Function-exit verdict: a locally owned parent that was never released
    is a `ResourceLeak` (`Verdict.unsafe_`). -/
def exitVerdict (st : State) : Verdict :=
  match st.parent with
  | .liveOwned => joinVerdict st.verdict .unsafe_
  | .released | .borrowedFormal => st.verdict

/-! ## 5. Lifecycle trace theorems -/

theorem verdict_monotone_step (st : State) (e : Event) (h : st.verdict ≠ .safe) :
    (step st e).verdict ≠ .safe := by
  cases e with
  | takeInterior =>
    exact joinVerdict_non_safe_left _ _ h
  | useInterior =>
    exact joinVerdict_non_safe_left _ _ h
  | deriveChained =>
    exact joinVerdict_non_safe_left _ _ h
  | freeInterior =>
    exact joinVerdict_non_safe_left _ _ h
  | consumeInterior =>
    exact joinVerdict_non_safe_left _ _ h
  | freeParent =>
    cases hP : st.parent with
    | liveOwned => simp [step, hP, h]
    | released =>
      simp only [step, hP]
      exact joinVerdict_non_safe_left _ _ h
    | borrowedFormal =>
      simp only [step, hP]
      exact joinVerdict_non_safe_left _ _ h

theorem verdict_monotone_runTrace (st : State) (events : List Event)
    (h : st.verdict ≠ .safe) :
    (runTrace st events).verdict ≠ .safe := by
  induction events generalizing st with
  | nil => exact h
  | cons e rest ih =>
    exact ih (step st e) (verdict_monotone_step st e h)

theorem free_interior_does_not_release_parent (st : State) :
    (step st .freeInterior).parent = st.parent := rfl

theorem free_interior_step_never_safe (st : State) :
    (step st .freeInterior).verdict ≠ .safe := by
  unfold step
  cases st.hasInterior with
  | false =>
    simp only [Bool.false_eq_true, ↓reduceIte]
    exact joinVerdict_non_safe_right _ _ (by decide)
  | true =>
    simp only [↓reduceIte]
    exact joinVerdict_non_safe_right _ _ (free_interior_never_safe st.parent)

theorem exitVerdict_non_safe_if_state_non_safe (st : State) (h : st.verdict ≠ .safe) :
    exitVerdict st ≠ .safe := by
  cases hP : st.parent with
  | liveOwned =>
    simp only [exitVerdict, hP]
    exact joinVerdict_non_safe_left _ _ h
  | released => simp [exitVerdict, hP, h]
  | borrowedFormal => simp [exitVerdict, hP, h]

/-- Positive control: borrowing an interior result while the parent is live,
    using it, and then freeing the parent certifies `Safe`. -/
theorem trace_borrow_while_live_then_free_parent_is_safe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .useInterior, .freeParent]) = .safe := rfl

/-- Positive control: chained interior projection while the parent is live,
    using the inner member, and then freeing the parent certifies `Safe`. -/
theorem trace_chained_interior_while_live_then_free_parent_is_safe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .deriveChained, .useInterior, .freeParent]) = .safe := rfl

/-- Positive control: borrowing an interior result from a formal parameter and
    using it without freeing certifies `Safe`. -/
theorem trace_formal_parent_borrow_use_is_safe :
    exitVerdict (runTrace State.initFormal
      [.takeInterior, .useInterior]) = .safe := rfl

/-- Negative control: freeing the interior pointer while the parent is live
    stays `Unsafe` even when the parent is subsequently freed. -/
theorem trace_free_interior_then_free_parent_is_unsafe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .freeInterior, .freeParent]) = .unsafe_ := rfl

/-- Negative control: freeing the interior pointer of a formal parameter stays
    `Unknown` (never `Safe`). -/
theorem trace_free_interior_of_formal_parent_is_unknown :
    exitVerdict (runTrace State.initFormal
      [.takeInterior, .freeInterior]) = .unknown := rfl

/-- Negative control: using the interior pointer after freeing the parent stays
    `Unsafe` (never `Safe`). -/
theorem trace_free_parent_then_use_interior_is_unsafe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .freeParent, .useInterior]) = .unsafe_ := rfl

/-- Negative control: freeing the interior pointer after freeing the parent
    stays `Unsafe` (never `Safe`). -/
theorem trace_free_parent_then_free_interior_is_unsafe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .freeParent, .freeInterior]) = .unsafe_ := rfl

/-- Negative control: borrowing an interior pointer and omitting the parent's
    release leaks the parent (`Unsafe`, never `Safe`). -/
theorem trace_borrow_interior_leak_parent_is_unsafe :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .useInterior]) = .unsafe_ := rfl

/-- Negative control: passing an interior pointer to an ownership-consuming
    sink stays non-`Safe` even when the parent is subsequently freed. -/
theorem trace_consume_interior_then_free_parent_is_unknown :
    exitVerdict (runTrace State.initOwned
      [.takeInterior, .consumeInterior, .freeParent]) = .unknown := rfl

end QCore.CtxInteriorResultMode

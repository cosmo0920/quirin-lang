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

import QCore.ElaboratorCallFootprints

/-!
# Elaborator footprintless calls fail-closed boundary
(card CG05-ELABORATOR-FOOTPRINTLESS-CALLS)

Formalizes the fail-closed conformance boundary for elaborated statements,
conditions, and returns (gateway rule 10s / 11n) whose inner or top-level call
has no contract footprint in force, matching:

* `crates/qcore-c-gateway/src/elaboration.rs` (`Elaborator::call`,
  `EvalGraph::check_with_footprints`),
* `crates/qcore-c-gateway/src/legacy_elaboration.rs` (`elaborate_statement`,
  `lower_step`, `lower_event`, `elaborate_return`, `elaborated_condition`,
  `elaborate_condition`), and
* `crates/qcore-c-gateway/src/legacy_elaborator_calls.rs`
  (`footprint_call_events`, `footprint_call`).

## Boundary

1. **Unordered call pairs (`EvalGraph::check_with_footprints`)**: any unordered
   pair containing a call without a footprint (`.call none`) is refused by
   `callPair` (`QCore.ElaboratorCallFootprints.a_footprintless_call_is_refused`),
   e.g. `x += opaque_i();`.
2. **Sequenced call pieces (`lower_step` / `footprint_call_events` /
   `lower_event`)**: even when a footprintless call is sequenced with every
   other event in the full expression — such as in a comma sequence
   `(void)opaque_step(p), q_free(p);` or a cast/operator sequence
   `x = (int)opaque_i();` — `footprint_call_events` requires every `Event::Call`
   to carry an entry in `call_footprints` and `lower_event` unconditionally
   refuses `Event::Call`. Any footprintless call therefore refuses fail-closed
   (`Unknown`, never `Safe`).
3. **Elaborated conditions (`elaborated_condition` / `elaborate_condition`)**:
   calls outside type queries are declined at the entry gate and
   `elaboration_context` carries no call footprints; `lower_events` refuses
   every `Event::Call`. Thus `if ((x = opaque_i()) > 0)` refuses fail-closed.
4. **Elaborated returns (`elaborated_return` / `elaborate_return`)**:
   leading comma pieces go through `lower_step` (refusing footprintless calls),
   and the final scalar value uses `elaboration_context` (`calls: None`) and
   `lower_events` (refusing every `Event::Call`). Thus
   `return (x = opaque_i()), 0;` refuses fail-closed.
5. **Positive control**: an elaborated statement sequence whose every call
   carries a contract footprint and whose unordered pairs commute (such as
   `(void)r_borrow_code(p), x = r_borrow_code(p);` or
   `x += r_borrow_code(p);`) is admitted (`Safe`).

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.ElaboratorFootprintlessCalls

open QCore.NestedCallEffects
open QCore.ElaboratorCallFootprints

/-- Whether an elaborated event is a call lacking a contract footprint. -/
def isFootprintlessCall : EEv → Bool
  | .call none => true
  | _ => false

/-- Whether an event list contains any call lacking a contract footprint. -/
def hasFootprintlessCall (events : List EEv) : Bool :=
  events.any isFootprintlessCall

/-- Whether an event list contains any call at all. -/
def hasAnyCall (events : List EEv) : Bool :=
  events.any isCall

/-- Check every unordered pair `(a, b)` where at least one event is a call
using `QCore.ElaboratorCallFootprints.callPair`. -/
def checkUnorderedCalls (u : Nat → Bool) (unordered : List (EEv × EEv)) : Bool :=
  unordered.all fun (a, b) =>
    if isCall a || isCall b then callPair u a b else true

/-- Abstract elaborated statement: its sequenced pieces (each a list of events),
the unordered event pairs across the expression, and whether contract
instantiation succeeds for every contracted call. -/
structure ElaboratedStmt where
  pieces : List (List EEv)
  unordered : List (EEv × EEv)
  instantiationOk : Bool

/-- Abstract elaborated return: leading comma pieces, the final expression's
events, unordered pairs, and whether contract instantiation succeeds. -/
structure ElaboratedReturn where
  leading : List (List EEv)
  finalEvents : List EEv
  unordered : List (EEv × EEv)
  instantiationOk : Bool

/-- Abstract elaborated condition: its events and whether it has any call
outside unevaluated type queries. -/
structure ElaboratedCondition where
  events : List EEv
  callsOutsideTypeQueries : Bool

/-- Decision of the footprintless-call conformance boundary. -/
inductive Decision where
  | admit
  | refuseUnorderedCall
  | refuseFootprintlessCall
  | refuseCallInCondition
  | refuseCallInReturn
  | refuseCallLowering
  deriving DecidableEq, Repr

/-- Abstract verdict (`Safe` only when admitted; every refusal is fail-closed
`Unknown`). -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

def verdictOf : Decision → Verdict
  | .admit => .safe
  | .refuseUnorderedCall => .unknown
  | .refuseFootprintlessCall => .unknown
  | .refuseCallInCondition => .unknown
  | .refuseCallInReturn => .unknown
  | .refuseCallLowering => .unknown

/-- Statement elaboration and lowering decision (`elaborate_statement` +
`lower_step` + `footprint_call_events` + `lower_event`). -/
def decideStatement (u : Nat → Bool) (s : ElaboratedStmt) : Decision :=
  if !checkUnorderedCalls u s.unordered then
    .refuseUnorderedCall
  else if s.pieces.any hasFootprintlessCall then
    .refuseFootprintlessCall
  else if !s.instantiationOk then
    .refuseCallLowering
  else
    .admit

/-- Condition elaboration and lowering decision (`elaborated_condition` +
`elaborate_condition` + `lower_events`). -/
def decideCondition (c : ElaboratedCondition) : Decision :=
  if c.callsOutsideTypeQueries || hasAnyCall c.events then
    .refuseCallInCondition
  else
    .admit

/-- Return elaboration and lowering decision (`elaborated_return` +
`elaborate_return` + `lower_step` + `lower_events`). -/
def decideReturn (u : Nat → Bool) (r : ElaboratedReturn) : Decision :=
  if !checkUnorderedCalls u r.unordered then
    .refuseUnorderedCall
  else if r.leading.any hasFootprintlessCall then
    .refuseFootprintlessCall
  else if hasAnyCall r.finalEvents then
    .refuseCallInReturn
  else if !r.instantiationOk then
    .refuseCallLowering
  else
    .admit

/-- Any unordered pair containing a footprintless call fails `checkUnorderedCalls`. -/
theorem footprintless_call_fails_unordered_check (u : Nat → Bool)
    (unordered : List (EEv × EEv)) (e : EEv)
    (hmem : (.call none, e) ∈ unordered ∨ (e, .call none) ∈ unordered) :
    checkUnorderedCalls u unordered = false := by
  unfold checkUnorderedCalls
  rw [List.all_eq_false]
  rcases hmem with h | h
  · refine ⟨(.call none, e), h, ?_⟩
    simp [isCall, (a_footprintless_call_is_refused u e).1]
  · refine ⟨(e, .call none), h, ?_⟩
    simp [isCall, (a_footprintless_call_is_refused u e).2]

/-- Any elaborated statement containing a piece with a footprintless call
refuses fail-closed (`Unknown`), even when every event is sequenced. -/
theorem statement_with_footprintless_call_refused (u : Nat → Bool)
    (s : ElaboratedStmt) (p : List EEv) (hp : p ∈ s.pieces)
    (hfp : .call none ∈ p) :
    verdictOf (decideStatement u s) = .unknown := by
  have hpiece : hasFootprintlessCall p = true := by
    unfold hasFootprintlessCall
    exact List.any_eq_true.mpr ⟨.call none, hfp, rfl⟩
  have hany : s.pieces.any hasFootprintlessCall = true :=
    List.any_eq_true.mpr ⟨p, hp, hpiece⟩
  unfold decideStatement
  cases hc : checkUnorderedCalls u s.unordered <;> simp [hany, verdictOf]

/-- Soundness invariant: if `decideStatement` certifies `Safe`, then every call
event in every piece carries a contract footprint (`some fp`). -/
theorem statement_safe_implies_all_calls_have_footprint (u : Nat → Bool)
    (s : ElaboratedStmt) (hsafe : verdictOf (decideStatement u s) = .safe) :
    ∀ p ∈ s.pieces, ∀ e ∈ p, isFootprintlessCall e = false := by
  intro p hp e he
  cases e with
  | call fp =>
    cases fp with
    | none =>
      have href := statement_with_footprintless_call_refused u s p hp he
      rw [href] at hsafe
      cases hsafe
    | some _ => rfl
  | readObject _ _ => rfl
  | writeObject _ _ => rfl
  | readPath _ _ _ => rfl
  | writePath _ _ _ => rfl
  | control => rfl

/-- Any elaborated condition containing a call (footprintless or not) refuses
fail-closed (`Unknown`). -/
theorem condition_with_call_refused (c : ElaboratedCondition)
    (h : c.callsOutsideTypeQueries = true ∨ ∃ e ∈ c.events, isCall e = true) :
    decideCondition c = .refuseCallInCondition ∧
    verdictOf (decideCondition c) = .unknown := by
  unfold decideCondition
  rcases h with hq | ⟨e, he, hcall⟩
  · simp [hq, verdictOf]
  · have hany : hasAnyCall c.events = true := List.any_eq_true.mpr ⟨e, he, hcall⟩
    simp [hany, verdictOf]

/-- Any elaborated return with a footprintless call in a leading comma piece
refuses fail-closed (`Unknown`). -/
theorem return_with_footprintless_leading_call_refused (u : Nat → Bool)
    (r : ElaboratedReturn) (p : List EEv) (hp : p ∈ r.leading)
    (hfp : .call none ∈ p) :
    verdictOf (decideReturn u r) = .unknown := by
  have hpiece : hasFootprintlessCall p = true :=
    List.any_eq_true.mpr ⟨.call none, hfp, rfl⟩
  have hany : r.leading.any hasFootprintlessCall = true :=
    List.any_eq_true.mpr ⟨p, hp, hpiece⟩
  unfold decideReturn
  cases hc : checkUnorderedCalls u r.unordered <;> simp [hany, verdictOf]

/-- Negative control 1: uncontracted call in comma statement
`(void)opaque_step(p), q_free(p);` refuses fail-closed (`Unknown`). -/
theorem comma_footprintless_call_refused (u : Nat → Bool) :
    verdictOf (decideStatement u
      { pieces := [[.call none], [.call (some releaseP)]]
        unordered := []
        instantiationOk := true }) = .unknown := by
  simp [decideStatement, checkUnorderedCalls, hasFootprintlessCall, isFootprintlessCall, verdictOf]

/-- Negative control 2: uncontracted call in compound assignment
`x += opaque_i();` refuses fail-closed (`Unknown`). -/
theorem compound_assign_footprintless_call_refused (u : Nat → Bool) (d : Nat) :
    decideStatement u
      { pieces := [[.readObject d true, .call none, .writeObject d false]]
        unordered := [(.readObject d true, .call none)]
        instantiationOk := true } = .refuseUnorderedCall ∧
    verdictOf (decideStatement u
      { pieces := [[.readObject d true, .call none, .writeObject d false]]
        unordered := [(.readObject d true, .call none)]
        instantiationOk := true }) = .unknown := by
  simp [decideStatement, checkUnorderedCalls, isCall, callPair, eventFootprint, verdictOf]

/-- Negative control 3: uncontracted call in cast/operator sequence
`x = (int)opaque_i();` refuses fail-closed (`Unknown`). -/
theorem cast_sequence_footprintless_call_refused (u : Nat → Bool) (d : Nat) :
    verdictOf (decideStatement u
      { pieces := [[.call none, .writeObject d false]]
        unordered := []
        instantiationOk := true }) = .unknown := by
  simp [decideStatement, checkUnorderedCalls, hasFootprintlessCall, isFootprintlessCall, verdictOf]

/-- Negative control 4: uncontracted call in elaborated condition
`if ((x = opaque_i()) > 0)` refuses fail-closed (`Unknown`). -/
theorem condition_footprintless_call_refused (d : Nat) :
    decideCondition
      { events := [.call none, .writeObject d false]
        callsOutsideTypeQueries := true } = .refuseCallInCondition ∧
    verdictOf (decideCondition
      { events := [.call none, .writeObject d false]
        callsOutsideTypeQueries := true }) = .unknown := by
  simp [decideCondition, verdictOf]

/-- Negative control 5: uncontracted call in elaborated return
`return (x = opaque_i()), 0;` refuses fail-closed (`Unknown`). -/
theorem return_footprintless_call_refused (u : Nat → Bool) (d : Nat) :
    verdictOf (decideReturn u
      { leading := [[.call none, .writeObject d false]]
        finalEvents := []
        unordered := []
        instantiationOk := true }) = .unknown := by
  simp [decideReturn, checkUnorderedCalls, hasFootprintlessCall, isFootprintlessCall, verdictOf]

/-- Positive control 1: elaborated comma/assignment sequence using only
contracted calls `(void)r_borrow_code(p), x = r_borrow_code(p);` certifies
`Safe`. -/
theorem contracted_comma_sequence_admitted (u : Nat → Bool) (d : Nat) :
    decideStatement u
      { pieces := [[.call (some borrowP)], [.call (some borrowP), .writeObject d false]]
        unordered := []
        instantiationOk := true } = .admit ∧
    verdictOf (decideStatement u
      { pieces := [[.call (some borrowP)], [.call (some borrowP), .writeObject d false]]
        unordered := []
        instantiationOk := true }) = .safe := by
  simp [decideStatement, checkUnorderedCalls, hasFootprintlessCall, isFootprintlessCall, verdictOf]

/-- Positive control 2: compound assignment `x += r_borrow_code(p);` with an
unaliased scalar local `x` (`u d = true`) and contracted call certifies `Safe`. -/
theorem contracted_compound_assign_admitted (u : Nat → Bool) (d : Nat)
    (hu : u d = true) :
    decideStatement u
      { pieces := [[.readObject d true, .call (some borrowP), .writeObject d false]]
        unordered := [(.readObject d true, .call (some borrowP))]
        instantiationOk := true } = .admit ∧
    verdictOf (decideStatement u
      { pieces := [[.readObject d true, .call (some borrowP), .writeObject d false]]
        unordered := [(.readObject d true, .call (some borrowP))]
        instantiationOk := true }) = .safe := by
  have hcomm : callPair u (.readObject d true) (.call (some borrowP)) = true :=
    a_scalar_destination_read_commutes_with_a_call u d hu borrowP (by simp [sparesObject, borrowP])
  simp [decideStatement, checkUnorderedCalls, isCall, hcomm, hasFootprintlessCall,
    isFootprintlessCall, verdictOf]

/-- Decidable conformance vectors over `u0` (declaration `0` unaliased). -/
def conformanceVectors : List (Verdict × Verdict) := [
  -- Negative: comma with footprintless call
  (verdictOf (decideStatement u0
    { pieces := [[.call none], [.call (some releaseP)]], unordered := [], instantiationOk := true }),
   .unknown),
  -- Negative: compound assignment with footprintless call
  (verdictOf (decideStatement u0
    { pieces := [[.readObject 0 true, .call none, .writeObject 0 false]]
      unordered := [(.readObject 0 true, .call none)]
      instantiationOk := true }),
   .unknown),
  -- Negative: cast/operator sequence with footprintless call
  (verdictOf (decideStatement u0
    { pieces := [[.call none, .writeObject 0 false]], unordered := [], instantiationOk := true }),
   .unknown),
  -- Negative: elaborated condition with footprintless call
  (verdictOf (decideCondition
    { events := [.call none, .writeObject 0 false], callsOutsideTypeQueries := true }),
   .unknown),
  -- Negative: elaborated return with footprintless call
  (verdictOf (decideReturn u0
    { leading := [[.call none, .writeObject 0 false]]
      finalEvents := []
      unordered := []
      instantiationOk := true }),
   .unknown),
  -- Positive: elaborated comma/assignment sequence with contracted calls
  (verdictOf (decideStatement u0
    { pieces := [[.call (some borrowP)], [.call (some borrowP), .writeObject 0 false]]
      unordered := []
      instantiationOk := true }),
   .safe),
  -- Positive: elaborated compound assignment with contracted call
  (verdictOf (decideStatement u0
    { pieces := [[.readObject 0 true, .call (some borrowP), .writeObject 0 false]]
      unordered := [(.readObject 0 true, .call (some borrowP))]
      instantiationOk := true }),
   .safe)
]

theorem conformance_vectors_hold :
    conformanceVectors.all (fun (actual, expected) => actual == expected) = true := by
  decide

end QCore.ElaboratorFootprintlessCalls

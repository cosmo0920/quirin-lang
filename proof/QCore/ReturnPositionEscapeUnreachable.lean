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
# Fail-closed return-position escape boundary (`RETURN-POSITION-ESCAPE-UNREACHABLE`)

Formalizes the fail-closed conformance boundary for card
**RETURN-POSITION-ESCAPE-UNREACHABLE** (`crates/qcore-c-gateway/src/legacy_c.rs`,
`neutral_position.rs`, `legacy_cfg_builder.rs`, `legacy_transfer.rs`):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **Return-position escape backstop and measured boundary**:
   When the strict `ExpressionRole::Returned` rule refuses a `return` expression
   but `ExpressionRole::Decides` admits it (a pointer-valued bounded F4 access
   chain rooted at a `!may_bind(base)` parameter), `legacy_c.rs` forces
   `returned_place := None`, compiling the node to `NoOp` rather than
   `EscapeIfOwned`.
   * Because every tracked place in `state.pointers` has a bound base
     (`QCore.ReturnPositionEscape.TrackedBasesAreBound`), an admitted chain is
     never bound in `state.pointers`, so `EscapeIfOwned` and `NoOp` agree on
     every reachable state today (`untracked_chain_backstop_agrees_with_escape_when_unbound`).
   * If a future widening ever bound a live tracked site to such a chain, the
     backstop (`NoOp`) keeps the live site undischarged (non-`safe`), whereas
     `EscapeIfOwned` would falsely discharge it (`backstop_prevents_false_escape_if_chain_were_bound`).
3. **Fail-closed return-position controls**:
   * Returning a released pointer (`alloc`, `release`, `return p`) diagnoses a
     custody conflict (`unsafe_`, never `safe`).
   * Returning a derived pointer binding (`alloc`, `derive`, `return d`) refuses
     custody transfer (`unknown`, never `safe`).
   * Returning an offset / interior pointer (`return p + 1` / `return &p->f`)
     while `p` holds a live allocation refuses (`unknown`, never `safe`).
   * Returning a second live allocation (`return b`) while leaking the first
     (`a`) diagnoses a leak (`unsafe_`, never `safe`).
   * Returning an unmodeled expression (e.g., an uncontracted call result) while
     holding a live allocation stays non-`safe`.
   * Returning an untracked F4 pointer chain while holding a live local
     allocation leaks the local allocation (`unsafe_`, never `safe`).
4. **Positive controls**:
   * Returning a live owned allocation directly (`alloc p`, `return p`) escapes
     cleanly and certifies `Verdict.safe`.
   * Releasing a first allocation and returning a second live allocation
     certifies `Verdict.safe`.
   * Returning an untracked F4 pointer chain with no live local obligations
     certifies `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_c.rs`
* `crates/qcore-c-gateway/src/neutral_position.rs`
* `crates/qcore-c-gateway/src/legacy_cfg_builder.rs`
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
* `crates/qcore-c-gateway/tests/return_position_escape_unreachable.rs`
-/

namespace QCore.ReturnPositionEscapeUnreachable

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value verdict: `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Rank in the §L21.2 verdict order. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Join of two verdicts: `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_safe_left (v : Verdict) : joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) : joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_eq_safe_iff {a b : Verdict} :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict, verdictRank]

theorem joinVerdict_ne_safe_left {a b : Verdict} (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).1

theorem joinVerdict_ne_safe_right {a b : Verdict} (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).2

/-! ## 2. Resource sites, pointer bindings, and return expressions -/

/-- Lifecycle status of an owned allocation site. -/
inductive ResourceStatus where
  | live
  | released
  | escaped
  deriving DecidableEq, Repr

/-- Whether a pointer binding denotes the allocation base or a derived/interior pointer. -/
inductive PointerDerivation where
  | identity
  | derived
  deriving DecidableEq, Repr

/-- Abstract pointer binding for a named place. -/
inductive Binding where
  | unbound
  | bound (site : Nat) (deriv : PointerDerivation)
  deriving DecidableEq, Repr

/-- Return-position forms modeled by the gateway. -/
inductive ReturnExpr where
  /-- Canonical place admitted by strict `ExpressionRole::Returned` (`EscapeIfOwned`). -/
  | directPlace (place : Nat)
  /-- Pointer-valued F4 chain admitted only by `ExpressionRole::Decides`:
      the backstop forces `returned_place := none` (`NoOp`). -/
  | untrackedChain (place : Nat)
  /-- Offset/cast return (`OffsetReturn`) naming a base place. -/
  | offsetReturn (base : Nat)
  /-- Unmodeled return expression (e.g. uncontracted call or `&p->field`). -/
  | unmodeledReturn
  /-- Null or scalar constant return (`NoOp`). -/
  | nullReturn
  deriving DecidableEq, Repr

/-- Abstract state for return-position escape verification. -/
structure EscapeState where
  nextSite : Nat
  resources : List (Nat × ResourceStatus)
  pointers : List (Nat × Binding)
  status : Verdict
  deriving DecidableEq, Repr

/-- Initial empty state. -/
def initState : EscapeState :=
  { nextSite := 0, resources := [], pointers := [], status := .safe }

/-- Look up a resource site's status. -/
def lookupResource (rs : List (Nat × ResourceStatus)) (site : Nat) : Option ResourceStatus :=
  match rs with
  | [] => none
  | (s, st) :: rest => if s = site then some st else lookupResource rest site

/-- Update a resource site's status (or insert it if absent). -/
def setResource (rs : List (Nat × ResourceStatus)) (site : Nat) (st : ResourceStatus) :
    List (Nat × ResourceStatus) :=
  match rs with
  | [] => [(site, st)]
  | (s, old) :: rest =>
    if s = site then (s, st) :: rest else (s, old) :: setResource rest site st

/-- Look up a place's pointer binding. -/
def lookupPointer (ps : List (Nat × Binding)) (place : Nat) : Binding :=
  match ps with
  | [] => .unbound
  | (p, b) :: rest => if p = place then b else lookupPointer rest place

/-- Set a place's pointer binding. -/
def setPointer (ps : List (Nat × Binding)) (place : Nat) (b : Binding) :
    List (Nat × Binding) :=
  match ps with
  | [] => [(place, b)]
  | (p, old) :: rest =>
    if p = place then (p, b) :: rest else (p, old) :: setPointer rest place b

/-- Whether any tracked resource site is still `live`. -/
def hasLiveSite (rs : List (Nat × ResourceStatus)) : Bool :=
  rs.any (fun entry => entry.2 == .live)

/-! ## 3. Transfer semantics -/

/-- Execute `EscapeIfOwned` on `place`, mirroring `legacy_transfer.rs`. -/
def escapeIfOwnedStep (st : EscapeState) (place : Nat) : EscapeState :=
  match lookupPointer st.pointers place with
  | .unbound => st
  | .bound _ .derived =>
    { st with status := joinVerdict st.status .unknown }
  | .bound site .identity =>
    match lookupResource st.resources site with
    | some .live =>
      { st with resources := setResource st.resources site .escaped }
    | some .released =>
      { st with status := joinVerdict st.status .unsafe_ }
    | some .escaped =>
      { st with status := joinVerdict st.status .unsafe_ }
    | none =>
      { st with status := joinVerdict st.status .unknown }

/-- Execute `OffsetReturn` on `base`, mirroring `offset_return_instruction`. -/
def offsetReturnStep (st : EscapeState) (base : Nat) : EscapeState :=
  match lookupPointer st.pointers base with
  | .bound site _ =>
    match lookupResource st.resources site with
    | some .live => { st with status := joinVerdict st.status .unknown }
    | _ => st
  | .unbound => st

/-- Statements in the return-position conformance model. -/
inductive Step where
  | alloc (place : Nat)
  | release (place : Nat)
  | derive (dst : Nat) (src : Nat)
  | ret (expr : ReturnExpr)
  deriving DecidableEq, Repr

/-- Single-step abstract transfer function. -/
def step (st : EscapeState) (op : Step) : EscapeState :=
  match op with
  | .alloc place =>
    let site := st.nextSite
    { st with
      nextSite := site + 1
      resources := setResource st.resources site .live
      pointers := setPointer st.pointers place (.bound site .identity) }
  | .release place =>
    match lookupPointer st.pointers place with
    | .unbound => st
    | .bound _ .derived =>
      { st with status := joinVerdict st.status .unknown }
    | .bound site .identity =>
      match lookupResource st.resources site with
      | some .live =>
        { st with resources := setResource st.resources site .released }
      | some .released =>
        { st with status := joinVerdict st.status .unsafe_ }
      | some .escaped =>
        { st with status := joinVerdict st.status .unsafe_ }
      | none =>
        { st with status := joinVerdict st.status .unknown }
  | .derive dst src =>
    match lookupPointer st.pointers src with
    | .unbound =>
      { st with pointers := setPointer st.pointers dst .unbound }
    | .bound site _ =>
      { st with pointers := setPointer st.pointers dst (.bound site .derived) }
  | .ret expr =>
    match expr with
    | .directPlace place => escapeIfOwnedStep st place
    | .untrackedChain _ => st
    | .offsetReturn base => offsetReturnStep st base
    | .unmodeledReturn => { st with status := joinVerdict st.status .unknown }
    | .nullReturn => st

/-- Execute a sequence of steps. -/
def runSteps (st : EscapeState) (ops : List Step) : EscapeState :=
  ops.foldl step st

/-- Exit finalization (`report_leaks`): any remaining `live` site diagnoses `unsafe_`. -/
def finalize (st : EscapeState) : Verdict :=
  if hasLiveSite st.resources then joinVerdict st.status .unsafe_ else st.status

/-! ## 4. Monotonicity and fail-closed invariants -/

theorem escapeIfOwnedStep_preserves_non_safe (st : EscapeState) (place : Nat)
    (h : st.status ≠ .safe) : (escapeIfOwnedStep st place).status ≠ .safe := by
  unfold escapeIfOwnedStep
  cases lookupPointer st.pointers place with
  | unbound => exact h
  | bound site deriv =>
    cases deriv with
    | derived => exact joinVerdict_ne_safe_left h
    | identity =>
      dsimp only
      cases lookupResource st.resources site with
      | none => exact joinVerdict_ne_safe_left h
      | some r =>
        cases r with
        | live => exact h
        | released => exact joinVerdict_ne_safe_left h
        | escaped => exact joinVerdict_ne_safe_left h

theorem offsetReturnStep_preserves_non_safe (st : EscapeState) (base : Nat)
    (h : st.status ≠ .safe) : (offsetReturnStep st base).status ≠ .safe := by
  unfold offsetReturnStep
  cases lookupPointer st.pointers base with
  | unbound => exact h
  | bound site _ =>
    dsimp only
    cases lookupResource st.resources site with
    | none => exact h
    | some r =>
      cases r with
      | live => exact joinVerdict_ne_safe_left h
      | released => exact h
      | escaped => exact h

theorem step_preserves_non_safe (st : EscapeState) (op : Step)
    (h : st.status ≠ .safe) : (step st op).status ≠ .safe := by
  cases op with
  | alloc place => exact h
  | release place =>
    unfold step
    dsimp only
    cases lookupPointer st.pointers place with
    | unbound => exact h
    | bound site deriv =>
      cases deriv with
      | derived => exact joinVerdict_ne_safe_left h
      | identity =>
        dsimp only
        cases lookupResource st.resources site with
        | none => exact joinVerdict_ne_safe_left h
        | some r =>
          cases r with
          | live => exact h
          | released => exact joinVerdict_ne_safe_left h
          | escaped => exact joinVerdict_ne_safe_left h
  | derive dst src =>
    unfold step
    dsimp only
    cases lookupPointer st.pointers src <;> exact h
  | ret expr =>
    cases expr with
    | directPlace place => exact escapeIfOwnedStep_preserves_non_safe st place h
    | untrackedChain _ => exact h
    | offsetReturn base => exact offsetReturnStep_preserves_non_safe st base h
    | unmodeledReturn => exact joinVerdict_ne_safe_left h
    | nullReturn => exact h

theorem runSteps_preserves_non_safe (st : EscapeState) (ops : List Step)
    (h : st.status ≠ .safe) : (runSteps st ops).status ≠ .safe := by
  induction ops generalizing st with
  | nil => exact h
  | cons op rest ih =>
    exact ih (step st op) (step_preserves_non_safe st op h)

theorem finalize_ne_safe_of_status (st : EscapeState)
    (h : st.status ≠ .safe) : finalize st ≠ .safe := by
  unfold finalize
  cases hasLiveSite st.resources with
  | false => exact h
  | true => exact joinVerdict_ne_safe_left h

theorem finalize_ne_safe_of_live_site (st : EscapeState)
    (h : hasLiveSite st.resources = true) : finalize st ≠ .safe := by
  unfold finalize
  rw [h]
  exact joinVerdict_ne_safe_right (by decide)

/-! ## 5. Measured boundary (`RETURN-POSITION-ESCAPE-UNREACHABLE`) -/

/-- When a chain place is unbound in `state.pointers` (the invariant guaranteed
    by `QCore.ReturnPositionEscape.TrackedBasesAreBound` and `!baseBound`),
    the backstop (`NoOp`) and the mutated `EscapeIfOwned` produce identical
    states and identical verdicts. -/
theorem untracked_chain_backstop_agrees_with_escape_when_unbound
    (st : EscapeState) (place : Nat)
    (hunbound : lookupPointer st.pointers place = .unbound) :
    step st (.ret (.untrackedChain place)) = escapeIfOwnedStep st place := by
  simp [step, escapeIfOwnedStep, hunbound]

/-- Why the backstop is kept rather than simplified away: if a future widening
    ever bound a live tracked site to a chain place, the backstop (`NoOp`)
    leaves the live obligation undischarged (`finalize ≠ .safe`), whereas
    `EscapeIfOwned` would discharge it to `Verdict.safe`. -/
theorem backstop_prevents_false_escape_if_chain_were_bound :
    ∃ (st : EscapeState) (place : Nat),
      finalize (step st (.ret (.untrackedChain place))) ≠ .safe ∧
      finalize (escapeIfOwnedStep st place) = .safe := by
  refine ⟨step initState (.alloc 0), 0, ?_, ?_⟩ <;> decide

/-- Abstract chain-base invariant (`TrackedBasesAreBound`): every place bound in
    `st.pointers` has a bound root (`baseBound place = true`), while F4 chain
    admission requires `baseBound place = false`. Hence any admitted F4 chain
    is unbound in `st.pointers` and `NoOp` agrees with `EscapeIfOwned`. -/
def TrackedBasesAreBound (st : EscapeState) (baseBound : Nat → Bool) : Prop :=
  ∀ place, lookupPointer st.pointers place ≠ .unbound → baseBound place = true

theorem admitted_chain_escape_is_noop_under_base_invariant
    (st : EscapeState) (baseBound : Nat → Bool)
    (inv : TrackedBasesAreBound st baseBound)
    (place : Nat) (hunboundBase : baseBound place = false) :
    step st (.ret (.untrackedChain place)) = escapeIfOwnedStep st place := by
  have hunbound : lookupPointer st.pointers place = .unbound := by
    cases h : lookupPointer st.pointers place with
    | unbound => rfl
    | bound site deriv =>
      have hne : lookupPointer st.pointers place ≠ .unbound := by simp [h]
      have hb : baseBound place = true := inv place hne
      rw [hunboundBase] at hb
      exact absurd hb (by decide)
  exact untracked_chain_backstop_agrees_with_escape_when_unbound st place hunbound

/-! ## 6. Fail-closed negative controls -/

/-- Negative control 1: returning a released pointer (`alloc 0`, `release 0`,
    `return 0`) diagnoses a custody conflict (`unsafe_`, never `safe`). -/
theorem returning_released_pointer_never_safe :
    finalize (runSteps initState [.alloc 0, .release 0, .ret (.directPlace 0)]) ≠ .safe := by
  decide

/-- Negative control 2: returning a derived pointer (`alloc 0`, `derive 1 0`,
    `return 1`) refuses derived custody transfer and stays non-`safe`. -/
theorem returning_derived_pointer_never_safe :
    finalize (runSteps initState [.alloc 0, .derive 1 0, .ret (.directPlace 1)]) ≠ .safe := by
  decide

/-- Negative control 3: returning an offset/interior pointer (`return p + 1`)
    while `p` holds a live allocation refuses (`OffsetReturn`) and stays non-`safe`. -/
theorem returning_offset_pointer_never_safe :
    finalize (runSteps initState [.alloc 0, .ret (.offsetReturn 0)]) ≠ .safe := by
  decide

/-- Negative control 4: returning a second live allocation (`b`) while leaking
    the first (`a`) diagnoses a leak (`unsafe_`, never `safe`). -/
theorem returning_second_live_while_leaking_first_never_safe :
    finalize (runSteps initState [.alloc 0, .alloc 1, .ret (.directPlace 1)]) ≠ .safe := by
  decide

/-- Negative control 5: returning an unmodeled expression (e.g. an uncontracted
    call result) while holding a live allocation stays non-`safe`. -/
theorem returning_unmodeled_expr_while_holding_live_never_safe :
    finalize (runSteps initState [.alloc 0, .ret .unmodeledReturn]) ≠ .safe := by
  decide

/-- Negative control 6: returning an untracked F4 pointer chain while holding
    a live local allocation leaks the local allocation (never `safe`). -/
theorem returning_untracked_chain_while_holding_live_never_safe :
    finalize (runSteps initState [.alloc 0, .ret (.untrackedChain 99)]) ≠ .safe := by
  decide

/-! ## 7. Positive controls -/

/-- Positive control 1: returning a live owned allocation directly escapes
    cleanly and certifies `Verdict.safe`. -/
theorem direct_live_owned_return_certifies_safe :
    finalize (runSteps initState [.alloc 0, .ret (.directPlace 0)]) = .safe := by
  decide

/-- Positive control 2: releasing the first allocation and returning the second
    live allocation certifies `Verdict.safe`. -/
theorem release_first_and_return_second_certifies_safe :
    finalize (runSteps initState [.alloc 0, .alloc 1, .release 0, .ret (.directPlace 1)]) = .safe := by
  decide

/-- Positive control 3: returning an untracked F4 pointer chain with no live
    local obligations certifies `Verdict.safe`. -/
theorem untracked_chain_return_with_no_live_alloc_certifies_safe :
    finalize (runSteps initState [.ret (.untrackedChain 99)]) = .safe := by
  decide

end QCore.ReturnPositionEscapeUnreachable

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

import QCore.DeclaredAbiAgreement

/-!
# Declared-contract / derived-summary custody **mode** agreement

Card **LOADER-ABI-MODES**, the named continuation of card LOADER-ABI, which
compared the *types* a declaration writes against the C declaration in the
analysed unit and recorded its own limit:

> this card compares **types**. It does not compare a declared *mode* against
> anything the source says.

A type-faithful declaration may still say `resource_borrowed(p)` for a body that
frees `p`, `resource_released(p)` for a body that never releases it, or
`resource_return_none()` for a body that hands back a fresh acquisition. Each is
admitted by the type gate and each buys a **caller** a `Safe` verdict the body
contradicts.

This is the model of the comparison
(`crates/qcore-c-gateway/src/legacy_declared_modes.rs`) and of what a
contradiction does.

## What is proved

* **Only contradictions refuse.** A name this unit does not define, and a body
  that yields no validated summary, are compared against nothing and their
  declarations apply exactly as before. Absence of evidence is not evidence —
  requiring validation before applying a contract would withdraw the whole
  declared-trust architecture, and this decision does not.
* **A faithful declaration is never withdrawn**, for *any* contract: the
  relation is reflexive-free, so the gate cannot refuse what it agrees with.
* **Every contradiction class refuses, and each is reachable**, so no branch is
  vacuous, and the parameter and result classes are not one another in disguise.
* **A refinement inside one duty is not a contradiction**, in either direction:
  nullability, a `Stored`/`Removed` owner index and a `Reallocated` replaced
  parameter change what the caller must additionally prove, never which side
  holds the resource after the call. This is where the decision deliberately
  stops.
* **Withdrawal is monotone in the refusing direction**, and *growing* the
  withdrawn set only ever removes applied contracts — which is what makes the
  implementation's fixed point sound in the direction that matters.
* **The relation is symmetric on duties**: a contradiction is a statement about
  a pair, not about which side is called "declared", so it cannot be
  accidentally one-sided.
* **The whole finite duty domain is decided**, and reduced to one checksum the
  Rust test computes independently.
* **The narrowed comparison (card FQ-56, `LOADER-ABI-MODES-REFINEMENT-ORDERING`)**:
  a declared `derived` result over an ordinary `absent` summary is compared
  against the validated derived-result route's result, and only there. It
  never admits a duty contradiction or a parameter refinement, differs from
  the plain decision on that one arm only, and admits only when the route's
  result equals the declaration up to nullability.

## What this is not

It is a model of a **decision**. That the derived summary really describes the
body, and that a validated W4 summary is sound under the environment's other
declared premises, are premises supplied from outside — the same trust boundary
every W4 summary already sits behind (`LOADER-ABI-MODES-RELATIVE`). A withdrawn
declaration says nothing about the C body either: it says this analysis will not
apply that declaration here.
-/

namespace QCore.DeclaredModeAgreement

/-- The resource-contract v1 parameter vocabulary. `nullable` and the owner
index are carried, because the point of the refinement theorems is that they are
*present* and still do not contradict. -/
inductive ParameterMode where
  | borrowed
  | owned (nullable : Bool)
  | consumed (nullable : Bool)
  | released (nullable : Bool)
  | out (nullable : Bool)
  | stored (owner : Nat) (nullable : Bool)
  | removed (owner : Nat) (nullable : Bool)
  deriving DecidableEq, BEq, Repr

/-- The result vocabulary. Card FQ-56 adds the `Removed` and `Derived` results
the production vocabulary carries, because the refinement arm compares the
fields they carry beside nullability. `extent` indexes the closed
`DerivedExtent` vocabulary (`Exact`, `Interior`, `Borrowed`). -/
inductive ResultMode where
  | absent
  | owned (nullable : Bool)
  | reallocated (parameter : Nat) (nullable : Bool)
  | removed (parameter : Nat) (nullable : Bool)
  | derived (parameter : Nat) (extent : Nat) (nullable : Bool) (constDropped : Bool)
  deriving DecidableEq, BEq, Repr

/-- A resource function contract: the modes, and nothing else. -/
structure Contract where
  parameters : List ParameterMode
  result : ResultMode
  deriving DecidableEq, Repr

/-- What a parameter mode promises the **caller** about custody.

This is the abstraction the comparison is taken in, chosen so that a difference
is a difference the caller can be wrong about. -/
inductive ParameterDuty where
  /-- The caller still holds the resource after the call. -/
  | retained
  /-- The caller's direct duty ends at the call. -/
  | transferred
  /-- The callee writes fresh custody into the pointed-to slot. -/
  | delivered
  /-- The callee detaches the resource and hands direct custody back. -/
  | restored
  deriving DecidableEq, BEq, Repr

/-- What a result mode promises the caller. -/
inductive ResultDuty where
  | absent
  | produced
  deriving DecidableEq, BEq, Repr

def parameterDuty : ParameterMode → ParameterDuty
  | .borrowed | .owned _ => .retained
  | .released _ | .consumed _ | .stored _ _ => .transferred
  | .out _ => .delivered
  | .removed _ _ => .restored

def resultDuty : ResultMode → ResultDuty
  | .absent | .derived _ _ _ _ => .absent
  | .owned _ | .reallocated _ _ | .removed _ _ => .produced

/-- Why one declared contract's application is withdrawn for one unit. The
vocabulary is closed. -/
inductive Refusal where
  | parameterCustody
  | resultCustody
  /-- Card FQ-56: a difference inside one duty other than nullability. -/
  | refinement
  deriving DecidableEq, BEq, Repr

def allRefusals : List Refusal := [.parameterCustody, .resultCustody, .refinement]

/-- Whether any position of two equal-length mode vectors carries differing
duties. -/
def parametersContradict : List ParameterMode → List ParameterMode → Bool
  | [], [] => false
  | a :: as, b :: bs =>
      if parameterDuty a = parameterDuty b then parametersContradict as bs else true
  | _, _ => false

/-- The parameter axis.

A length difference decides **nothing** here: that is a statement about the
signature, which is card LOADER-ABI's gate, and for a function this unit defines
it is already decided there — a definition is a declaration. -/
def parameterAxis (declared derived : Contract) : Bool :=
  decide (declared.parameters.length = derived.parameters.length)
    && parametersContradict declared.parameters derived.parameters

/-- The result axis. -/
def resultAxis (declared derived : Contract) : Bool :=
  !decide (resultDuty declared.result = resultDuty derived.result)

/-- The whole relation, in the implementation's order: the parameter refusal is
reported in preference to the result one, so the key is a function of the pair
rather than of iteration order. -/
def contradiction (declared derived : Contract) : Option Refusal :=
  if parameterAxis declared derived then some .parameterCustody
  else if resultAxis declared derived then some .resultCustody
  else none

/-! ### The refinement arm (card FQ-56, `LOADER-ABI-MODES-CORPUS-PROPERTY`)

`contradiction` is the duty inequality, and a difference inside one duty does
not reach it. Constraint 8 left every such difference un-withdrawn, which was
sound only because every derivable comparison in the pinned corpus measured a
**nullability** refinement. The gate now decides that property instead of
assuming it: `decision` withdraws on a duty contradiction first, else on any
difference that survives erasing nullability. -/

/-- A parameter mode with its nullability erased. -/
def eraseParameter : ParameterMode → ParameterMode
  | .borrowed => .borrowed
  | .owned _ => .owned false
  | .consumed _ => .consumed false
  | .released _ => .released false
  | .out _ => .out false
  | .stored o _ => .stored o false
  | .removed o _ => .removed o false

/-- A result mode with its nullability erased; every other field is kept. -/
def eraseResult : ResultMode → ResultMode
  | .absent => .absent
  | .owned _ => .owned false
  | .reallocated p _ => .reallocated p false
  | .removed p _ => .removed p false
  | .derived p e _ c => .derived p e false c

/-- Whether two contracts differ in something other than nullability. Like the
duty relation, the parameter half decides nothing across an arity difference;
the result half is always decided. -/
def refinementAxis (declared derived : Contract) : Bool :=
  (decide (declared.parameters.length = derived.parameters.length)
    && !decide (declared.parameters.map eraseParameter = derived.parameters.map eraseParameter))
  || !decide (eraseResult declared.result = eraseResult derived.result)

/-- The mode gate's whole decision: a duty contradiction, reported in
preference, else a refinement other than nullability, else nothing. This is
`mode_withdrawal` in `crates/qcore-c-gateway/src/legacy_declared_modes.rs`. -/
def decision (declared derived : Contract) : Option Refusal :=
  match contradiction declared derived with
  | some r => some r
  | none => if refinementAxis declared derived then some .refinement else none

/-! ### The compared summary (card FQ-56 narrowed, `LOADER-ABI-MODES-REFINEMENT-ORDERING`)

The ordinary W4 routes publish an `absent` result for a body that returns a
member read of a borrowed formal (`return ins->alias;`): the read carries no
custody. Rule 36's `derived` refinement of that neutral result is suppressed
for a declared function (card R135-3, so a declared `absent` result is never
overridden), so comparing a declared `derived` result against the ordinary
summary measures the suppression rather than the body.

`alternative` is the validated derived-result route's result for the same body
(W43 / rule 119: every non-NULL exit traces to one borrowed formal; it refuses
a tracked allocation and never publishes `owned`), or `none` when that route
publishes nothing, the body is no candidate, its custody vector differs from
the ordinary summary's, or the name's record may have read its own declaration
back (U7). It is consulted **only** for a declared `derived` result over an
ordinary `absent` one, and only a `derived` alternative replaces the result.
That the alternative describes the body is the same premise every W4 summary
sits behind; this model is the decision over it. -/

/-- The summary the gate compares a declaration against: the ordinary one,
with an `absent` result replaced by the route's `derived` result exactly when
the declaration's own result is `derived`. -/
def compared (declared derived : Contract) (alternative : Option ResultMode) : Contract :=
  match declared.result, derived.result, alternative with
  | .derived _ _ _ _, .absent, some (.derived p e n c) =>
      { parameters := derived.parameters, result := .derived p e n c }
  | _, _, _ => derived

/-- A function name. Names are opaque, so they are modelled as indices. -/
abbrev Name := Nat

/-- One translation unit's view: the declared contracts, and the validated W4
summary derived from each function's own body here.

`derived n = none` covers both structurally uncheckable cases at once — the
unit does not define `n`, or it does and the body yields no validated summary —
because the decision is the same for both, and it is "compare nothing". -/
structure Environment where
  contracts : Name → Option Contract
  derived : Name → Option Contract
  /-- Card FQ-56 narrowed: the validated derived-result route's result for the
  body, where it publishes one (see `compared`). Defaults to none. -/
  alternative : Name → Option ResultMode := fun _ => none

/-- Why `n`'s declaration is withdrawn in this unit, if it is. -/
def withdrawal (e : Environment) (n : Name) : Option Refusal :=
  match e.contracts n, e.derived n with
  | some declared, some derived => decision declared (compared declared derived (e.alternative n))
  | _, _ => none

/-- The contract actually applied at this unit's call sites.

`carried` is the accumulated withdrawn set the implementation's fixed point
grows: a name in it stays withdrawn even when a later round can no longer derive
the summary that convicted it. -/
def applied (e : Environment) (carried : Name → Bool) (n : Name) : Option Contract :=
  if carried n || (withdrawal e n).isSome then none else e.contracts n

/-- The empty carried set: one round's decision on its own. -/
def noCarry : Name → Bool := fun _ => false

/-! ### Only contradictions refuse -/

/-- A name with no derived summary — undefined here, or defined with a body the
projection cannot summarise — is compared against nothing, and its declaration
applies exactly as it did before this card.

This is the half that keeps the declared-trust architecture. -/
theorem absence_of_evidence_applies_the_declaration {e : Environment} {n : Name}
    (h : e.derived n = none) : applied e noCarry n = e.contracts n := by
  unfold applied withdrawal noCarry
  cases e.contracts n <;> simp [h]

/-- Likewise for a name this environment declares nothing for: there is nothing
to apply and nothing to withdraw. -/
theorem an_undeclared_callee_is_never_applied {e : Environment} {c : Name → Bool} {n : Name}
    (h : e.contracts n = none) : applied e c n = none := by
  unfold applied withdrawal
  simp [h]

/-- **A faithful declaration is never withdrawn.** The relation is irreflexive
in the sense that matters: a derived summary equal to the declaration
contradicts nothing, for every contract without exception. -/
theorem parametersContradict_self (xs : List ParameterMode) :
    parametersContradict xs xs = false := by
  induction xs with
  | nil => rfl
  | cons a as ih => simp [parametersContradict, ih]

theorem equality_never_contradicts (k : Contract) : contradiction k k = none := by
  unfold contradiction parameterAxis resultAxis
  simp [parametersContradict_self]

/-- The gate's whole decision never withdraws a faithful declaration either. -/
theorem equality_never_withdraws (k : Contract) : decision k k = none := by
  unfold decision
  rw [equality_never_contradicts]
  simp [refinementAxis]

/-- Card FQ-56 narrowed: a summary equal to the declaration is compared as it
is, whatever the alternative. -/
theorem compared_self (k : Contract) (a : Option ResultMode) : compared k k a = k := by
  rcases k with ⟨ps, r⟩
  cases r <;> rcases a with _ | x <;> (try cases x) <;> simp [compared]

theorem an_agreeing_summary_applies_the_declaration {e : Environment} {n : Name} {k : Contract}
    (hc : e.contracts n = some k) (hd : e.derived n = some k) :
    applied e noCarry n = some k := by
  unfold applied withdrawal noCarry
  simp [hc, hd, compared_self, equality_never_withdraws]

/-- **The gate refuses at least what the duty relation refuses**, with the same
key: the refinement arm only ever adds refusals. -/
theorem decision_of_contradiction {a b : Contract} {r : Refusal}
    (h : contradiction a b = some r) : decision a b = some r := by
  unfold decision
  rw [h]

/-- Card FQ-56 narrowed: the compared summary keeps the ordinary summary's
parameters. -/
theorem compared_parameters (d s : Contract) (a : Option ResultMode) :
    (compared d s a).parameters = s.parameters := by
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  cases dr <;> cases sr <;> rcases a with _ | x <;> (try cases x) <;> simp [compared]

/-- …and its result duty: `absent` and `derived` are both `absent`. -/
theorem resultDuty_compared (d s : Contract) (a : Option ResultMode) :
    resultDuty (compared d s a).result = resultDuty s.result := by
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  cases dr <;> cases sr <;> rcases a with _ | x <;> (try cases x) <;> simp [compared, resultDuty]

/-- So the duty relation reads the compared summary exactly as the ordinary
one: the narrowing cannot admit anything the duty relation refuses. -/
theorem contradiction_compared (d s : Contract) (a : Option ResultMode) :
    contradiction d (compared d s a) = contradiction d s := by
  unfold contradiction parameterAxis resultAxis
  rw [compared_parameters, resultDuty_compared]

theorem decision_compared_of_contradiction {d s : Contract} {a : Option ResultMode} {r : Refusal}
    (h : contradiction d s = some r) : decision d (compared d s a) = some r :=
  decision_of_contradiction (by rw [contradiction_compared]; exact h)

/-! ### A contradiction withdraws -/

theorem a_contradiction_withdraws {e : Environment} {c : Name → Bool} {n : Name} {r : Refusal}
    (h : withdrawal e n = some r) : applied e c n = none := by
  unfold applied
  simp [h]

theorem a_compared_contradiction_withdraws {e : Environment} {c : Name → Bool} {n : Name}
    {declared derived : Contract} {r : Refusal}
    (hc : e.contracts n = some declared) (hd : e.derived n = some derived)
    (hr : contradiction declared derived = some r) : applied e c n = none := by
  refine a_contradiction_withdraws (r := r) ?_
  unfold withdrawal
  simp [hc, hd, decision_compared_of_contradiction hr]

/-! ### The three reproduced classes, decided -/

/-- Class 1: a declared `Borrowed` the body releases. -/
theorem a_borrowed_parameter_the_body_releases_contradicts :
    contradiction ⟨[.borrowed], .absent⟩ ⟨[.released false], .absent⟩
      = some .parameterCustody := by decide

/-- Class 2: a declared `Released` the body never performs. -/
theorem a_released_parameter_the_body_retains_contradicts :
    contradiction ⟨[.released true], .absent⟩ ⟨[.borrowed], .absent⟩
      = some .parameterCustody := by decide

/-- Class 3: a declared absent result the body produces. -/
theorem an_absent_result_the_body_produces_contradicts :
    contradiction ⟨[], .absent⟩ ⟨[], .owned true⟩ = some .resultCustody := by decide

/-- The `Out` and `Removed` duties are decided too, and are not the other
classes in disguise: each contradicts `retained` in both directions. -/
theorem a_delivered_slot_the_body_never_writes_contradicts :
    contradiction ⟨[.out false], .absent⟩ ⟨[.borrowed], .absent⟩
      = some .parameterCustody := by decide

theorem a_restored_child_the_body_never_detaches_contradicts :
    contradiction ⟨[.removed 0 false], .absent⟩ ⟨[.owned false], .absent⟩
      = some .parameterCustody := by decide

/-- **The general statement behind the table.** For a one-parameter contract,
the parameter axis refuses *exactly* when the two duties differ — not merely on
the sampled representatives. The relation is therefore the duty inequality, and
nothing else. -/
theorem a_single_parameter_contradicts_exactly_when_its_duty_differs
    (a b : ParameterMode) (r : ResultMode) :
    contradiction ⟨[a], r⟩ ⟨[b], r⟩
      = (if parameterDuty a = parameterDuty b then none else some .parameterCustody) := by
  by_cases h : parameterDuty a = parameterDuty b
  · simp [contradiction, parameterAxis, resultAxis, parametersContradict, h]
  · simp [contradiction, parameterAxis, parametersContradict, h]

/-- Likewise on the result axis, with the parameters held equal. -/
theorem a_result_contradicts_exactly_when_its_duty_differs (a b : ResultMode) :
    contradiction ⟨[], a⟩ ⟨[], b⟩
      = (if resultDuty a = resultDuty b then none else some .resultCustody) := by
  by_cases h : resultDuty a = resultDuty b
  · simp [contradiction, parameterAxis, resultAxis, parametersContradict, h]
  · simp [contradiction, parameterAxis, resultAxis, parametersContradict, h]

/-- When both axes contradict, the key is the parameter one: the refusal is a
function of the pair, not of iteration order. -/
theorem the_parameter_refusal_takes_precedence :
    contradiction ⟨[.borrowed], .absent⟩ ⟨[.released false], .owned false⟩
      = some .parameterCustody := by decide

/-- The vocabulary is closed and duplicate-free. -/
theorem the_refusal_vocabulary_has_three_members : allRefusals.length = 3 := by decide

theorem the_refusal_vocabulary_has_no_duplicates : allRefusals.Nodup := by decide

theorem every_refusal_is_in_the_vocabulary (r : Refusal) : r ∈ allRefusals := by
  cases r <;> simp [allRefusals]

/-- Non-vacuity of the whole vocabulary: every refusal is produced by a decided
witness, so no class is unreachable. -/
theorem every_refusal_is_reachable :
    allRefusals.all (fun r =>
      (decision ⟨[.borrowed], .absent⟩ ⟨[.released false], .absent⟩ == some r)
      || (decision ⟨[], .absent⟩ ⟨[], .owned true⟩ == some r)
      || (decision ⟨[.stored 0 false], .absent⟩ ⟨[.stored 1 false], .absent⟩ == some r))
      = true := by decide

/-! ### A refinement inside one duty is not a contradiction -/

/-- Nullability never contradicts, in either direction. -/
theorem nullability_is_not_a_contradiction (a b : Bool) :
    contradiction ⟨[.released a], .absent⟩ ⟨[.released b], .absent⟩ = none := by
  cases a <;> cases b <;> decide

/-- An owner index never contradicts. -/
theorem an_owner_index_is_not_a_contradiction (i j : Nat) (a b : Bool) :
    contradiction ⟨[.stored i a], .absent⟩ ⟨[.stored j b], .absent⟩ = none := by
  unfold contradiction parameterAxis resultAxis
  simp [parametersContradict, parameterDuty, resultDuty]

/-- A `Reallocated` result and an `Owned` one both produce custody, so they
never contradict each other — while either contradicts `absent`. -/
theorem reallocation_and_ownership_do_not_contradict (i : Nat) (a b : Bool) :
    contradiction ⟨[], .owned a⟩ ⟨[], .reallocated i b⟩ = none := by
  unfold contradiction parameterAxis resultAxis
  simp [parametersContradict, resultDuty]

/-! ### Monotonicity, in both senses the implementation needs -/

/-- Withdrawal only removes: an applied contract is the declared one, never a
derived one and never a widened one. -/
theorem an_applied_contract_is_the_declared_one {e : Environment} {c : Name → Bool} {n : Name}
    {k : Contract} (h : applied e c n = some k) : e.contracts n = some k := by
  unfold applied at h
  split at h
  · exact absurd h (by simp)
  · exact h

/-- **The derived summary is never installed.** Whatever is applied came from
the declaration, so a summary weaker than the declaration it convicts — one
that dropped a non-null precondition, say — can never replace it. This is the
sentence that makes "refusal only, never repair" a fact rather than an
intention. -/
theorem a_derived_summary_is_never_applied {e : Environment} {c : Name → Bool} {n : Name}
    {k : Contract} (hc : e.contracts n = none) : applied e c n ≠ some k := by
  simp [an_undeclared_callee_is_never_applied (c := c) hc]

/-- **Growing the carried set only removes.** This is what makes the fixed point
sound in the direction that matters: a later round can acquit a name only by
losing the evidence that convicted it, and the accumulated set keeps it
withdrawn. -/
theorem growing_the_carried_set_only_removes {e : Environment} {c d : Name → Bool} {n : Name}
    (h : ∀ m, c m = true → d m = true) (hd : applied e d n ≠ none) :
    applied e c n = applied e d n := by
  have hdn : d n = false := by
    cases hx : d n with
    | false => rfl
    | true => exact absurd (by unfold applied; simp [hx]) hd
  have hcn : c n = false := by
    cases hx : c n with
    | false => rfl
    | true => simp [h n hx] at hdn
  unfold applied
  simp [hcn, hdn]

/-- Withdrawal only removes: whatever this unit applies, the environment
declared. There is no name the gate can add. -/
theorem withdrawal_only_removes {e : Environment} {c : Name → Bool} {n : Name}
    (h : applied e c n ≠ none) : e.contracts n ≠ none := by
  intro hc
  exact h (an_undeclared_callee_is_never_applied (c := c) hc)

/-- A name in the carried set is withdrawn whatever a later round decides. -/
theorem a_carried_name_stays_withdrawn {e : Environment} {c : Name → Bool} {n : Name}
    (h : c n = true) : applied e c n = none := by
  unfold applied
  simp [h]

/-! ### The relation is about a pair, not about a side -/

/-- The parameter half is symmetric at equal lengths. -/
theorem parametersContradict_symm :
    ∀ (xs ys : List ParameterMode), xs.length = ys.length →
      parametersContradict xs ys = parametersContradict ys xs := by
  intro xs
  induction xs with
  | nil => intro ys _; cases ys <;> rfl
  | cons x xs ih =>
      intro ys hlen
      cases ys with
      | nil => simp at hlen
      | cons y ys =>
          simp only [List.length_cons, Nat.add_right_cancel_iff] at hlen
          by_cases h : parameterDuty x = parameterDuty y
          · -- Only `h` is handed to `simp`: giving it `h.symm` as well would let
            -- it rewrite the duties back and forth without terminating.
            simp [parametersContradict, h, ih ys hlen]
          · have h' : ¬ (parameterDuty y = parameterDuty x) := fun hs => h hs.symm
            simp [parametersContradict, h, h']

theorem parameterAxis_symm (a b : Contract) : parameterAxis a b = parameterAxis b a := by
  unfold parameterAxis
  by_cases h : a.parameters.length = b.parameters.length
  · rw [parametersContradict_symm a.parameters b.parameters h, decide_eq_true h,
      decide_eq_true h.symm]
  · rw [decide_eq_false h, decide_eq_false (fun hs => h (Eq.symm hs))]
    simp

theorem resultAxis_symm (a b : Contract) : resultAxis a b = resultAxis b a := by
  unfold resultAxis
  by_cases h : resultDuty a.result = resultDuty b.result
  · rw [decide_eq_true h, decide_eq_true h.symm]
  · rw [decide_eq_false h, decide_eq_false (fun hs => h (Eq.symm hs))]

/-- A contradiction is symmetric: swapping declared and derived changes nothing
about *whether* the pair contradicts. The relation therefore cannot be
accidentally one-sided, admitting an unfaithful declaration in one direction. -/
theorem the_relation_is_symmetric (a b : Contract) :
    (contradiction a b).isSome = (contradiction b a).isSome := by
  unfold contradiction
  rw [parameterAxis_symm a b, resultAxis_symm a b]

/-! ### An arity difference decides nothing on the parameter axis -/

theorem an_arity_difference_decides_nothing_on_the_parameter_axis :
    contradiction ⟨[.released false], .absent⟩ ⟨[.borrowed, .borrowed], .absent⟩ = none := by
  decide

/-- …but the result axis is still decided there, so the arity rule narrows one
axis rather than switching the gate off. -/
theorem an_arity_difference_still_decides_the_result_axis :
    contradiction ⟨[.released false], .absent⟩ ⟨[.borrowed, .borrowed], .owned false⟩
      = some .resultCustody := by decide

/-! ### The whole finite duty domain, decided and reduced to one checksum -/

/-- One representative of every parameter duty, plus a second `retained` and a
second `transferred` spelling, so the checksum would move if two modes were
regrouped. -/
def parameterDomain : List ParameterMode :=
  [.borrowed, .owned false, .released false, .consumed false, .stored 1 false,
   .out false, .removed 1 false, .owned true]

/-- One representative of every result duty, with both `produced` spellings. -/
def resultDomain : List ResultMode :=
  [.absent, .owned false, .owned true, .reallocated 0 false]

/-- The parameter half of the domain: every ordered pair, at a fixed second
position, encoded as 1 for a refusal and 0 for an admission. -/
def parameterVerdicts : List Nat :=
  parameterDomain.flatMap (fun a =>
    parameterDomain.map (fun b =>
      if (contradiction ⟨[a, .borrowed], .absent⟩ ⟨[b, .borrowed], .absent⟩).isSome then 1 else 0))

/-- The result half, likewise. -/
def resultVerdicts : List Nat :=
  resultDomain.flatMap (fun a =>
    resultDomain.map (fun b =>
      if (contradiction ⟨[], a⟩ ⟨[], b⟩).isSome then 1 else 0))

/-- A positional checksum over the whole domain: each verdict is weighted by its
index, so a permutation moves it and a single flipped row moves it. The Rust
test computes the same number from the production relation, independently. -/
def checksum : Nat :=
  let weigh := fun (vs : List Nat) =>
    (vs.zipIdx.map (fun (v, i) => v * (i + 1))).foldl (· + ·) 0
  weigh parameterVerdicts + 1000 * weigh resultVerdicts

/-- The domain sizes, pinned so a silently shrunk domain cannot keep the
checksum meaningful. -/
theorem the_domain_is_the_size_it_claims :
    parameterVerdicts.length = 64 ∧ resultVerdicts.length = 16 := by decide

/-- The whole parameter domain, decided row by row. -/
theorem the_parameter_domain_is_decided :
    parameterVerdicts =
      [0, 0, 1, 1, 1, 1, 1, 0,
       0, 0, 1, 1, 1, 1, 1, 0,
       1, 1, 0, 0, 0, 1, 1, 1,
       1, 1, 0, 0, 0, 1, 1, 1,
       1, 1, 0, 0, 0, 1, 1, 1,
       1, 1, 1, 1, 1, 0, 1, 1,
       1, 1, 1, 1, 1, 1, 0, 1,
       0, 0, 1, 1, 1, 1, 1, 0] := by decide

/-- The whole result domain, decided row by row. -/
theorem the_result_domain_is_decided :
    resultVerdicts =
      [0, 1, 1, 1,
       1, 0, 0, 0,
       1, 0, 0, 0,
       1, 0, 0, 0] := by decide

/-- The two-sided tie: this exact number is asserted in
`crates/qcore-c-gateway/tests/loader_abi_modes.rs`, computed from the production
relation over the same domain in the same order. -/
theorem the_checksum_is_pinned : checksum = 1502 + 1000 * 36 := by decide

/-! ### The refinement arm: the corpus property, decided (card FQ-56) -/

theorem parameterDuty_eraseParameter (m : ParameterMode) :
    parameterDuty (eraseParameter m) = parameterDuty m := by
  cases m <;> rfl

theorem resultDuty_eraseResult (m : ResultMode) :
    resultDuty (eraseResult m) = resultDuty m := by
  cases m <;> rfl

/-- The duty relation reads a parameter vector only through its duties, so
erasing nullability changes nothing about it. -/
theorem parametersContradict_map_erase :
    ∀ (xs ys : List ParameterMode),
      parametersContradict (xs.map eraseParameter) (ys.map eraseParameter)
        = parametersContradict xs ys := by
  intro xs
  induction xs with
  | nil => intro ys; cases ys <;> rfl
  | cons x xs ih =>
      intro ys
      cases ys with
      | nil => rfl
      | cons y ys =>
          simp only [List.map_cons, parametersContradict, parameterDuty_eraseParameter, ih ys]

/-- **A nullability-only difference never withdraws**: when the two contracts
agree once nullability is erased, the gate admits the declaration. This is the
`rd_kafka_mem_free` precedent of constraint 8 — a faithful `nullable` release
against W4's `nonnull` seed — kept as a theorem rather than as a corpus
measurement. -/
theorem a_nullability_only_difference_never_withdraws (a b : Contract)
    (hp : a.parameters.map eraseParameter = b.parameters.map eraseParameter)
    (hr : eraseResult a.result = eraseResult b.result) : decision a b = none := by
  have hpc : parametersContradict a.parameters b.parameters = false := by
    rw [← parametersContradict_map_erase, hp, parametersContradict_self]
  have hrd : resultDuty a.result = resultDuty b.result := by
    rw [← resultDuty_eraseResult, hr, resultDuty_eraseResult]
  have hc : contradiction a b = none := by
    unfold contradiction parameterAxis resultAxis
    simp [hpc, hrd]
  unfold decision
  rw [hc]
  simp [refinementAxis, hp, hr]

/-- **The corpus property, enforced.** Every pair of equal arity the gate
admits differs in nullability at most: once nullability is erased, the
parameter vectors and the results are equal. Constraint 8's soundness premise —
"every derivable comparison is a nullability refinement" — therefore holds of
every comparison the gate lets through, whatever the corpus contains. -/
theorem an_admitted_pair_differs_in_nullability_only (a b : Contract)
    (hlen : a.parameters.length = b.parameters.length) (h : decision a b = none) :
    a.parameters.map eraseParameter = b.parameters.map eraseParameter
      ∧ eraseResult a.result = eraseResult b.result := by
  unfold decision at h
  cases hc : contradiction a b with
  | some r => rw [hc] at h; exact absurd h (by simp)
  | none =>
      rw [hc] at h
      have hra : refinementAxis a b = false := by
        cases hx : refinementAxis a b with
        | false => rfl
        | true => rw [hx] at h; exact absurd h (by simp)
      simp [refinementAxis, hlen] at hra
      exact hra

/-- A non-nullability refinement inside one duty now withdraws: an owner index,
a different mode of the same duty, a replaced parameter, a derived result
against an absent one. Each is no duty contradiction, so only the new arm can
have refused it. -/
theorem an_owner_index_refinement_withdraws :
    contradiction ⟨[.stored 0 false], .absent⟩ ⟨[.stored 1 false], .absent⟩ = none
      ∧ decision ⟨[.stored 0 false], .absent⟩ ⟨[.stored 1 false], .absent⟩
        = some .refinement := by decide

theorem a_same_duty_mode_change_withdraws :
    decision ⟨[.borrowed], .absent⟩ ⟨[.owned false], .absent⟩ = some .refinement
      ∧ decision ⟨[.released true], .absent⟩ ⟨[.consumed true], .absent⟩ = some .refinement
      ∧ decision ⟨[.released false], .absent⟩ ⟨[.stored 1 false], .absent⟩
        = some .refinement := by decide

theorem a_result_refinement_withdraws :
    decision ⟨[], .owned true⟩ ⟨[], .reallocated 0 true⟩ = some .refinement
      ∧ decision ⟨[], .reallocated 0 false⟩ ⟨[], .reallocated 1 false⟩ = some .refinement
      ∧ decision ⟨[], .absent⟩ ⟨[], .derived 0 0 false false⟩ = some .refinement := by
  decide

/-- The precedent: nullability in either direction, at a parameter and at the
result, never withdraws. -/
theorem nullability_never_withdraws (a b : Bool) :
    decision ⟨[.released a], .absent⟩ ⟨[.released b], .absent⟩ = none
      ∧ decision ⟨[], .owned a⟩ ⟨[], .owned b⟩ = none
      ∧ decision ⟨[.stored 1 a], .derived 0 1 a false⟩
          ⟨[.stored 1 b], .derived 0 1 b false⟩ = none := by
  cases a <;> cases b <;> decide

/-- The refinement arm narrows the parameter axis across an arity difference
exactly as the duty relation does, and still decides the result axis there. -/
theorem an_arity_difference_decides_no_parameter_refinement :
    decision ⟨[.stored 0 false], .absent⟩ ⟨[.stored 1 false, .borrowed], .absent⟩ = none
      ∧ decision ⟨[.stored 0 false], .owned false⟩
          ⟨[.stored 1 false, .borrowed], .reallocated 0 false⟩ = some .refinement := by
  decide

theorem refinementAxis_symm (a b : Contract) : refinementAxis a b = refinementAxis b a := by
  unfold refinementAxis
  have h1 : decide (a.parameters.length = b.parameters.length)
      = decide (b.parameters.length = a.parameters.length) :=
    decide_eq_decide.mpr ⟨Eq.symm, Eq.symm⟩
  have h2 : decide (a.parameters.map eraseParameter = b.parameters.map eraseParameter)
      = decide (b.parameters.map eraseParameter = a.parameters.map eraseParameter) :=
    decide_eq_decide.mpr ⟨Eq.symm, Eq.symm⟩
  have h3 : decide (eraseResult a.result = eraseResult b.result)
      = decide (eraseResult b.result = eraseResult a.result) :=
    decide_eq_decide.mpr ⟨Eq.symm, Eq.symm⟩
  rw [h1, h2, h3]

/-- The whole decision is about a pair, not a side, like the duty relation. -/
theorem the_decision_is_symmetric (a b : Contract) :
    (decision a b).isSome = (decision b a).isSome := by
  have hc := the_relation_is_symmetric a b
  unfold decision
  cases hab : contradiction a b <;> cases hba : contradiction b a <;>
    simp_all [refinementAxis_symm a b]

/-- One representative of every parameter mode, each with a nullability
variant or an owner-index variant, so the checksum would move if the
refinement arm regrouped a pair. -/
def refinementParameterDomain : List ParameterMode :=
  [.borrowed, .owned false, .owned true, .released false, .released true,
   .consumed false, .stored 0 false, .stored 1 true, .out false, .out true,
   .removed 0 false, .removed 1 false]

/-- Every result mode, with nullability, replaced-parameter and extent
variants. -/
def refinementResultDomain : List ResultMode :=
  [.absent, .owned false, .owned true, .reallocated 0 false, .reallocated 1 false,
   .removed 0 true, .derived 0 0 false false, .derived 0 0 true false,
   .derived 0 1 false false]

/-- A refusal as a digit: 0 admits, then one digit per key, so a flipped key
moves the checksum as surely as a flipped admission. -/
def refusalCode : Option Refusal → Nat
  | none => 0
  | some .parameterCustody => 1
  | some .resultCustody => 2
  | some .refinement => 3

def refinementParameterVerdicts : List Nat :=
  refinementParameterDomain.flatMap (fun a =>
    refinementParameterDomain.map (fun b =>
      refusalCode (decision ⟨[a, .borrowed], .absent⟩ ⟨[b, .borrowed], .absent⟩)))

def refinementResultVerdicts : List Nat :=
  refinementResultDomain.flatMap (fun a =>
    refinementResultDomain.map (fun b => refusalCode (decision ⟨[], a⟩ ⟨[], b⟩)))

/-- The gate's positional checksum. -/
def gateChecksum : Nat :=
  let weigh := fun (vs : List Nat) =>
    (vs.zipIdx.map (fun (v, i) => v * (i + 1))).foldl (· + ·) 0
  weigh refinementParameterVerdicts + 100000 * weigh refinementResultVerdicts

set_option maxRecDepth 100000 in
theorem the_gate_domain_is_the_size_it_claims :
    refinementParameterVerdicts.length = 144 ∧ refinementResultVerdicts.length = 81 := by
  decide

set_option maxRecDepth 100000 in
/-- The two-sided tie for the whole gate: this number is asserted in
`crates/qcore-c-gateway/tests/loader_abi_modes.rs`, computed from
`mode_withdrawal` over the same domain in the same order. -/
theorem the_gate_checksum_is_pinned : gateChecksum = 12303 + 100000 * 6674 := by
  decide

/-! ### The narrowed refinement (card FQ-56, `LOADER-ABI-MODES-REFINEMENT-ORDERING`)

The card's first version withdrew a declared `derived` result whenever the
ordinary summary's result was `absent`, which withdrew the faithful
`flb_input_name`/`flb_output_name` declarations and moved two pinned `Safe`
callers. The gate now compares against `compared`. These theorems state what
that may and may not admit. -/

/-- With no alternative, nothing changes: the card's first decision. -/
theorem compared_without_an_alternative (d s : Contract) : compared d s none = s := by
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  cases dr <;> cases sr <;> simp [compared]

/-- **The alternative is read in one place only**: a declared `derived` result,
an ordinary `absent` result, and a `derived` alternative. -/
theorem compared_changes_only_a_derived_declaration_over_an_absent_result
    (d s : Contract) (a : Option ResultMode) (h : compared d s a ≠ s) :
    (∃ p e n c, d.result = .derived p e n c) ∧ s.result = .absent
      ∧ ∃ p e n c, a = some (.derived p e n c) := by
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  cases dr <;> cases sr <;> rcases a with _ | x <;> (try cases x) <;> simp_all [compared]

/-- An alternative that is not `derived` — an `owned` fresh allocation, a
`reallocated`, `removed` or `absent` result — is never compared against. The
route never publishes `owned` (rule 119), and if it did it would change
nothing here. -/
theorem a_non_derived_alternative_changes_nothing (d s : Contract) (r : ResultMode)
    (hr : ∀ p e n c, r ≠ .derived p e n c) : compared d s (some r) = s := by
  cases r <;> first
    | exact absurd rfl (hr _ _ _ _)
    | (rcases d with ⟨dp, dr⟩
       rcases s with ⟨sp, sr⟩
       cases dr <;> cases sr <;> simp [compared])

/-- **The narrowed gate still refuses every duty contradiction**, with the same
key: it can never admit what the base gate (the duty relation alone) refused. -/
theorem the_narrowed_gate_still_refuses_every_duty_contradiction {d s : Contract}
    (a : Option ResultMode) {r : Refusal} (h : contradiction d s = some r) :
    decision d (compared d s a) = some r :=
  decision_compared_of_contradiction h

/-- **It differs from the card's first decision on one arm only**: a declared
`derived` result over an ordinary `absent` one. -/
theorem the_narrowed_gate_moves_only_the_derived_over_absent_arm
    (d s : Contract) (a : Option ResultMode)
    (h : decision d (compared d s a) ≠ decision d s) :
    (∃ p e n c, d.result = .derived p e n c) ∧ s.result = .absent := by
  have hc : compared d s a ≠ s := fun he => h (by rw [he])
  obtain ⟨h1, h2, _⟩ := compared_changes_only_a_derived_declaration_over_an_absent_result d s a hc
  exact ⟨h1, h2⟩

/-- **A parameter refinement still withdraws**: the narrowing never touches a
parameter, so the `Borrowed`-declared / `Owned`-derived withdrawals stand. -/
theorem a_parameter_refinement_still_withdraws (d s : Contract) (a : Option ResultMode)
    (hlen : d.parameters.length = s.parameters.length)
    (hp : d.parameters.map eraseParameter ≠ s.parameters.map eraseParameter) :
    decision d (compared d s a) ≠ none := by
  intro h
  have hlen' : d.parameters.length = (compared d s a).parameters.length := by
    rw [compared_parameters]; exact hlen
  have hpar := (an_admitted_pair_differs_in_nullability_only d (compared d s a) hlen' h).1
  rw [compared_parameters] at hpar
  exact hp hpar

/-- **The fail-closed boundary.** A declared `derived` result over an ordinary
`absent` summary is admitted only when the route published a result, and that
result equals the declaration once nullability is erased: the same base
formal, the same extent, the same `const_dropped` mark. Absence of the route's
result is never read as agreement. -/
theorem an_admitted_derived_declaration_matches_its_alternative
    (d s : Contract) (a : Option ResultMode)
    (hd : ∃ p e n c, d.result = .derived p e n c) (hs : s.result = .absent)
    (hlen : d.parameters.length = s.parameters.length)
    (h : decision d (compared d s a) = none) :
    ∃ r, a = some r ∧ eraseResult d.result = eraseResult r := by
  have hlen' : d.parameters.length = (compared d s a).parameters.length := by
    rw [compared_parameters]; exact hlen
  have hadm := (an_admitted_pair_differs_in_nullability_only d (compared d s a) hlen' h).2
  obtain ⟨p, e, n, c, hdr⟩ := hd
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  simp only at hdr hs
  subst hdr
  subst hs
  rcases a with _ | x
  · simp [compared, eraseResult] at hadm
  · cases x <;> simp_all [compared, eraseResult]

/-- The census rows of the first shape (`cio_chunk_unlock`,
`cio_file_native_resize`, `flb_oauth2_invalidate_token`) stay withdrawn
whatever the route says. -/
theorem the_owned_census_rows_stay_withdrawn (a : Option ResultMode) :
    decision ⟨[.borrowed], .absent⟩
        (compared ⟨[.borrowed], .absent⟩ ⟨[.owned false], .absent⟩ a) = some .refinement
      ∧ decision ⟨[.borrowed, .borrowed], .absent⟩
        (compared ⟨[.borrowed, .borrowed], .absent⟩ ⟨[.owned false, .borrowed], .absent⟩ a)
          = some .refinement := by
  constructor <;> rfl

/-- Card `LOADER-ABI-MODES-REFINEMENT-ORDERING`: a `borrowed` declaration over
an `owned` body (whether `nullable` or `nonnull`) is a weaker precondition than
the body requires and stays withdrawn for every derived-result alternative. -/
theorem a_borrowed_declaration_over_owned_stays_withdrawn (n : Bool) (a : Option ResultMode) :
    decision ⟨[.borrowed], .absent⟩
        (compared ⟨[.borrowed], .absent⟩ ⟨[.owned n], .absent⟩ a) = some .refinement := by
  cases n <;> rfl

/-- Card `LOADER-ABI-MODES-REFINEMENT-ORDERING` (`yyjson_doc_get_root` shape):
a declared `Interior` (`1`), `const_dropped` derived result over a `Borrowed`
(`2`), non-const-dropped rule-119 derivation (or `none`) stays withdrawn,
because `Interior` does not soundly cover `Borrowed`. -/
theorem an_interior_const_dropped_declaration_over_borrowed_stays_withdrawn :
    decision ⟨[.borrowed], .derived 0 1 true true⟩
        (compared ⟨[.borrowed], .derived 0 1 true true⟩ ⟨[.borrowed], .absent⟩
          (some (.derived 0 2 true false))) = some .refinement
      ∧ decision ⟨[.borrowed], .derived 0 1 true true⟩
        (compared ⟨[.borrowed], .derived 0 1 true true⟩ ⟨[.borrowed], .absent⟩ none)
          = some .refinement := by decide

/-- Non-vacuity, `flb_input_name`/`flb_output_name` (extent index 2 is
`Borrowed`): admitted with the route's result, withdrawn without it. -/
theorem an_honest_field_load_accessor_is_admitted :
    decision ⟨[.borrowed], .derived 0 2 true false⟩
        (compared ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .absent⟩
          (some (.derived 0 2 true false))) = none
      ∧ decision ⟨[.borrowed], .derived 0 2 true false⟩
        (compared ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .absent⟩ none)
          = some .refinement := by decide

/-- …and the same accessor, as a unit's environment, applies its declaration. -/
theorem an_honest_field_load_accessor_applies_its_declaration :
    applied { contracts := fun _ => some ⟨[.borrowed], .derived 0 2 true false⟩,
              derived := fun _ => some ⟨[.borrowed], .absent⟩,
              alternative := fun _ => some (.derived 0 2 true false) } noCarry 0
      = some ⟨[.borrowed], .derived 0 2 true false⟩ := by decide

/-- A fresh allocation under a `derived` declaration: W4 derives an `owned`
result, a duty contradiction, refused whatever the alternative. -/
theorem a_fresh_allocation_under_a_derived_declaration_is_withdrawn (a : Option ResultMode) :
    decision ⟨[.borrowed], .derived 0 2 true false⟩
        (compared ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .owned true⟩ a)
      = some .resultCustody :=
  decision_compared_of_contradiction (by decide)

/-- A route result that does not match the declaration — another base formal,
another extent, a dropped `const`, or not `derived` at all — stays withdrawn. -/
theorem a_mismatched_alternative_stays_withdrawn :
    decision ⟨[.borrowed, .borrowed], .derived 0 2 true false⟩
        (compared ⟨[.borrowed, .borrowed], .derived 0 2 true false⟩
          ⟨[.borrowed, .borrowed], .absent⟩ (some (.derived 1 2 true false))) = some .refinement
      ∧ decision ⟨[.borrowed], .derived 0 1 true true⟩
        (compared ⟨[.borrowed], .derived 0 1 true true⟩ ⟨[.borrowed], .absent⟩
          (some (.derived 0 2 true false))) = some .refinement
      ∧ decision ⟨[.borrowed], .derived 0 2 true false⟩
        (compared ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .absent⟩
          (some (.owned true))) = some .refinement := by decide

/-- Every alternative of the domain, `none` first. -/
def alternativeDomain : List (Option ResultMode) := none :: refinementResultDomain.map some

/-- The narrowed decision over every (declared result, ordinary result,
alternative) triple of the result domain, at one borrowed parameter. -/
def comparedVerdicts : List Nat :=
  refinementResultDomain.flatMap (fun d =>
    refinementResultDomain.flatMap (fun s =>
      alternativeDomain.map (fun a =>
        refusalCode (decision ⟨[.borrowed], d⟩ (compared ⟨[.borrowed], d⟩ ⟨[.borrowed], s⟩ a)))))

/-- The narrowed decision's positional checksum. -/
def comparedChecksum : Nat :=
  (comparedVerdicts.zipIdx.map (fun (v, i) => v * (i + 1))).foldl (· + ·) 0

set_option maxRecDepth 100000 in
theorem the_compared_domain_is_the_size_it_claims : comparedVerdicts.length = 810 := by
  decide

set_option maxRecDepth 100000 in
/-- The two-sided tie for the narrowed decision: this number is asserted in
`crates/qcore-c-gateway/tests/loader_abi_modes.rs`, computed from
`compared_summary` and `mode_withdrawal` over the same domain in the same
order. -/
theorem the_compared_checksum_is_pinned : comparedChecksum = 650708 := by
  decide

/-! ### The defining row's conflict (card FQ-67, `BORROWED-RESULT-SUMMARY-CONFLICT`)

W4 records a `SummaryConflict` on the defining function's own row when its
validated summary is not the declaration's custody projection, and that makes
the row `Unknown`. Before this card the comparison read the ordinary summary,
so a faithful parent-borrowed accessor (`return (cf->map + 2);` under
`resource_return_borrowed_from(cf, nullable)`) conflicted with the R135-3
suppression of rule 36 rather than with its body, while the mode gate already
read the compared summary. The row now reads the same compared summary, and
the comparison stays **equality**: nullability is not erased here. -/

/-- Whether the defining row records a `SummaryConflict`
(`legacy_declared_modes::summary_conflicts`). -/
def summaryConflict (declared derived : Contract) (alternative : Option ResultMode) : Bool :=
  !decide (compared declared derived alternative = declared)

theorem compared_none (d s : Contract) : compared d s none = s := by
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  cases dr <;> cases sr <;> simp [compared]

/-- Without a route result the decision is W4's unrefined comparison. -/
theorem summaryConflict_without_alternative (d s : Contract) :
    summaryConflict d s none = !decide (s = d) := by
  simp [summaryConflict, compared_none]

/-- A summary equal to the declaration never conflicts. -/
theorem an_equal_summary_never_conflicts (d : Contract) (a : Option ResultMode) :
    summaryConflict d d a = false := by
  simp [summaryConflict, compared_self]

/-- **A cleared conflict is exactly the `derived`-over-`absent` arm with the
route's result equal to the declaration's**: the same base formal, extent,
nullability and `const` mark, and the ordinary summary's own parameters. Every
other disagreement keeps its conflict; the absence of a route result is never
read as agreement. -/
theorem a_cleared_conflict_is_the_matching_derived_arm (d s : Contract) (a : Option ResultMode)
    (hne : s ≠ d) (h : summaryConflict d s a = false) :
    s.result = .absent ∧ s.parameters = d.parameters ∧
      ∃ p e n c, d.result = .derived p e n c ∧ a = some (.derived p e n c) := by
  have heq : compared d s a = d := by
    simpa [summaryConflict] using h
  have hc : compared d s a ≠ s := by
    rw [heq]; exact fun h' => hne h'.symm
  obtain ⟨⟨p, e, n, c, hd⟩, hs, ⟨p', e', n', c', ha⟩⟩ :=
    compared_changes_only_a_derived_declaration_over_an_absent_result d s a hc
  have hpar : s.parameters = d.parameters := by
    rw [← compared_parameters d s a, heq]
  refine ⟨hs, hpar, p, e, n, c, hd, ?_⟩
  rcases d with ⟨dp, dr⟩
  rcases s with ⟨sp, sr⟩
  simp only at hd hs
  subst hd hs ha
  simp [compared] at heq
  obtain ⟨_, rfl, rfl, rfl, rfl⟩ := heq
  rfl

/-- **A duty contradiction always conflicts**, whatever the route says: the
compared summary has the ordinary summary's duties, and the declaration
contradicts nothing of its own. -/
theorem a_duty_contradiction_always_conflicts {d s : Contract} {r : Refusal}
    (a : Option ResultMode) (h : contradiction d s = some r) :
    summaryConflict d s a = true := by
  unfold summaryConflict
  by_cases heq : compared d s a = d
  · have h' := contradiction_compared d s a
    rw [heq, equality_never_contradicts, h] at h'
    cases h'
  · simp [heq]

/-- **The row and the mode gate agree**: a row without a conflict is a row
whose declaration the gate keeps. -/
theorem no_conflict_means_no_withdrawal (d s : Contract) (a : Option ResultMode)
    (h : summaryConflict d s a = false) : decision d (compared d s a) = none := by
  have heq : compared d s a = d := by
    simpa [summaryConflict] using h
  rw [heq]
  exact equality_never_withdraws d

/-- Non-vacuity, `cio_file_hash` (extent index 2 is `Borrowed`): no conflict
with the route's result, the old conflict without it, and a `nonnull`
declaration over the route's nullable result keeps its conflict. -/
theorem the_borrowed_offset_accessor_row_is_cleared :
    summaryConflict ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .absent⟩
        (some (.derived 0 2 true false)) = false
      ∧ summaryConflict ⟨[.borrowed], .derived 0 2 true false⟩ ⟨[.borrowed], .absent⟩ none
        = true
      ∧ summaryConflict ⟨[.borrowed], .derived 0 2 false false⟩ ⟨[.borrowed], .absent⟩
        (some (.derived 0 2 true false)) = true := by decide

/-- The conflict decision over every (declared result, ordinary result,
alternative) triple of the result domain, at one borrowed parameter. -/
def conflictVerdicts : List Nat :=
  refinementResultDomain.flatMap (fun d =>
    refinementResultDomain.flatMap (fun s =>
      alternativeDomain.map (fun a =>
        if summaryConflict ⟨[.borrowed], d⟩ ⟨[.borrowed], s⟩ a then 1 else 0)))

/-- The conflict decision's positional checksum. -/
def conflictChecksum : Nat :=
  (conflictVerdicts.zipIdx.map (fun (v, i) => v * (i + 1))).foldl (· + ·) 0

set_option maxRecDepth 100000 in
theorem the_conflict_domain_is_the_size_it_claims : conflictVerdicts.length = 810 := by
  decide

set_option maxRecDepth 100000 in
/-- The two-sided tie: this number is asserted in
`crates/qcore-c-gateway/tests/borrowed_result_summary_conflict.rs`, computed
from `summary_conflicts` over the same domain in the same order. -/
theorem the_conflict_checksum_is_pinned : conflictChecksum = 290043 := by
  decide

end QCore.DeclaredModeAgreement

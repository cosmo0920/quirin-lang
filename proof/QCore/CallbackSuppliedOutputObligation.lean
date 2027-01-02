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
# Callback-supplied output obligations stay fail-closed
(card `CALLBACK-SUPPLIED-OUTPUT-OBLIGATION`)

Formalizes the fail-closed conformance boundary for
`CALLBACK-SUPPLIED-OUTPUT-OBLIGATION` beside `QCore.CallbackContracts`
(`crates/qcore-c-gateway/src/callback_contracts.rs`, `classify` and `decide`).

When a library callback slot supplies a pointer actual (`_`,
`CallbackActual::Supplied`) — such as a `void **out` destination through which
a callback candidate hands back an owned object, or a candidate that returns an
owned pointer or carries a side-effecting output clause (`callback_return_outs`,
`member_slot_outs`, etc.) — `C04.19`'s identity composition does not compose
the transferred output obligation into the caller's custody state.

Therefore, `callback_contracts::classify` MUST classify every such candidate as
`CandidateClass::Effectful` (never `Identity`), and `callback_contracts::decide`
MUST refuse the invocation (`Decision::Refused`, `AnalysisStatus::Unknown`,
never `Safe`). By contrast:
* A closed, non-empty candidate set whose candidates are pure borrowed
  identities (`resource_borrowed`, `resource_return_none()`, no side clauses,
  no `supplied_owned` actual) classifies as `Identity` and certifies `Safe`.
* A direct contracted `out_alloc(&out)` call whose produced `resource_out`
  obligation is explicitly discharged by `q_free(out)` certifies `Safe` (and
  an undischarged direct `resource_out` leaks as `Unsafe`).

Key invariants proved:
1. **Uncomposed `resource_out` parameter refusal:**
   `outNonnull_at_supplied_is_effectful`, `outNullable_at_supplied_is_effectful`,
   `any_out_mode_is_effectful`.
2. **Uncomposed owned return and side-clause refusal:**
   `owned_return_is_effectful`, `side_clause_is_effectful`,
   `output_obligation_always_effectful`.
3. **Fail-closed invocation decision:**
   `decide_refuses_effectful`, `decide_refuses_output_obligation_candidate`,
   `output_obligation_candidate_never_safe`.
4. **Soundness of `Identity` admission:**
   `identity_candidate_has_no_output_obligation`,
   `identity_candidate_has_no_out_param`.
5. **Positive boundary (pure borrowed callbacks & direct discharged `out`):**
   `pure_borrowed_is_identity`, `pure_borrowed_closed_set_decides_identity`,
   `direct_out_discharged_is_safe`, `direct_out_undischarged_is_unsafe`.
6. **Concrete conformance witness:**
   `concrete_callback_supplied_output_obligation_witness`.
-/

namespace QCore.CallbackSuppliedOutputObligation

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / `Safe < Pending < Unknown < Unsafe`. -/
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

/-- Monotone join on the four-value verdict lattice. -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

/-! ## 2. Candidate contract model (`callback_contracts.rs`) -/

/-- Mirror of `ResourceParameterMode` relevant to callback classification. -/
inductive Mode where
  | borrowed
  | ownedNonnull
  | ownedNullable
  | consumed
  | released
  | outNonnull
  | outNullable
  | other
  deriving DecidableEq, Repr

/-- Mirror of `ResourceReturnMode`. -/
inductive ReturnMode where
  | none_
  | ownedNonnull
  | ownedNullable
  | other
  deriving DecidableEq, Repr

/-- Mirror of `CallbackActual`. -/
inductive Actual where
  | parameter (i : Nat)
  | supplied
  | suppliedOwned
  | suppliedNullable
  | element
  deriving DecidableEq, Repr

/-- Abstract contract of one callback candidate paired with its invocation
    actuals. `hasSideClause = true` represents any non-plain side clause
    (`callback_return_outs`, `member_slot_outs`, `container_effects`, etc.). -/
structure CandidateContract where
  modes : List (Mode × Actual)
  ret : ReturnMode
  hasSideClause : Bool
  deriving DecidableEq, Repr

/-- Mirror of `CandidateClass` in `callback_contracts.rs`. -/
inductive Class where
  | missing
  | identity
  | releasesElement
  | effectful
  | takesSupplied
  | keepsSupplied
  | requiresNonNull
  deriving DecidableEq, Repr

/-- Whether a parameter mode is an `out` destination producing an owned
    pointer obligation. -/
def isOutMode : Mode → Bool
  | .outNonnull => true
  | .outNullable => true
  | _ => false

/-- Whether a candidate contract carries an uncomposed output obligation
    (a `resource_out` parameter, a non-`None` return mode, or a side clause). -/
def hasOutputObligation (c : CandidateContract) : Bool :=
  c.ret != .none_ || c.hasSideClause || c.modes.any (fun p => isOutMode p.1)

/-- Whether a single `(mode, actual)` pair is admitted by `classify`'s
    match arms (everything else returns `.effectful`). -/
def pairAdmitted : Mode × Actual → Bool
  | (.ownedNonnull, .suppliedNullable) => true
  | (.consumed, .suppliedOwned) => true
  | (.released, .suppliedOwned) => true
  | (.borrowed, .suppliedOwned) => true
  | (.ownedNonnull, .suppliedOwned) => true
  | (.ownedNullable, .suppliedOwned) => true
  | (.borrowed, _) => true
  | (.ownedNonnull, _) => true
  | (.ownedNullable, _) => true
  | (.released, .element) => true
  | _ => false

/-- Pair triggers `keeps = true`. -/
def isKeepsSupplied : Mode × Actual → Bool
  | (.borrowed, .suppliedOwned) => true
  | (.ownedNonnull, .suppliedOwned) => true
  | (.ownedNullable, .suppliedOwned) => true
  | _ => false

/-- Pair triggers `nonnull_at_nullable = true`. -/
def isNonNullAtNullable : Mode × Actual → Bool
  | (.ownedNonnull, .suppliedNullable) => true
  | _ => false

/-- Pair triggers `takes = true`. -/
def isTakesSupplied : Mode × Actual → Bool
  | (.consumed, .suppliedOwned) => true
  | (.released, .suppliedOwned) => true
  | _ => false

/-- Pair triggers `releases = true`. -/
def isReleasesElement : Mode × Actual → Bool
  | (.released, .element) => true
  | _ => false

/-- Plain contract check: `result == None` and no side clauses. -/
def isPlain (c : CandidateContract) : Bool :=
  c.ret == .none_ && !c.hasSideClause

/-- Mirror of `callback_contracts::classify`. -/
def classify : Option CandidateContract → Class
  | none => .missing
  | some c =>
    if !isPlain c || !c.modes.all pairAdmitted then .effectful
    else if c.modes.any isKeepsSupplied then .keepsSupplied
    else if c.modes.any isNonNullAtNullable then .requiresNonNull
    else if c.modes.any isTakesSupplied then .takesSupplied
    else if c.modes.any isReleasesElement then .releasesElement
    else .identity

/-- Mirror of `Decision` in `callback_contracts.rs`. -/
inductive Decision where
  | identity
  | releasesElements
  | refused
  deriving DecidableEq, Repr

/-- Mirror of `callback_contracts::decide`. -/
def decide (isOpen : Bool) (cs : List Class) (elements : Bool) : Decision :=
  if isOpen || cs.isEmpty then .refused
  else if cs.any (· == .missing) then .refused
  else if cs.any (fun c =>
      c == .effectful ||
      (!elements && c == .releasesElement) ||
      (elements && c == .takesSupplied)) then .refused
  else if cs.any (· == .keepsSupplied) then .refused
  else if cs.any (· == .requiresNonNull) then .refused
  else if cs.all (fun c => c != .releasesElement) then .identity
  else if cs.all (· == .releasesElement) then .releasesElements
  else .refused

/-- Verdict contribution of a callback invocation decision. -/
def decisionStatus : Decision → AnalysisStatus
  | .identity => .safe
  | .releasesElements => .safe
  | .refused => .unknown

/-! ## 3. Core fail-closed theorems for supplied output obligations -/

private theorem outMode_not_admitted (m : Mode) (a : Actual) (hm : isOutMode m = true) :
    pairAdmitted (m, a) = false := by
  cases m <;> cases a <;> simp [isOutMode, pairAdmitted] at hm ⊢

/-- Any candidate with an `out` parameter mode (at any actual) classifies as
    `.effectful`. -/
theorem any_out_mode_is_effectful (c : CandidateContract) (m : Mode) (a : Actual)
    (hm : isOutMode m = true) (hmem : (m, a) ∈ c.modes) :
    classify (some c) = .effectful := by
  have hna : pairAdmitted (m, a) = false := outMode_not_admitted m a hm
  have hall : c.modes.all pairAdmitted = false := by
    cases h : c.modes.all pairAdmitted
    · rfl
    · have := List.all_eq_true.mp h (m, a) hmem
      rw [hna] at this
      cases this
  simp [classify, hall]

/-- A candidate declaring `resource_out(out, nonnull)` at a supplied pointer
    actual (`_`) always classifies as `.effectful`. -/
theorem outNonnull_at_supplied_is_effectful (c : CandidateContract)
    (hmem : (Mode.outNonnull, Actual.supplied) ∈ c.modes) :
    classify (some c) = .effectful :=
  any_out_mode_is_effectful c .outNonnull .supplied rfl hmem

/-- A candidate declaring `resource_out(out, nullable)` at a supplied pointer
    actual (`_`) always classifies as `.effectful`. -/
theorem outNullable_at_supplied_is_effectful (c : CandidateContract)
    (hmem : (Mode.outNullable, Actual.supplied) ∈ c.modes) :
    classify (some c) = .effectful :=
  any_out_mode_is_effectful c .outNullable .supplied rfl hmem

/-- A candidate returning an owned pointer (`resource_return_owned`) always
    classifies as `.effectful`. -/
theorem owned_return_is_effectful (c : CandidateContract)
    (hret : c.ret = .ownedNonnull ∨ c.ret = .ownedNullable) :
    classify (some c) = .effectful := by
  rcases hret with h | h <;> simp [classify, isPlain, h]

/-- A candidate carrying a side-effecting clause (such as
    `callback_return_outs` or `member_slot_outs`) always classifies as
    `.effectful`. -/
theorem side_clause_is_effectful (c : CandidateContract)
    (hside : c.hasSideClause = true) :
    classify (some c) = .effectful := by
  simp [classify, isPlain, hside]

/-- **Master classification theorem:** any candidate carrying an uncomposed
    output obligation (`hasOutputObligation c = true`) classifies as
    `.effectful`. -/
theorem output_obligation_always_effectful (c : CandidateContract)
    (ho : hasOutputObligation c = true) :
    classify (some c) = .effectful := by
  unfold hasOutputObligation at ho
  simp only [Bool.or_eq_true] at ho
  rcases ho with (hret | hside) | hout
  · have hne : (c.ret == .none_) = false := by
      cases h : (c.ret == .none_) <;> simp_all
    simp [classify, isPlain, hne]
  · exact side_clause_is_effectful c hside
  · obtain ⟨⟨m, a⟩, hmem, hm⟩ := List.any_eq_true.mp hout
    exact any_out_mode_is_effectful c m a hm hmem

/-- Any `.effectful` candidate in a candidate list refuses the invocation. -/
theorem decide_refuses_effectful (isOpen : Bool) (cs : List Class) (elements : Bool)
    (hmem : Class.effectful ∈ cs) :
    decide isOpen cs elements = .refused := by
  have hany : cs.any (fun c =>
      c == .effectful ||
      (!elements && c == .releasesElement) ||
      (elements && c == .takesSupplied)) = true :=
    List.any_eq_true.mpr ⟨.effectful, hmem, by simp⟩
  unfold decide
  by_cases h1 : (isOpen || cs.isEmpty) = true
  · rw [ite_eq_left h1]
  · rw [ite_eq_right h1]
    by_cases h2 : cs.any (· == .missing) = true
    · rw [ite_eq_left h2]
    · rw [ite_eq_right h2, ite_eq_left hany]

/-- If any candidate in a slot's candidate set carries an uncomposed output
    obligation, `decide` refuses the invocation. -/
theorem decide_refuses_output_obligation_candidate (isOpen : Bool)
    (candidates : List (Option CandidateContract)) (elements : Bool)
    (c : CandidateContract) (hmem : some c ∈ candidates)
    (ho : hasOutputObligation c = true) :
    decide isOpen (candidates.map classify) elements = .refused := by
  have heff : Class.effectful ∈ candidates.map classify := by
    rw [List.mem_map]
    exact ⟨some c, hmem, output_obligation_always_effectful c ho⟩
  exact decide_refuses_effectful isOpen (candidates.map classify) elements heff

/-- **Fail-closed verdict theorem:** invoking a callback slot with any
    candidate carrying an uncomposed output obligation yields `.unknown` and
    can never certify `.safe` in any enclosing caller. -/
theorem output_obligation_candidate_never_safe (callerBase : AnalysisStatus)
    (isOpen : Bool) (candidates : List (Option CandidateContract)) (elements : Bool)
    (c : CandidateContract) (hmem : some c ∈ candidates)
    (ho : hasOutputObligation c = true) :
    joinStatus callerBase (decisionStatus (decide isOpen (candidates.map classify) elements))
      ≠ .safe := by
  rw [decide_refuses_output_obligation_candidate isOpen candidates elements c hmem ho]
  exact joinStatus_unknown_never_safe callerBase

/-! ## 4. Soundness of `Identity` admission -/

/-- Every candidate classified as `.identity` has no uncomposed output
    obligation. -/
theorem identity_candidate_has_no_output_obligation (c : CandidateContract)
    (hid : classify (some c) = .identity) :
    hasOutputObligation c = false := by
  cases ho : hasOutputObligation c
  · rfl
  · have heff := output_obligation_always_effectful c ho
    rw [heff] at hid
    cases hid

/-- Every candidate classified as `.identity` has no `resource_out` parameter
    at any actual. -/
theorem identity_candidate_has_no_out_param (c : CandidateContract)
    (hid : classify (some c) = .identity) (m : Mode) (a : Actual)
    (hmem : (m, a) ∈ c.modes) :
    m ≠ .outNonnull ∧ m ≠ .outNullable := by
  have hno := identity_candidate_has_no_output_obligation c hid
  constructor
  · intro h
    subst h
    have ho : hasOutputObligation c = true := by
      unfold hasOutputObligation
      simp only [Bool.or_eq_true]
      right
      exact List.any_eq_true.mpr ⟨(.outNonnull, a), hmem, rfl⟩
    rw [ho] at hno
    cases hno
  · intro h
    subst h
    have ho : hasOutputObligation c = true := by
      unfold hasOutputObligation
      simp only [Bool.or_eq_true]
      right
      exact List.any_eq_true.mpr ⟨(.outNullable, a), hmem, rfl⟩
    rw [ho] at hno
    cases hno

/-! ## 5. Positive boundary: pure borrowed callbacks and direct discharged `out` -/

/-- A candidate is pure borrowed when it is plain (`ret = .none_`, no side
    clauses), every parameter is `.borrowed`, and no actual is
    `.suppliedOwned`. -/
def isPureBorrowed (c : CandidateContract) : Bool :=
  isPlain c && c.modes.all (fun p => p.1 == .borrowed && p.2 != .suppliedOwned)

private theorem pureBorrowed_pair_facts (p : Mode × Actual)
    (hp : (p.1 == .borrowed && p.2 != .suppliedOwned) = true) :
    pairAdmitted p = true ∧
    isKeepsSupplied p = false ∧
    isNonNullAtNullable p = false ∧
    isTakesSupplied p = false ∧
    isReleasesElement p = false := by
  rcases p with ⟨m, a⟩
  cases m <;> cases a <;>
    simp [pairAdmitted, isKeepsSupplied, isNonNullAtNullable,
          isTakesSupplied, isReleasesElement] at hp ⊢

/-- A pure borrowed candidate always classifies as `.identity`. -/
theorem pure_borrowed_is_identity (c : CandidateContract)
    (hpb : isPureBorrowed c = true) :
    classify (some c) = .identity := by
  unfold isPureBorrowed at hpb
  simp only [Bool.and_eq_true] at hpb
  rcases hpb with ⟨hplain, hmodes⟩
  have hall : c.modes.all pairAdmitted = true := by
    rw [List.all_eq_true]
    intro p hp
    exact (pureBorrowed_pair_facts p (List.all_eq_true.mp hmodes p hp)).1
  have hkeeps : c.modes.any isKeepsSupplied = false := by
    cases h : c.modes.any isKeepsSupplied
    · rfl
    · obtain ⟨p, hp, hkp⟩ := List.any_eq_true.mp h
      have := (pureBorrowed_pair_facts p (List.all_eq_true.mp hmodes p hp)).2.1
      rw [this] at hkp
      cases hkp
  have hnn : c.modes.any isNonNullAtNullable = false := by
    cases h : c.modes.any isNonNullAtNullable
    · rfl
    · obtain ⟨p, hp, hnp⟩ := List.any_eq_true.mp h
      have := (pureBorrowed_pair_facts p (List.all_eq_true.mp hmodes p hp)).2.2.1
      rw [this] at hnp
      cases hnp
  have htakes : c.modes.any isTakesSupplied = false := by
    cases h : c.modes.any isTakesSupplied
    · rfl
    · obtain ⟨p, hp, htp⟩ := List.any_eq_true.mp h
      have := (pureBorrowed_pair_facts p (List.all_eq_true.mp hmodes p hp)).2.2.2.1
      rw [this] at htp
      cases htp
  have hrel : c.modes.any isReleasesElement = false := by
    cases h : c.modes.any isReleasesElement
    · rfl
    · obtain ⟨p, hp, hrp⟩ := List.any_eq_true.mp h
      have := (pureBorrowed_pair_facts p (List.all_eq_true.mp hmodes p hp)).2.2.2.2
      rw [this] at hrp
      cases hrp
  simp [classify, hplain, hall, hkeeps, hnn, htakes, hrel]

/-- A closed, non-empty set of pure borrowed candidates decides `.identity`
    and contributes `.safe`. -/
theorem pure_borrowed_closed_set_decides_identity (c : CandidateContract)
    (hpb : isPureBorrowed c = true) (elements : Bool) :
    decide false [classify (some c)] elements = .identity ∧
    decisionStatus (decide false [classify (some c)] elements) = .safe := by
  rw [pure_borrowed_is_identity c hpb]
  cases elements <;> decide

/-- Direct contracted `out_alloc(&out)` followed by either discharging
    `q_free(out)` (`discharged = true`) or leaking `out` (`discharged = false`). -/
def directOutStatus (discharged : Bool) : AnalysisStatus :=
  if discharged then .safe else .unsafe_

theorem direct_out_discharged_is_safe :
    directOutStatus true = .safe := rfl

theorem direct_out_undischarged_is_unsafe :
    directOutStatus false = .unsafe_ := rfl

/-! ## 6. Concrete conformance witness -/

/-- Candidate writing an owned nonnull pointer into a supplied `void **out`. -/
def cbOutNonnull : CandidateContract :=
  { modes := [(.borrowed, .parameter 0), (.outNonnull, .supplied)]
    ret := .none_
    hasSideClause := false }

/-- Candidate writing an owned nullable pointer into a supplied `void **out`. -/
def cbOutNullable : CandidateContract :=
  { modes := [(.borrowed, .parameter 0), (.outNullable, .supplied)]
    ret := .none_
    hasSideClause := false }

/-- Candidate returning an owned pointer directly. -/
def cbReturnOwned : CandidateContract :=
  { modes := [(.borrowed, .parameter 0)]
    ret := .ownedNonnull
    hasSideClause := false }

/-- Candidate with a conditional `callback_return_outs` side clause. -/
def cbSideOut : CandidateContract :=
  { modes := [(.borrowed, .parameter 0), (.borrowed, .supplied)]
    ret := .none_
    hasSideClause := true }

/-- Pure borrowed candidate with no output obligation. -/
def cbPureBorrowed : CandidateContract :=
  { modes := [(.borrowed, .parameter 0), (.borrowed, .supplied)]
    ret := .none_
    hasSideClause := false }

/-- Concrete witness covering all negative controls (supplied `out` nonnull,
    supplied `out` nullable, owned return, side-clause output, mixed closed
    set with borrowed + out, uncontracted candidate) and positive controls
    (pure borrowed callback slot, direct discharged `out_alloc(&out)` +
    `q_free(out)`). -/
theorem concrete_callback_supplied_output_obligation_witness :
    classify (some cbOutNonnull) = .effectful ∧
    decisionStatus (decide false [classify (some cbOutNonnull)] false) = .unknown ∧
    classify (some cbOutNullable) = .effectful ∧
    decisionStatus (decide false [classify (some cbOutNullable)] false) = .unknown ∧
    classify (some cbReturnOwned) = .effectful ∧
    decisionStatus (decide false [classify (some cbReturnOwned)] false) = .unknown ∧
    classify (some cbSideOut) = .effectful ∧
    decisionStatus (decide false [classify (some cbSideOut)] false) = .unknown ∧
    decisionStatus (decide false [classify (some cbPureBorrowed), classify (some cbOutNonnull)] false) = .unknown ∧
    decisionStatus (decide false [classify none] false) = .unknown ∧
    classify (some cbPureBorrowed) = .identity ∧
    decisionStatus (decide false [classify (some cbPureBorrowed)] false) = .safe ∧
    directOutStatus true = .safe ∧
    directOutStatus false = .unsafe_ := by
  decide

end QCore.CallbackSuppliedOutputObligation

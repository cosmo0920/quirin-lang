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

import QCore.ContractDependencies

/-!
# Member-invocation candidate dependencies (card `MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED`)

Formal model of member-invocation candidate dependency tracking and fail-closed
invalidation (`crates/qcore-c-gateway/src/legacy_callback_route.rs`,
`crates/qcore-c-gateway/src/legacy_constructed_route.rs`,
`crates/qcore-c-gateway/src/contract_dependencies.rs`, and
`crates/qcore-audit/src/callback_member_fold.rs`; gateway rules 12n, 13f, 13u,
13w, 14e).

* **Closed member closure decision.** A member invocation over a closed set of
  candidate functions `cs` decides only when every candidate `c ∈ cs` has an
  admissible contract in force (`identity` for ordinary invocations, or
  `takesSupplied` at a `supplied_owned` position). An open closure, an empty
  unit-local closure, or any candidate lacking an admissible contract fails
  closed (`refused`).
* **Exact dependency on every candidate in the closure.**
  - Every candidate `c ∈ cs` of a decided member invocation is recorded as
    relied and therefore appears in `QCore.ContractDependencies.InDeps` for the
    deciding row (and transitively for any caller consulting an in-unit
    summary), even when the deciding body never spells `c`.
  - For composed candidates (candidates whose own contracts carry member
    invocations), both the outer candidates and their inner candidates are
    recorded as relied dependencies.
  - The decision depends *only* on contracts of candidates in `cs`
    (`two_envs_agreeing_on_closure_give_same_decision`), and depends on *every*
    candidate in `cs`: withdrawing any `c ∈ cs` or changing its contract to an
    inadmissible one (such as `effectful` or `keepsSupplied`) immediately
    invalidates the decision to `refused` and clears its relied set.
  - Expanding the closed member set with an uncontracted or effectful candidate
    also invalidates the decision to `refused`.
* **Run-level fold containment.** If the whole-run member closure contains any
  candidate not in the unit's decided set, the fold demotes the row fail-closed.
-/

namespace QCore.MemberCandidateDependencies

/-- Classification of a candidate function's contract in force at a member
invocation site. -/
inductive CandidateContract where
  /-- No contract in force (missing, withdrawn, or literal-premise excluded). -/
  | missing
  /-- Plain borrowed identity on the caller's custody state. -/
  | identity
  /-- Modifies caller custody or carries unsupported side effects. -/
  | effectful
  /-- Identity on caller state and unconditionally takes the supplied object. -/
  | takesSupplied
  /-- Leaves a supplied object with the callee (or takes it conditionally). -/
  | keepsSupplied
  deriving DecidableEq, Repr

/-- Environment mapping each candidate function name to its contract in force. -/
abbrev ContractEnv := String → CandidateContract

/-- Closed-world store closure for a struct function-pointer member. -/
inductive MemberClosure where
  | open_
  | closed (candidates : List String)
  deriving DecidableEq, Repr

/-- Outcome of deciding a member invocation over a member closure. -/
inductive MemberDecision where
  /-- Every candidate in the closed set was admissible; `relied` lists every
  candidate whose contract the decision read. -/
  | decided (relied : List String)
  /-- Fail-closed refusal (open closure, empty unit closure, or inadmissible
  candidate). -/
  | refused
  deriving DecidableEq, Repr

/-- Whether a candidate contract is admissible at a member invocation
(`supplied = false` for plain identity invocations, `supplied = true` when the
callee passes a `supplied_owned` object). -/
def isAdmissible (supplied : Bool) (c : CandidateContract) : Bool :=
  if supplied then c == .takesSupplied else c == .identity

/-- Decide a member invocation over `closure` in `env`.
`allowEmpty = false` models a unit-local closure (empty set is refused);
`allowEmpty = true` models a whole-run closure where an empty set invokes
nothing. -/
def decideMember (allowEmpty : Bool) (supplied : Bool) (env : ContractEnv) :
    MemberClosure → MemberDecision
  | .open_ => .refused
  | .closed cs =>
      if !allowEmpty && cs.isEmpty then
        .refused
      else if cs.all (fun name => isAdmissible supplied (env name)) then
        .decided cs
      else
        .refused

/-- Relied candidate names recorded by a member-invocation decision: every
candidate in the closure when decided, empty when refused. -/
def reliedOf : MemberDecision → List String
  | .decided cs => cs
  | .refused => []

/-- Update a single candidate's contract in `env`. -/
def updateEnv (env : ContractEnv) (target : String) (newContract : CandidateContract) :
    ContractEnv :=
  fun name => if name == target then newContract else env name

/-- Withdraw `target`'s contract from `env` (setting it to `missing`). -/
def withdrawCandidate (env : ContractEnv) (target : String) : ContractEnv :=
  updateEnv env target .missing

/-! ## Fail-closed refusal on open or empty closures -/

theorem open_closure_is_always_refused (allowEmpty supplied : Bool) (env : ContractEnv) :
    decideMember allowEmpty supplied env .open_ = .refused := rfl

theorem empty_unit_closure_is_refused (supplied : Bool) (env : ContractEnv) :
    decideMember false supplied env (.closed []) = .refused := rfl

theorem refused_records_no_relied_candidates :
    reliedOf .refused = [] := rfl

/-! ## Completeness: every closure candidate is admissible and recorded as relied -/

theorem decided_requires_every_candidate_admissible
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs relied : List String}
    (h : decideMember allowEmpty supplied env (.closed cs) = .decided relied) :
    relied = cs ∧ ∀ c ∈ cs, isAdmissible supplied (env c) = true := by
  simp only [decideMember] at h
  split at h
  · cases h
  · split at h
    · rename_i hall
      cases h
      refine ⟨rfl, ?_⟩
      intro c hc
      exact List.all_eq_true.mp hall c hc
    · cases h

theorem every_candidate_in_closure_is_relied
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs relied : List String}
    (h : decideMember allowEmpty supplied env (.closed cs) = .decided relied)
    {c : String} (hc : c ∈ cs) :
    c ∈ relied := by
  have ⟨heq, _⟩ := decided_requires_every_candidate_admissible h
  exact heq ▸ hc

/-- Every declared candidate in a decided member closure appears in the deciding
row's `QCore.ContractDependencies.InDeps` set, whether or not the deciding body
spells the candidate's name. -/
theorem every_closure_candidate_is_a_row_dependency
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs relied : List String}
    {u : QCore.ContractDependencies.Unit} {f c : String}
    (hdec : decideMember allowEmpty supplied env (.closed cs) = .decided relied)
    (hrecorded : ∀ x ∈ relied, x ∈ u.relied f)
    (hc : c ∈ cs) (hdecl : c ∈ u.declared) :
    QCore.ContractDependencies.InDeps u f c :=
  QCore.ContractDependencies.a_relied_candidate_is_a_dependency
    (hrecorded c (every_candidate_in_closure_is_relied hdec hc))
    hdecl

/-- Transitive propagation: if `f` consults an in-unit summary `g` whose
decided member invocation relies on `cs`, then every declared `c ∈ cs` is a
dependency of `f`. -/
theorem summary_closure_candidate_propagates_to_caller
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs relied : List String}
    {u : QCore.ContractDependencies.Unit} {f g c : String}
    (hconsults : g ∈ QCore.ContractDependencies.direct u f)
    (hsummary : g ∈ u.inferred)
    (hdec : decideMember allowEmpty supplied env (.closed cs) = .decided relied)
    (hrecorded : ∀ x ∈ relied, x ∈ u.relied g)
    (hc : c ∈ cs) (hdecl : c ∈ u.declared) :
    QCore.ContractDependencies.InDeps u f c :=
  QCore.ContractDependencies.a_summarys_relied_candidate_is_a_dependency
    hconsults hsummary
    (hrecorded c (every_candidate_in_closure_is_relied hdec hc))
    hdecl

/-! ## Sensitivity: changing or withdrawing any candidate invalidates the decision -/

theorem missing_is_never_admissible (supplied : Bool) :
    isAdmissible supplied .missing = false := by
  cases supplied <;> rfl

theorem effectful_is_never_admissible (supplied : Bool) :
    isAdmissible supplied .effectful = false := by
  cases supplied <;> rfl

theorem keepsSupplied_is_never_admissible (supplied : Bool) :
    isAdmissible supplied .keepsSupplied = false := by
  cases supplied <;> rfl

/-- Changing any candidate `target ∈ cs` to an inadmissible contract
invalidates the member-invocation decision to `refused`. -/
theorem changing_any_candidate_to_inadmissible_invalidates_decision
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String}
    {target : String} {newC : CandidateContract}
    (htarget : target ∈ cs) (hinadm : isAdmissible supplied newC = false) :
    decideMember allowEmpty supplied (updateEnv env target newC) (.closed cs) = .refused := by
  simp only [decideMember]
  split
  · rfl
  · split
    · rename_i hall
      have htrue := List.all_eq_true.mp hall target htarget
      simp [updateEnv, hinadm] at htrue
    · rfl

/-- Withdrawing any candidate `target ∈ cs` (removing its contract in force)
invalidates the member-invocation decision to `refused`. -/
theorem withdrawing_any_candidate_invalidates_decision
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String} {target : String}
    (htarget : target ∈ cs) :
    decideMember allowEmpty supplied (withdrawCandidate env target) (.closed cs) = .refused :=
  changing_any_candidate_to_inadmissible_invalidates_decision
    htarget (missing_is_never_admissible supplied)

/-- Changing any candidate `target ∈ cs` to an effectful contract invalidates
the member-invocation decision to `refused`. -/
theorem changing_any_candidate_to_effectful_invalidates_decision
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String} {target : String}
    (htarget : target ∈ cs) :
    decideMember allowEmpty supplied (updateEnv env target .effectful) (.closed cs) = .refused :=
  changing_any_candidate_to_inadmissible_invalidates_decision
    htarget (effectful_is_never_admissible supplied)

/-- Withdrawing any candidate in `cs` also clears the recorded relied set of
the decision (a refused invocation does not list relied candidates). -/
theorem withdrawing_any_candidate_clears_relied
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String} {target : String}
    (htarget : target ∈ cs) :
    reliedOf (decideMember allowEmpty supplied (withdrawCandidate env target) (.closed cs)) = [] := by
  rw [withdrawing_any_candidate_invalidates_decision htarget]
  rfl

/-- Adding an uncontracted candidate to the member closure invalidates the
decision to `refused`. -/
theorem expanding_closure_with_uncontracted_candidate_invalidates_decision
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String} {extra : String}
    (hmissing : env extra = .missing) :
    decideMember allowEmpty supplied env (.closed (extra :: cs)) = .refused := by
  simp only [decideMember]
  split
  · rfl
  · split
    · rename_i hall
      have htrue := List.all_eq_true.mp hall extra List.mem_cons_self
      rw [hmissing, missing_is_never_admissible] at htrue
      cases htrue
    · rfl

/-- Adding an effectful candidate to the member closure invalidates the
decision to `refused`. -/
theorem expanding_closure_with_effectful_candidate_invalidates_decision
    {allowEmpty supplied : Bool} {env : ContractEnv} {cs : List String} {extra : String}
    (heff : env extra = .effectful) :
    decideMember allowEmpty supplied env (.closed (extra :: cs)) = .refused := by
  simp only [decideMember]
  split
  · rfl
  · split
    · rename_i hall
      have htrue := List.all_eq_true.mp hall extra List.mem_cons_self
      rw [heff, effectful_is_never_admissible] at htrue
      cases htrue
    · rfl

/-- Exactness: two environments that assign the same contracts to every
candidate in `cs` yield the exact same member-invocation decision. Together
with `changing_any_candidate_to_inadmissible_invalidates_decision`, the closed
set `cs` is the exact candidate dependency set of the decision. -/
theorem two_envs_agreeing_on_closure_give_same_decision
    {allowEmpty supplied : Bool} {env₁ env₂ : ContractEnv} {cs : List String}
    (hagree : ∀ c ∈ cs, env₁ c = env₂ c) :
    decideMember allowEmpty supplied env₁ (.closed cs) =
      decideMember allowEmpty supplied env₂ (.closed cs) := by
  simp only [decideMember]
  have hall :
      cs.all (fun name => isAdmissible supplied (env₁ name)) =
        cs.all (fun name => isAdmissible supplied (env₂ name)) := by
    induction cs with
    | nil => rfl
    | cons x xs ih =>
      simp only [List.all_cons]
      have hx : env₁ x = env₂ x := hagree x List.mem_cons_self
      have hxs : ∀ c ∈ xs, env₁ c = env₂ c := fun c hc => hagree c (List.mem_cons_of_mem x hc)
      rw [hx, ih hxs]
  rw [hall]

/-! ## Composed candidates (inner member invocations) -/

/-- All relied declarations for a decided invocation whose outer candidates
`outer` may each carry composed inner member candidates `innerOf`. -/
def composedRelied (outer : List String) (innerOf : String → List String) : List String :=
  outer ++ outer.flatMap innerOf

theorem outer_candidate_in_composed_relied
    {outer : List String} {innerOf : String → List String} {c : String}
    (hc : c ∈ outer) :
    c ∈ composedRelied outer innerOf :=
  List.mem_append_left _ hc

theorem inner_candidate_in_composed_relied
    {outer : List String} {innerOf : String → List String} {c inner : String}
    (hc : c ∈ outer) (hinner : inner ∈ innerOf c) :
    inner ∈ composedRelied outer innerOf :=
  List.mem_append_right _ (List.mem_flatMap.mpr ⟨c, hc, hinner⟩)

theorem composed_inner_candidate_is_a_row_dependency
    {outer : List String} {innerOf : String → List String}
    {u : QCore.ContractDependencies.Unit} {f c inner : String}
    (hrecorded : ∀ x ∈ composedRelied outer innerOf, x ∈ u.relied f)
    (hc : c ∈ outer) (hinner : inner ∈ innerOf c) (hdecl : inner ∈ u.declared) :
    QCore.ContractDependencies.InDeps u f inner :=
  QCore.ContractDependencies.a_relied_candidate_is_a_dependency
    (hrecorded inner (inner_candidate_in_composed_relied hc hinner))
    hdecl

/-! ## Whole-run member fold containment -/

/-- The run-level member fold (`callback_member_fold.rs`) keeps a unit's
decided row only when every candidate in the whole-run closure was already in
the unit's decided set. -/
def foldKeeps (unitClosure runClosure : List String) : Bool :=
  runClosure.all (fun c => unitClosure.contains c)

theorem unseen_run_candidate_demotes_row
    {unitClosure runClosure : List String} {extra : String}
    (hinRun : extra ∈ runClosure) (hnotUnit : extra ∉ unitClosure) :
    foldKeeps unitClosure runClosure = false := by
  unfold foldKeeps
  cases h : runClosure.all (fun c => unitClosure.contains c) with
  | false => rfl
  | true =>
    have hcont := List.all_eq_true.mp h extra hinRun
    exact absurd (List.contains_iff_mem.mp hcont) hnotUnit

theorem contained_run_closure_keeps_row
    {unitClosure runClosure : List String}
    (hsub : ∀ c ∈ runClosure, c ∈ unitClosure) :
    foldKeeps unitClosure runClosure = true := by
  unfold foldKeeps
  apply List.all_eq_true.mpr
  intro c hc
  exact List.contains_iff_mem.mpr (hsub c hc)

end QCore.MemberCandidateDependencies

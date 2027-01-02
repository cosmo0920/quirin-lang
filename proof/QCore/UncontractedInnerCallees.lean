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

import QCore.NestedCallEffects

/-!
# Uncontracted inner callees boundary (card CG05-UNCONTRACTED-INNER-CALLEES, rule 10y)

Formalizes the fail-closed contract-completeness boundary for nested calls
(`outer(inner(x))`, `outer(mid(inner(x)))`, sibling calls, and scalar data
expressions holding calls) in both statement and `return` positions, matching:

* `crates/qcore-c-gateway/src/nested_call_effects.rs` (`Reader::call`,
  `Reader::data`, `read`, `read_data`, `Refusal::Uncontracted`), and
* `crates/qcore-c-gateway/src/legacy_nested_call.rs` (`GFacts::contract`,
  `Parser::nested_call_statement`, `Parser::nested_call_return`,
  `Parser::lower_tree`).

A nested call tree is composed inside-out only when **every** call in the tree
has a composable contract in force (and all unsequenced sibling footprints
commute). Any uncontracted inner callee — at any depth, in statement or
`return` position, or alongside contracted siblings — or any unmodeled inner
call effect refuses fail-closed (`Unknown`, never `Safe`).
-/

namespace QCore.UncontractedInnerCallees

/-- Consumer position where rule 10y may be consulted. -/
inductive Position where
  | statement
  | returnPos
  deriving DecidableEq, Repr

/-- Contract standing of a callee as observed by `GFacts::contract` and
`Reader::call` in `nested_call_effects.rs`. -/
inductive ContractStatus where
  /-- A contract is in force and its clauses are composable by CG05. -/
  | contracted
  /-- No contract in force (`Refusal::Uncontracted`). -/
  | uncontracted
  /-- A contract or call form whose effect is not composed by CG05
  (container effect, reallocated/removed result, owned scalar result,
  indirect callee, arity mismatch, or data at a custody formal). -/
  | unmodeledEffect
  deriving DecidableEq, Repr

/-- A nested-call tree over callee identifiers (`Nat`):
* `plain`: an actual holding no evaluated call;
* `call callee args`: a call whose actuals are represented by `args`;
* `pair a b`: two actuals or sibling sub-expressions of an enclosing call. -/
inductive CallTree where
  | plain
  | call (callee : Nat) (args : CallTree)
  | pair (a b : CallTree)
  deriving DecidableEq, Repr

/-- Every call in `t`, in inside-out post-order (mirroring `Call::post_order`
in `nested_call_effects.rs`). -/
def postOrder : CallTree → List Nat
  | .plain => []
  | .call c args => postOrder args ++ [c]
  | .pair a b => postOrder a ++ postOrder b

/-- Decision of the CG05 contract-completeness and effect check on a tree. -/
inductive Decision where
  | admit
  | refuseUncontracted (callee : Nat)
  | refuseUnmodeled (callee : Nat)
  | refuseOrder
  deriving DecidableEq, Repr

/-- Abstract verdict produced from a CG05 decision (`Safe` only if admitted
and downstream obligations discharge; any refusal is fail-closed `Unknown`). -/
inductive Verdict where
  | safe
  | unknown
  deriving DecidableEq, Repr

def verdictOf : Decision → Verdict
  | .admit => .safe
  | .refuseUncontracted _ => .unknown
  | .refuseUnmodeled _ => .unknown
  | .refuseOrder => .unknown

/-- Check every call in `t` against `env`, mirroring `Reader::call` (which
checks the callee's contract before recursing into its actuals). -/
def checkTree (env : Nat → ContractStatus) : CallTree → Decision
  | .plain => .admit
  | .call c args =>
    match env c with
    | .contracted => checkTree env args
    | .uncontracted => .refuseUncontracted c
    | .unmodeledEffect => .refuseUnmodeled c
  | .pair a b =>
    match checkTree env a with
    | .admit => checkTree env b
    | r => r

/-- Full CG05 composition decision at `pos`, combining contract/effect
completeness (`checkTree`) with footprint commutation (`commutes`). -/
def composeAt (_pos : Position) (env : Nat → ContractStatus) (t : CallTree)
    (commutes : Bool) : Decision :=
  match checkTree env t with
  | .admit => if commutes then .admit else .refuseOrder
  | r => r

/-- **Soundness and completeness of `checkTree`**: a call tree is admitted if
and only if every call in its inside-out post-order has a composable contract
in force. -/
theorem checkTree_admit_iff_all_contracted (env : Nat → ContractStatus) (t : CallTree) :
    checkTree env t = .admit ↔ ∀ c ∈ postOrder t, env c = .contracted := by
  induction t with
  | plain =>
    simp [checkTree, postOrder]
  | call c args ih =>
    constructor
    · intro h
      cases hc : env c with
      | contracted =>
        simp [checkTree, hc] at h
        intro x hx
        simp only [postOrder, List.mem_append, List.mem_singleton] at hx
        rcases hx with hx | rfl
        · exact ih.mp h x hx
        · exact hc
      | uncontracted =>
        simp [checkTree, hc] at h
      | unmodeledEffect =>
        simp [checkTree, hc] at h
    · intro hall
      have hc : env c = .contracted :=
        hall c (by simp [postOrder])
      simp only [checkTree, hc]
      apply ih.mpr
      intro x hx
      exact hall x (by simp [postOrder, hx])
  | pair a b iha ihb =>
    constructor
    · intro h
      cases ha : checkTree env a with
      | admit =>
        simp [checkTree, ha] at h
        intro x hx
        simp only [postOrder, List.mem_append] at hx
        rcases hx with hx | hx
        · exact iha.mp ha x hx
        · exact ihb.mp h x hx
      | refuseUncontracted k => simp [checkTree, ha] at h
      | refuseUnmodeled k => simp [checkTree, ha] at h
      | refuseOrder => simp [checkTree, ha] at h
    · intro hall
      have ha : checkTree env a = .admit :=
        iha.mpr (fun x hx => hall x (by simp [postOrder, hx]))
      have hb : checkTree env b = .admit :=
        ihb.mpr (fun x hx => hall x (by simp [postOrder, hx]))
      simp [checkTree, ha, hb]

/-- Any uncontracted callee anywhere in the tree causes `checkTree` to refuse. -/
theorem uncontracted_callee_refused (env : Nat → ContractStatus) (t : CallTree) (c : Nat)
    (hmem : c ∈ postOrder t) (hun : env c = .uncontracted) :
    checkTree env t ≠ .admit := by
  intro hadmit
  have hcon := (checkTree_admit_iff_all_contracted env t).mp hadmit c hmem
  rw [hun] at hcon
  cases hcon

/-- Any uncontracted callee anywhere in the tree forces fail-closed `Unknown`
at every consumer position (statement or `return`), regardless of commutation. -/
theorem uncontracted_callee_verdict_unknown (pos : Position) (env : Nat → ContractStatus)
    (t : CallTree) (commutes : Bool) (c : Nat)
    (hmem : c ∈ postOrder t) (hun : env c = .uncontracted) :
    verdictOf (composeAt pos env t commutes) = .unknown := by
  have href := uncontracted_callee_refused env t c hmem hun
  unfold composeAt
  cases h : checkTree env t with
  | admit => exact absurd h href
  | refuseUncontracted _ => rfl
  | refuseUnmodeled _ => rfl
  | refuseOrder => rfl

/-- Any unmodeled inner call effect anywhere in the tree forces fail-closed
`Unknown` at every consumer position. -/
theorem unmodeled_effect_verdict_unknown (pos : Position) (env : Nat → ContractStatus)
    (t : CallTree) (commutes : Bool) (c : Nat)
    (hmem : c ∈ postOrder t) (hunm : env c = .unmodeledEffect) :
    verdictOf (composeAt pos env t commutes) = .unknown := by
  have href : checkTree env t ≠ .admit := by
    intro hadmit
    have hcon := (checkTree_admit_iff_all_contracted env t).mp hadmit c hmem
    rw [hunm] at hcon
    cases hcon
  unfold composeAt
  cases h : checkTree env t with
  | admit => exact absurd h href
  | refuseUncontracted _ => rfl
  | refuseUnmodeled _ => rfl
  | refuseOrder => rfl

/-- An outer contract alone is never sufficient: admitting `outer(args)`
requires `args` itself to be admitted. -/
theorem outer_contract_insufficient (env : Nat → ContractStatus) (outer : Nat) (args : CallTree)
    (hadmit : checkTree env (.call outer args) = .admit) :
    env outer = .contracted ∧ checkTree env args = .admit := by
  cases h : env outer with
  | contracted =>
    simp [checkTree, h] at hadmit
    exact ⟨rfl, hadmit⟩
  | uncontracted => simp [checkTree, h] at hadmit
  | unmodeledEffect => simp [checkTree, h] at hadmit

/-- Statement position: `outer(inner(x))` with contracted `outer` and
uncontracted `inner` refuses with `.refuseUncontracted inner` (`Unknown`). -/
theorem uncontracted_inner_statement_refused (env : Nat → ContractStatus)
    (outer inner : Nat) (commutes : Bool)
    (houter : env outer = .contracted) (hinner : env inner = .uncontracted) :
    composeAt .statement env (.call outer (.call inner .plain)) commutes =
      .refuseUncontracted inner ∧
    verdictOf (composeAt .statement env (.call outer (.call inner .plain)) commutes) =
      .unknown := by
  simp [composeAt, checkTree, houter, hinner, verdictOf]

/-- Return position: `return outer(inner(x));` with contracted `outer` and
uncontracted `inner` refuses with `.refuseUncontracted inner` (`Unknown`). -/
theorem uncontracted_inner_return_refused (env : Nat → ContractStatus)
    (outer inner : Nat) (commutes : Bool)
    (houter : env outer = .contracted) (hinner : env inner = .uncontracted) :
    composeAt .returnPos env (.call outer (.call inner .plain)) commutes =
      .refuseUncontracted inner ∧
    verdictOf (composeAt .returnPos env (.call outer (.call inner .plain)) commutes) =
      .unknown := by
  simp [composeAt, checkTree, houter, hinner, verdictOf]

/-- Deeply nested call: `outer(mid(inner(x)))` where `outer` and `mid` are
contracted and only the innermost callee `inner` is uncontracted refuses
fail-closed (`Unknown`) at every position. -/
theorem deeply_nested_innermost_uncontracted_refused (pos : Position)
    (env : Nat → ContractStatus) (outer mid inner : Nat) (commutes : Bool)
    (houter : env outer = .contracted)
    (hmid : env mid = .contracted)
    (hinner : env inner = .uncontracted) :
    composeAt pos env (.call outer (.call mid (.call inner .plain))) commutes =
      .refuseUncontracted inner ∧
    verdictOf (composeAt pos env (.call outer (.call mid (.call inner .plain))) commutes) =
      .unknown := by
  simp [composeAt, checkTree, houter, hmid, hinner, verdictOf]

/-- Sibling nested calls: `outer(a(x), b(y))` where `outer` and `a` are
contracted and sibling `b` is uncontracted refuses fail-closed (`Unknown`). -/
theorem sibling_uncontracted_refused (pos : Position)
    (env : Nat → ContractStatus) (outer a b : Nat) (commutes : Bool)
    (houter : env outer = .contracted)
    (ha : env a = .contracted)
    (hb : env b = .uncontracted) :
    composeAt pos env (.call outer (.pair (.call a .plain) (.call b .plain))) commutes =
      .refuseUncontracted b ∧
    verdictOf (composeAt pos env (.call outer (.pair (.call a .plain) (.call b .plain))) commutes) =
      .unknown := by
  simp [composeAt, checkTree, houter, ha, hb, verdictOf]

/-- Positive control: `outer(inner(x))` where both `outer` and `inner` have
composable contracts in force and footprints commute is admitted (`Safe`). -/
theorem contracted_nested_call_admitted (pos : Position)
    (env : Nat → ContractStatus) (outer inner : Nat)
    (houter : env outer = .contracted) (hinner : env inner = .contracted) :
    composeAt pos env (.call outer (.call inner .plain)) true = .admit ∧
    verdictOf (composeAt pos env (.call outer (.call inner .plain)) true) = .safe := by
  simp [composeAt, checkTree, houter, hinner, verdictOf]

/-- Fail-closed monotonicity: withdrawing a contract from callee `k` never
flips a refused tree to `.admit`. -/
theorem withdrawing_contract_never_admits (env : Nat → ContractStatus) (k : Nat)
    (t : CallTree)
    (h : checkTree (fun c => if c = k then .uncontracted else env c) t = .admit) :
    checkTree env t = .admit := by
  rw [checkTree_admit_iff_all_contracted] at h ⊢
  intro c hc
  have h' := h c hc
  by_cases hck : c = k
  · simp [hck] at h'
  · simp [hck] at h'
    exact h'

/-- Alignment with `QCore.NestedCallEffects.admits`: the `uncontractedCallee`
form is never admitted. -/
theorem form_uncontracted_never_admitted :
    QCore.NestedCallEffects.admits .uncontractedCallee = false := rfl

end QCore.UncontractedInnerCallees

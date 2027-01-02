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

import QCore.BoundUntrackedStoreAndAddress

/-!
# Bound-root path-refused boundary
(card CG10-BOUND-ROOT-PATH-REFUSED, gateway rules 11d / 118)

Formalizes the fail-closed path-refusal boundary implemented across
`crates/qcore-c-gateway/src/bound_untracked.rs` (`decide`),
`crates/qcore-c-gateway/src/bound_untracked_store_address.rs` (`premise_holds`,
`admit_scalar_store`, `admit_borrowed_address`),
`crates/qcore-c-gateway/src/legacy_bound_untracked.rs` (`premise`),
`crates/qcore-c-gateway/src/legacy_bound_untracked_store_address.rs`
(`scalar_member_store_admitted`, `borrowed_member_address_admitted`), and
`crates/qcore-c-gateway/src/legacy_transfer.rs` (`AbstractState::unmodeled`,
`AbstractState::join`, `is_path_poisoning`).

A typed-place root that the body may bind (`bound_untracked_roots`) must stay
refused (`Unknown`, never `Safe`) on any path after an earlier refusal —
including:

1. an **uncontracted / unmodeled call** on the same path;
2. a **refused indirect write** (pointer store or unresolved scalar write) on
   the same path;
3. an **unknown-alias / unresolved-identity step** on the same path;
4. a **branch-joined path** where at least one incoming arm passed a refusal
   (`unmodeled` joined by disjunction);
5. a **rebind through a refused expression** (e.g. an uncontracted call result
   or refused indirect read), even if a later statement rebinds the root to a
   clean non-null borrowed contract call.

Positive control: an eligible bound root initialized from a non-null borrowed
contract call with no intervening refusal (including across clean borrowed calls
or a branch join where neither arm is refused) satisfies the premise and
certifies `Safe`.
-/

namespace QCore.BoundRootPathRefused

open QCore.IndirectScalarAccess (Binding Derivation)
open QCore.IndirectChainAccess (Owner)
open QCore.BoundUntracked (BindingClass Premise State Obligation premise bindingClass holds asks rootOwner resolves)
open QCore.BoundUntrackedStoreAndAddress (StoreKind CallPosition AddressShape premiseHolds admitScalarStore admitBorrowedAddress)

/-! ## Verdict model -/

/-- Gateway verdict for a path-refusal access obligation. -/
inductive AccessVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Path events relevant to the bound-untracked path-refusal boundary. -/
inductive PathEvent where
  /-- Call to an uncontracted / unmodeled callee on the path. -/
  | uncontractedCall
  /-- Refused indirect write (e.g., pointer member store or unresolved write). -/
  | refusedIndirectWrite
  /-- Unknown-alias / unresolved-identity diagnostic on the path. -/
  | unknownAliasStep
  /-- Rebinding the bound root through a refused expression. -/
  | refusedRebindExpr
  /-- Clean `Borrowed`-position call (preserves binding and `unmodeled`). -/
  | borrowedCall
  /-- Clean rebind from a non-null borrowed contract call (`resource_return_none`). -/
  | rebindBorrowedNonNull
  /-- Clean rebind from a null-checked derived borrowed contract call. -/
  | rebindDerivedNullChecked
  /-- Custody-neutral modeled step. -/
  | noOp
  deriving DecidableEq, Repr

/-- Whether an event is one of the path-poisoning refusal triggers. -/
def isRefusalEvent : PathEvent → Bool
  | .uncontractedCall => true
  | .refusedIndirectWrite => true
  | .unknownAliasStep => true
  | .refusedRebindExpr => true
  | .borrowedCall => false
  | .rebindBorrowedNonNull => false
  | .rebindDerivedNullChecked => false
  | .noOp => false

/-- Per-path abstract frame for one eligible bound-untracked root. -/
structure PathFrame where
  binding : BindingClass
  rooted : Bool
  unmodeled : Bool
  widened : Bool
  deriving DecidableEq, Repr

/-- Clean initial frame for an eligible root initialized from a non-null
borrowed contract call (`BindingClass.absent`, no rooted place, not refused,
not widened). -/
def cleanStart : PathFrame :=
  { binding := .absent, rooted := false, unmodeled := false, widened := false }

/-- Abstract transfer of one `PathEvent` on `PathFrame`.
Mirrors `legacy_transfer.rs`: `state.unmodeled` is monotone (only set to `true`,
never cleared), and `is_path_poisoning` sets `unmodeled := true` on every
refusal. -/
def stepPath (s : PathFrame) : PathEvent → PathFrame
  | .uncontractedCall => { s with unmodeled := true }
  | .refusedIndirectWrite => { s with unmodeled := true }
  | .unknownAliasStep => { s with unmodeled := true }
  | .refusedRebindExpr => { s with binding := .unresolved, unmodeled := true }
  | .borrowedCall => s
  | .rebindBorrowedNonNull => { s with binding := .absent }
  | .rebindDerivedNullChecked => { s with binding := .targetFree }
  | .noOp => s

/-- Execute a sequence of events along one CFG path. -/
def runPath (s : PathFrame) : List PathEvent → PathFrame
  | [] => s
  | e :: rest => runPath (stepPath s e) rest

/-- Conservative join of two binding classes at a CFG merge point. -/
def joinBinding : BindingClass → BindingClass → BindingClass
  | .absent, .absent => .absent
  | .targetFree, .targetFree => .targetFree
  | .tracked, _ | _, .tracked => .tracked
  | .nullable, _ | _, .nullable => .nullable
  | _, _ => .unresolved

/-- Branch join (`AbstractState::join`): `unmodeled`, `rooted`, and `widened`
join by disjunction. -/
def joinPath (a b : PathFrame) : PathFrame :=
  { binding := joinBinding a.binding b.binding
  , rooted := a.rooted || b.rooted
  , unmodeled := a.unmodeled || b.unmodeled
  , widened := a.widened || b.widened }

/-- Rule 11d premise evaluated on `PathFrame` for an eligible root. -/
def framePremise (s : PathFrame) : Premise :=
  premise true s.binding s.rooted s.unmodeled

/-- Rule 118 premise evaluated on `PathFrame` for an eligible root. -/
def framePremiseHolds (s : PathFrame) : Bool :=
  premiseHolds true s.binding s.rooted s.unmodeled s.widened

/-- Verdict for accessing an eligible bound-untracked root in `PathFrame`. -/
def frameVerdict (s : PathFrame) : AccessVerdict :=
  if framePremiseHolds s then .safe else .unknown

/-! ## Monotonicity and stickiness of `unmodeled` -/

/-- `unmodeled` is monotone under every path event (no event clears it). -/
theorem unmodeled_monotone_step (s : PathFrame) (e : PathEvent)
    (h : s.unmodeled = true) :
    (stepPath s e).unmodeled = true := by
  cases e <;> simp [stepPath, h]

/-- Once `unmodeled` is set, every later suffix of events preserves it. -/
theorem unmodeled_monotone_run (rest : List PathEvent) (s : PathFrame)
    (h : s.unmodeled = true) :
    (runPath s rest).unmodeled = true := by
  induction rest generalizing s with
  | nil => exact h
  | cons e es ih => exact ih (stepPath s e) (unmodeled_monotone_step s e h)

/-- Every refusal event sets `unmodeled = true`. -/
theorem refusal_event_sets_unmodeled (s : PathFrame) (e : PathEvent)
    (he : isRefusalEvent e = true) :
    (stepPath s e).unmodeled = true := by
  cases e <;> simp_all [isRefusalEvent, stepPath]

/-- Branch join preserves `unmodeled = true` from either incoming arm. -/
theorem joinPath_preserves_unmodeled (a b : PathFrame)
    (h : a.unmodeled = true ∨ b.unmodeled = true) :
    (joinPath a b).unmodeled = true := by
  rcases h with h | h <;> simp [joinPath, h]

/-! ## Universal fail-closed refusal when `unmodeled = true` -/

/-- When `unmodeled = true`, rule 11d's `premise` never holds, rule 118's
`admitScalarStore` and `admitBorrowedAddress` are both `false`, and
`frameVerdict` is `.unknown` (never `.safe`). -/
theorem unmodeled_refuses_all_positions (s : PathFrame)
    (h : s.unmodeled = true)
    (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    framePremise s ≠ .holds ∧
      framePremiseHolds s = false ∧
      admitScalarStore k true s.binding s.rooted s.unmodeled s.widened = false ∧
      admitBorrowedAddress p sh true s.binding s.rooted s.unmodeled s.widened = false ∧
      frameVerdict s = .unknown := by
  have h118 :=
    QCore.BoundUntrackedStoreAndAddress.widened_rooted_refused_or_ineligible_never_admitted
      k p sh true s.binding s.rooted s.unmodeled s.widened (Or.inr (Or.inr (Or.inl h)))
  have hp : framePremise s ≠ .holds := by
    cases hb : s.binding <;> cases hr : s.rooted <;> simp [framePremise, premise, hb, hr, h]
  have hph : framePremiseHolds s = false := by
    cases hb : s.binding <;> cases hr : s.rooted <;> cases hw : s.widened <;>
      simp [framePremiseHolds, premiseHolds, premise, hb, hr, hw, h]
  exact ⟨hp, hph, h118.1, h118.2, by simp [frameVerdict, hph]⟩

/-! ## Negative controls: all four path-refusal scenarios -/

/-- Negative control 1: an uncontracted call on the path refuses every
subsequent access (even after a later clean rebind). -/
theorem uncontracted_call_refuses_later_access (s : PathFrame) (rest : List PathEvent)
    (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    let s' := runPath (stepPath s .uncontractedCall) rest
    framePremise s' ≠ .holds ∧
      admitScalarStore k true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      admitBorrowedAddress p sh true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      frameVerdict s' = .unknown := by
  intro s'
  have hu : s'.unmodeled = true :=
    unmodeled_monotone_run rest (stepPath s .uncontractedCall) rfl
  have hall := unmodeled_refuses_all_positions s' hu k p sh
  exact ⟨hall.1, hall.2.2.1, hall.2.2.2.1, hall.2.2.2.2⟩

/-- Negative control 2: a refused indirect write on the path refuses every
subsequent access. -/
theorem refused_indirect_write_refuses_later_access (s : PathFrame) (rest : List PathEvent)
    (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    let s' := runPath (stepPath s .refusedIndirectWrite) rest
    framePremise s' ≠ .holds ∧
      admitScalarStore k true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      admitBorrowedAddress p sh true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      frameVerdict s' = .unknown := by
  intro s'
  have hu : s'.unmodeled = true :=
    unmodeled_monotone_run rest (stepPath s .refusedIndirectWrite) rfl
  have hall := unmodeled_refuses_all_positions s' hu k p sh
  exact ⟨hall.1, hall.2.2.1, hall.2.2.2.1, hall.2.2.2.2⟩

/-- Negative control 2b: an unknown-alias step on the path refuses every
subsequent access. -/
theorem unknown_alias_step_refuses_later_access (s : PathFrame) (rest : List PathEvent)
    (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    let s' := runPath (stepPath s .unknownAliasStep) rest
    framePremise s' ≠ .holds ∧
      admitScalarStore k true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      admitBorrowedAddress p sh true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      frameVerdict s' = .unknown := by
  intro s'
  have hu : s'.unmodeled = true :=
    unmodeled_monotone_run rest (stepPath s .unknownAliasStep) rfl
  have hall := unmodeled_refuses_all_positions s' hu k p sh
  exact ⟨hall.1, hall.2.2.1, hall.2.2.2.1, hall.2.2.2.2⟩

/-- Negative control 3: a branch-joined path where either incoming arm had a
refusal refuses every access at or after the join. -/
theorem branch_join_with_refused_arm_refuses_later_access
    (a b : PathFrame) (h : a.unmodeled = true ∨ b.unmodeled = true)
    (rest : List PathEvent) (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    let s' := runPath (joinPath a b) rest
    framePremise s' ≠ .holds ∧
      admitScalarStore k true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      admitBorrowedAddress p sh true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      frameVerdict s' = .unknown := by
  intro s'
  have hu : s'.unmodeled = true :=
    unmodeled_monotone_run rest (joinPath a b) (joinPath_preserves_unmodeled a b h)
  have hall := unmodeled_refuses_all_positions s' hu k p sh
  exact ⟨hall.1, hall.2.2.1, hall.2.2.2.1, hall.2.2.2.2⟩

/-- Negative control 4: rebinding the root through a refused expression refuses
both immediately (binding becomes `.unresolved` and `unmodeled = true`) and
after any later clean rebind. -/
theorem rebind_through_refused_expr_refuses_later_access (s : PathFrame) (rest : List PathEvent)
    (k : StoreKind) (p : CallPosition) (sh : AddressShape) :
    let s0 := stepPath s .refusedRebindExpr
    let s' := runPath s0 rest
    s0.binding = .unresolved ∧
      s0.unmodeled = true ∧
      framePremise s' ≠ .holds ∧
      admitScalarStore k true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      admitBorrowedAddress p sh true s'.binding s'.rooted s'.unmodeled s'.widened = false ∧
      frameVerdict s' = .unknown := by
  intro s0 s'
  have hu : s'.unmodeled = true := unmodeled_monotone_run rest s0 rfl
  have hall := unmodeled_refuses_all_positions s' hu k p sh
  exact ⟨rfl, rfl, hall.1, hall.2.2.1, hall.2.2.2.1, hall.2.2.2.2⟩

/-! ## Chain-access (`IndirectChainAccess` / `BoundUntracked.State`) refusal -/

/-- On a refused path (`s.facts.refused = true`), an unbound bound-untracked
root (`rootNeverBound = false`, `binding = none`) never resolves in
`chain_owner`. -/
theorem path_refused_refuses_absent_chain_root
    (s : State) (c : Obligation)
    (hd : c.base.dereferencedRoot = true)
    (hn : c.base.rootNeverBound = false)
    (hb : s.chain.base.binding c.base.root = none)
    (hf : s.facts.refused = true) :
    rootOwner s c = none ∧ resolves s c = false := by
  have hh : holds s c.base.root = false := by
    cases hr : s.facts.rooted c.base.root <;> simp [holds, hb, bindingClass, hr, hf, premise]
  have ho : rootOwner s c = none := by
    simp [rootOwner, asks, hh, IndirectChainAccess.rootOwner, hd, hn, hb]
  exact ⟨ho, by simp [resolves, ho]⟩

/-- On a refused path (`s.facts.refused = true`), a non-null target-free
bound-untracked root (`rootNeverBound = false`, `binding = some ⟨[], true, false, d⟩`)
never resolves in `chain_owner`. -/
theorem path_refused_refuses_target_free_chain_root
    (s : State) (c : Obligation) (d : Derivation)
    (hd : c.base.dereferencedRoot = true)
    (hn : c.base.rootNeverBound = false)
    (hb : s.chain.base.binding c.base.root = some ⟨[], true, false, d⟩)
    (hf : s.facts.refused = true) :
    rootOwner s c = none ∧ resolves s c = false := by
  have hh : holds s c.base.root = false := by
    cases hw : s.facts.widened <;> cases hr : s.facts.rooted c.base.root <;>
      cases d <;> simp [holds, hb, bindingClass, hw, hr, hf, premise]
  have ho : rootOwner s c = none := by
    simp [rootOwner, asks, hh, IndirectChainAccess.rootOwner, hd, hn, hb]
  exact ⟨ho, by simp [resolves, ho]⟩

/-! ## Positive control: clean non-null borrowed root certifies `Safe` -/

/-- Positive control: a bound root initialized from a non-null borrowed contract
call with no intervening refusal satisfies rule 11d (`Premise.holds`), admits
rule 118 scalar stores and single-hop borrowed member addresses, and certifies
`Safe`. -/
theorem clean_borrowed_root_certifies_safe :
    let s := runPath cleanStart [.rebindBorrowedNonNull, .borrowedCall]
    s.unmodeled = false ∧
      framePremise s = .holds ∧
      admitScalarStore .scalar true s.binding s.rooted s.unmodeled s.widened = true ∧
      admitBorrowedAddress .borrowed .singleHopArrow true s.binding s.rooted s.unmodeled s.widened = true ∧
      frameVerdict s = .safe := by
  decide

/-- Positive control (branch join): joining two clean unrefused arms preserves
`unmodeled = false` and certifies `Safe`. -/
theorem clean_branch_join_certifies_safe :
    let arm1 := runPath cleanStart [.rebindBorrowedNonNull, .borrowedCall]
    let arm2 := runPath cleanStart [.rebindBorrowedNonNull, .noOp]
    let joined := joinPath arm1 arm2
    joined.unmodeled = false ∧
      framePremise joined = .holds ∧
      frameVerdict joined = .safe := by
  decide

/-! ## Function-level sticky verdict composition -/

/-- Join of two verdicts: `safe < unknown < unsafe_`. -/
def joinVerdict : AccessVerdict → AccessVerdict → AccessVerdict
  | .safe, v => v
  | .unknown, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | .unsafe_, _ => .unsafe_

/-- Function verdict across a list of access frames. -/
def functionVerdict (frames : List PathFrame) : AccessVerdict :=
  frames.foldl (fun acc f => joinVerdict acc (frameVerdict f)) .safe

theorem joinVerdict_non_safe_left (a b : AccessVerdict) (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem joinVerdict_non_safe_right (a b : AccessVerdict) (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  cases a <;> cases b <;> simp_all [joinVerdict]

theorem foldl_joinVerdict_non_safe (acc : AccessVerdict) (xs : List PathFrame)
    (h : acc ≠ .safe) :
    xs.foldl (fun a f => joinVerdict a (frameVerdict f)) acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact h
  | cons x rest ih =>
      simp only [List.foldl_cons]
      exact ih (joinVerdict acc (frameVerdict x)) (joinVerdict_non_safe_left acc _ h)

/-- If any bound-root access in a function occurs on a refused path
(`f.unmodeled = true`), the function verdict is never `Safe`. -/
theorem functionVerdict_refuses_on_any_refused_path (xs : List PathFrame) (f : PathFrame)
    (hmem : f ∈ xs) (href : f.unmodeled = true) :
    functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  suffices ∀ acc, xs.foldl (fun a s => joinVerdict a (frameVerdict s)) acc ≠ .safe from this .safe
  induction xs with
  | nil => cases hmem
  | cons x rest ih =>
      intro acc
      simp only [List.foldl_cons]
      rcases List.mem_cons.mp hmem with rfl | hrest
      · have hfv : frameVerdict f = .unknown :=
          (unmodeled_refuses_all_positions f href .scalar .borrowed .singleHopArrow).2.2.2.2
        have hne : frameVerdict f ≠ .safe := by simp [hfv]
        exact foldl_joinVerdict_non_safe _ rest (joinVerdict_non_safe_right acc _ hne)
      · exact ih hrest (joinVerdict acc (frameVerdict x))

end QCore.BoundRootPathRefused

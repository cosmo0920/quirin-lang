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

import QCore.VerdictSemigroup

/-!
# Order-independent partial linking for function fragments

Card **FRAGMENT-PARTIAL-LINK** (`crates/qcore-c-gateway/src/fragment_partial_link.rs`
and `crates/qcore-c-gateway/src/function_linker.rs`).

## Model

* **Waiting obligation states** (`ObligationState`):
  `undefined` → `resolved` → `discharged`, or fail-closed `refused`.
* **Symbol bindings** (`SymbolBinding`):
  only `external` may resolve cross-unit obligations; `internal`, `weak`, and
  `common` definitions refuse fail-closed and never discharge an obligation.
* **Order-independent partial link** (`PartialLinkResult`, `merge_partial_links`):
  commutative, associative, and idempotent merge of symbol definition tables and
  the open-world `openPlugins` flag. Identical definitions merge idempotently;
  duplicate definitions with differing unit, signature/type, layout, target, or
  discharge status collapse to `refused`, which is absorbing under merge.
* **Main soundness theorem** (`linkedRowVerdict`):
  over the four-value verdict lattice `QCore.VerdictSemigroup.V`
  (`safe < pending < unknown < provisionalUnsafe`, §L21.2), a linked `safe`
  verdict requires:
  1. every non-obligation part of the row already `safe`
     (`nonObligationVerdict = .safe`),
  2. the relinked analysis verdict `safe` (`relinkedVerdict = .safe`), and
  3. every waiting obligation `discharged` (under a closed world
     `openPlugins = false` whenever waiting obligations exist).
  All other rows retain the conservative join `Safe < Pending < Unknown < Unsafe`.
-/

namespace QCore.FragmentPartialLink

open QCore.VerdictSemigroup
open QCore.VerdictSemigroup.V

/-- Linker-style binding of a defined function symbol.
Only `external` may resolve cross-unit obligations. -/
inductive SymbolBinding where
  | external
  | internal
  | weak
  | common
  deriving DecidableEq, Repr

/-- Lifecycle state of a named waiting obligation for a function symbol. -/
inductive ObligationState where
  | undefined
  | resolved
  | discharged
  | refused
  deriving DecidableEq, Repr

/-- Whether an obligation state is `discharged`. -/
def ObligationState.isDischarged : ObligationState → Bool
  | .discharged => true
  | _ => false

/-- Returns `true` iff every obligation in the list is `discharged`. -/
def allDischarged : List ObligationState → Bool
  | [] => true
  | o :: rest => o.isDischarged && allDischarged rest

theorem allDischarged_iff (obs : List ObligationState) :
    allDischarged obs = true ↔ ∀ o ∈ obs, o = .discharged := by
  induction obs with
  | nil =>
    simp [allDischarged]
  | cons hd tl ih =>
    cases hd <;> simp [allDischarged, ObligationState.isDischarged, ih]

theorem allDischarged_false_of_mem_ne {obs : List ObligationState} {o : ObligationState}
    (hmem : o ∈ obs) (hne : o ≠ .discharged) :
    allDischarged obs = false := by
  cases h : allDischarged obs with
  | false => rfl
  | true =>
    exfalso
    exact hne ((allDischarged_iff obs).mp h o hmem)

/-- Definition table entry for one function symbol in a partial link. -/
inductive DefEntry where
  | absent
  | unique (unitId sigId layoutId targetId : Nat) (discharges : Bool)
  | refused
  deriving DecidableEq, Repr

/-- Ingest a candidate function definition according to its linker binding.
Non-`external` bindings (`internal`, `weak`, `common`) refuse fail-closed. -/
def ingestDef (binding : SymbolBinding) (unitId sigId layoutId targetId : Nat)
    (discharges : Bool) : DefEntry :=
  match binding with
  | .external => .unique unitId sigId layoutId targetId discharges
  | .internal | .weak | .common => .refused

/-- Order-independent merge of two definition entries for the same symbol.
Identical `unique` definitions are idempotent; any differing pair collapses to
the absorbing `refused` state. -/
def mergeDefEntry : DefEntry → DefEntry → DefEntry
  | .absent, d => d
  | d, .absent => d
  | .refused, _ => .refused
  | _, .refused => .refused
  | .unique u1 s1 l1 t1 d1, .unique u2 s2 l2 t2 d2 =>
      if u1 = u2 ∧ s1 = s2 ∧ l1 = l2 ∧ t1 = t2 ∧ d1 = d2 then
        .unique u1 s1 l1 t1 d1
      else
        .refused

theorem mergeDefEntry_comm (a b : DefEntry) :
    mergeDefEntry a b = mergeDefEntry b a := by
  cases a with
  | absent => cases b <;> rfl
  | refused => cases b <;> rfl
  | unique u1 s1 l1 t1 d1 =>
    cases b with
    | absent => rfl
    | refused => rfl
    | unique u2 s2 l2 t2 d2 =>
      simp only [mergeDefEntry]
      by_cases h : u1 = u2 ∧ s1 = s2 ∧ l1 = l2 ∧ t1 = t2 ∧ d1 = d2
      · rcases h with ⟨rfl, rfl, rfl, rfl, rfl⟩
        simp
      · have h' : ¬(u2 = u1 ∧ s2 = s1 ∧ l2 = l1 ∧ t2 = t1 ∧ d2 = d1) := by
          intro ⟨hu, hs, hl, ht, hd⟩
          exact h ⟨hu.symm, hs.symm, hl.symm, ht.symm, hd.symm⟩
        simp [h, h']

theorem mergeDefEntry_absent_left (a : DefEntry) :
    mergeDefEntry .absent a = a := by
  cases a <;> rfl

theorem mergeDefEntry_absent_right (a : DefEntry) :
    mergeDefEntry a .absent = a := by
  cases a <;> rfl

theorem mergeDefEntry_refused_left (a : DefEntry) :
    mergeDefEntry .refused a = .refused := by
  cases a <;> rfl

theorem mergeDefEntry_refused_right (a : DefEntry) :
    mergeDefEntry a .refused = .refused := by
  cases a <;> rfl

theorem mergeDefEntry_assoc (a b c : DefEntry) :
    mergeDefEntry (mergeDefEntry a b) c = mergeDefEntry a (mergeDefEntry b c) := by
  cases a with
  | absent =>
    simp [mergeDefEntry_absent_left]
  | refused =>
    simp [mergeDefEntry_refused_left]
  | unique u1 s1 l1 t1 d1 =>
    cases b with
    | absent => simp [mergeDefEntry_absent_left, mergeDefEntry_absent_right]
    | refused => simp [mergeDefEntry_refused_left, mergeDefEntry_refused_right]
    | unique u2 s2 l2 t2 d2 =>
      cases c with
      | absent => simp [mergeDefEntry_absent_right]
      | refused => simp [mergeDefEntry_refused_right]
      | unique u3 s3 l3 t3 d3 =>
        by_cases h12 : u1 = u2 ∧ s1 = s2 ∧ l1 = l2 ∧ t1 = t2 ∧ d1 = d2
        · rcases h12 with ⟨rfl, rfl, rfl, rfl, rfl⟩
          by_cases h23 : u1 = u3 ∧ s1 = s3 ∧ l1 = l3 ∧ t1 = t3 ∧ d1 = d3
          · rcases h23 with ⟨rfl, rfl, rfl, rfl, rfl⟩
            simp [mergeDefEntry]
          · simp [mergeDefEntry, h23]
        · by_cases h23 : u2 = u3 ∧ s2 = s3 ∧ l2 = l3 ∧ t2 = t3 ∧ d2 = d3
          · rcases h23 with ⟨rfl, rfl, rfl, rfl, rfl⟩
            simp [mergeDefEntry, h12]
          · simp [mergeDefEntry, h12, h23]

theorem mergeDefEntry_idem (a : DefEntry) :
    mergeDefEntry a a = a := by
  cases a with
  | absent => rfl
  | refused => rfl
  | unique u s l t d => simp [mergeDefEntry]

/-- An `ld -r`-style partial link result mapping function symbol IDs to their
merged definition state plus the open-world `openPlugins` flag. -/
structure PartialLinkResult where
  defs : Nat → DefEntry
  openPlugins : Bool

/-- Order-independent merge of two `PartialLinkResult`s. -/
def merge_partial_links (a b : PartialLinkResult) : PartialLinkResult :=
  { defs := fun s => mergeDefEntry (a.defs s) (b.defs s)
    openPlugins := a.openPlugins || b.openPlugins }

theorem merge_partial_links_comm (a b : PartialLinkResult) :
    merge_partial_links a b = merge_partial_links b a := by
  cases a with
  | mk da oa =>
    cases b with
    | mk db ob =>
      simp only [merge_partial_links, PartialLinkResult.mk.injEq]
      constructor
      · funext s
        exact mergeDefEntry_comm (da s) (db s)
      · exact Bool.or_comm oa ob

theorem merge_partial_links_assoc (a b c : PartialLinkResult) :
    merge_partial_links (merge_partial_links a b) c =
      merge_partial_links a (merge_partial_links b c) := by
  cases a with
  | mk da oa =>
    cases b with
    | mk db ob =>
      cases c with
      | mk dc oc =>
        simp only [merge_partial_links, PartialLinkResult.mk.injEq]
        constructor
        · funext s
          exact mergeDefEntry_assoc (da s) (db s) (dc s)
        · exact Bool.or_assoc oa ob oc

theorem merge_partial_links_idem (a : PartialLinkResult) :
    merge_partial_links a a = a := by
  cases a with
  | mk da oa =>
    simp only [merge_partial_links, PartialLinkResult.mk.injEq]
    constructor
    · funext s
      exact mergeDefEntry_idem (da s)
    · cases oa <;> rfl

theorem refusal_monotone_under_merge (a b : PartialLinkResult) (sym : Nat)
    (href : a.defs sym = .refused) :
    (merge_partial_links a b).defs sym = .refused := by
  simp [merge_partial_links, href, mergeDefEntry_refused_left]

/-- Specification of a named waiting obligation for a function symbol. -/
structure WaitingObligationSpec where
  sym : Nat
  expectedSig : Nat
  expectedLayout : Nat
  expectedTarget : Nat
  deriving DecidableEq, Repr

/-- Evaluate a waiting obligation against a `PartialLinkResult`.
Refused definitions always stay `refused`; `openPlugins` keeps non-refused
obligations `undefined`; signature, layout, or target mismatches refuse
fail-closed; a matching unique external definition moves to `discharged` iff
`discharges = true`, else `resolved`. -/
def evalObligation (ob : WaitingObligationSpec) (pl : PartialLinkResult) : ObligationState :=
  match pl.defs ob.sym with
  | .refused => .refused
  | .absent => .undefined
  | .unique _ sigId layoutId targetId discharges =>
      if pl.openPlugins then
        .undefined
      else if sigId = ob.expectedSig ∧ layoutId = ob.expectedLayout ∧
          targetId = ob.expectedTarget then
        if discharges then .discharged else .resolved
      else
        .refused

theorem weak_definition_refuses (ob : WaitingObligationSpec)
    (u s l t : Nat) (d openPlugins : Bool) :
    evalObligation ob
      { defs := fun _ => ingestDef .weak u s l t d, openPlugins := openPlugins } = .refused :=
  rfl

theorem common_definition_refuses (ob : WaitingObligationSpec)
    (u s l t : Nat) (d openPlugins : Bool) :
    evalObligation ob
      { defs := fun _ => ingestDef .common u s l t d, openPlugins := openPlugins } = .refused :=
  rfl

theorem internal_definition_refuses (ob : WaitingObligationSpec)
    (u s l t : Nat) (d openPlugins : Bool) :
    evalObligation ob
      { defs := fun _ => ingestDef .internal u s l t d, openPlugins := openPlugins } = .refused :=
  rfl

theorem duplicate_different_definition_refuses (ob : WaitingObligationSpec)
    (a b : PartialLinkResult)
    (u1 s1 l1 t1 u2 s2 l2 t2 : Nat) (d1 d2 : Bool)
    (ha : a.defs ob.sym = .unique u1 s1 l1 t1 d1)
    (hb : b.defs ob.sym = .unique u2 s2 l2 t2 d2)
    (hne : ¬(u1 = u2 ∧ s1 = s2 ∧ l1 = l2 ∧ t1 = t2 ∧ d1 = d2)) :
    evalObligation ob (merge_partial_links a b) = .refused := by
  simp [evalObligation, merge_partial_links, ha, hb, mergeDefEntry, hne]

theorem type_mismatch_refuses (ob : WaitingObligationSpec) (pl : PartialLinkResult)
    (u s l t : Nat) (d : Bool)
    (hdef : pl.defs ob.sym = .unique u s l t d)
    (hclosed : pl.openPlugins = false)
    (hne : s ≠ ob.expectedSig) :
    evalObligation ob pl = .refused := by
  simp [evalObligation, hdef, hclosed, hne]

theorem layout_mismatch_refuses (ob : WaitingObligationSpec) (pl : PartialLinkResult)
    (u s l t : Nat) (d : Bool)
    (hdef : pl.defs ob.sym = .unique u s l t d)
    (hclosed : pl.openPlugins = false)
    (hne : l ≠ ob.expectedLayout) :
    evalObligation ob pl = .refused := by
  simp [evalObligation, hdef, hclosed, hne]

theorem target_mismatch_refuses (ob : WaitingObligationSpec) (pl : PartialLinkResult)
    (u s l t : Nat) (d : Bool)
    (hdef : pl.defs ob.sym = .unique u s l t d)
    (hclosed : pl.openPlugins = false)
    (hne : t ≠ ob.expectedTarget) :
    evalObligation ob pl = .refused := by
  simp [evalObligation, hdef, hclosed, hne]

theorem resolved_without_discharge_is_not_discharged (ob : WaitingObligationSpec)
    (pl : PartialLinkResult) (u s l t : Nat)
    (hdef : pl.defs ob.sym = .unique u s l t false)
    (hclosed : pl.openPlugins = false)
    (hs : s = ob.expectedSig) (hl : l = ob.expectedLayout) (ht : t = ob.expectedTarget) :
    evalObligation ob pl = .resolved := by
  simp [evalObligation, hdef, hclosed, hs, hl, ht]

/-- Main row-verdict rule over the four-value verdict lattice
`Safe < Pending < Unknown < Unsafe` (`QCore.VerdictSemigroup.V`).
When there are waiting obligations, publishing the base join requires a closed
world (`!openPlugins`) and every waiting obligation `discharged`; otherwise the
row retains the conservative join with `unknown`. -/
def linkedRowVerdict (nonObligationVerdict relinkedVerdict : V)
    (obs : List ObligationState) (openPlugins : Bool) : V :=
  let base := V.join relinkedVerdict nonObligationVerdict
  if obs.isEmpty then
    base
  else if !openPlugins && allDischarged obs then
    base
  else
    V.join base .unknown

private theorem join_eq_safe_iff (a b : V) :
    V.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

private theorem join_unknown_ne_safe (a : V) :
    V.join a .unknown ≠ .safe := by
  cases a <;> decide

/-- Soundness biconditional: a linked `Safe` verdict holds iff the
non-obligation part of the row is `Safe`, the relinked analysis is `Safe`, and
either no waiting obligations exist or the world is closed and every waiting
obligation is `Discharged`. -/
theorem linked_safe_iff (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool) :
    linkedRowVerdict nonOb relinked obs openPlugins = .safe ↔
      nonOb = .safe ∧ relinked = .safe ∧
        (obs = [] ∨ (openPlugins = false ∧ ∀ o ∈ obs, o = .discharged)) := by
  cases obs with
  | nil =>
    simp [linkedRowVerdict, join_eq_safe_iff, and_comm]
  | cons hd tl =>
    simp only [linkedRowVerdict, List.isEmpty_cons, Bool.false_eq_true, ↓reduceIte,
      List.cons_ne_nil, false_or]
    by_cases hcond : (!openPlugins && allDischarged (hd :: tl)) = true
    · simp only [hcond, ↓reduceIte, join_eq_safe_iff]
      have ⟨hopen, hall⟩ : openPlugins = false ∧ allDischarged (hd :: tl) = true := by
        cases openPlugins <;> simp_all
      constructor
      · intro ⟨hr, hn⟩
        exact ⟨hn, hr, hopen, (allDischarged_iff _).mp hall⟩
      · intro ⟨hn, hr, _, _⟩
        exact ⟨hr, hn⟩
    · simp only [hcond]
      constructor
      · intro h
        exact absurd h (join_unknown_ne_safe _)
      · intro ⟨_, _, hopen, hall⟩
        have hallb : allDischarged (hd :: tl) = true := (allDischarged_iff _).mpr hall
        rw [hopen, hallb] at hcond
        exact absurd rfl hcond

/-- Main soundness theorem: a linked `Safe` verdict requires EVERY waiting
obligation to be `Discharged` AND `nonObligationVerdict = .safe` (and
`relinkedVerdict = .safe`). -/
theorem linked_safe_requires_all_discharged_and_safe_non_obligation
    (nonOb relinked : V) (obs : List ObligationState) (openPlugins : Bool)
    (hsafe : linkedRowVerdict nonOb relinked obs openPlugins = .safe) :
    nonOb = .safe ∧ relinked = .safe ∧ ∀ o ∈ obs, o = .discharged := by
  have ⟨hn, hr, hrest⟩ := (linked_safe_iff nonOb relinked obs openPlugins).mp hsafe
  refine ⟨hn, hr, ?_⟩
  rcases hrest with rfl | ⟨_, hall⟩
  · intro o hmem
    cases hmem
  · exact hall

/-- Conservative floor: `linkedRowVerdict` is always at least `nonObligationVerdict`
in the four-value verdict lattice `Safe < Pending < Unknown < Unsafe`. -/
theorem non_obligation_floor_preserved (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool) :
    nonOb.rank ≤ (linkedRowVerdict nonOb relinked obs openPlugins).rank := by
  unfold linkedRowVerdict
  split
  · exact le_join_right relinked nonOb
  · split
    · exact le_join_right relinked nonOb
    · exact Nat.le_trans (le_join_right relinked nonOb) (le_join_left _ .unknown)

/-- Conservative floor: `linkedRowVerdict` is always at least `relinkedVerdict`. -/
theorem relinked_floor_preserved (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool) :
    relinked.rank ≤ (linkedRowVerdict nonOb relinked obs openPlugins).rank := by
  unfold linkedRowVerdict
  split
  · exact le_join_left relinked nonOb
  · split
    · exact le_join_left relinked nonOb
    · exact Nat.le_trans (le_join_left relinked nonOb) (le_join_left _ .unknown)

/-- An `Unsafe` non-obligation verdict is never promoted or hidden. -/
theorem unsafe_never_promoted (relinked : V)
    (obs : List ObligationState) (openPlugins : Bool) :
    linkedRowVerdict .provisionalUnsafe relinked obs openPlugins = .provisionalUnsafe := by
  have hge := non_obligation_floor_preserved .provisionalUnsafe relinked obs openPlugins
  cases hv : linkedRowVerdict .provisionalUnsafe relinked obs openPlugins <;>
    simp_all [V.rank]

/-- Any non-`Safe` non-obligation verdict prevents a linked `Safe` verdict. -/
theorem non_safe_non_obligation_never_safe (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool)
    (hne : nonOb ≠ .safe) :
    linkedRowVerdict nonOb relinked obs openPlugins ≠ .safe := by
  intro hsafe
  exact hne (linked_safe_requires_all_discharged_and_safe_non_obligation
    nonOb relinked obs openPlugins hsafe).1

/-- Any undischarged obligation (`undefined`, `resolved`, or `refused`) keeps
the conservative join with `unknown`. -/
theorem undischarged_obligation_keeps_unknown_floor (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool)
    (o : ObligationState) (hmem : o ∈ obs) (hne : o ≠ .discharged) :
    linkedRowVerdict nonOb relinked obs openPlugins =
      V.join (V.join relinked nonOb) .unknown := by
  cases obs with
  | nil => cases hmem
  | cons hd tl =>
    have hfalse : allDischarged (hd :: tl) = false :=
      allDischarged_false_of_mem_ne hmem hne
    simp [linkedRowVerdict, hfalse]

/-- Any undischarged obligation prevents a linked `Safe` verdict. -/
theorem undischarged_obligation_never_safe (nonOb relinked : V)
    (obs : List ObligationState) (openPlugins : Bool)
    (o : ObligationState) (hmem : o ∈ obs) (hne : o ≠ .discharged) :
    linkedRowVerdict nonOb relinked obs openPlugins ≠ .safe := by
  rw [undischarged_obligation_keeps_unknown_floor nonOb relinked obs openPlugins o hmem hne]
  exact join_unknown_ne_safe _

/-- Open runtime plugins prevent a linked `Safe` verdict whenever any waiting
obligation exists. -/
theorem open_plugins_with_waiting_never_safe (nonOb relinked : V)
    (obs : List ObligationState) (hnonempty : obs ≠ []) :
    linkedRowVerdict nonOb relinked obs true ≠ .safe := by
  cases obs with
  | nil => exact absurd rfl hnonempty
  | cons hd tl =>
    simp [linkedRowVerdict]
    exact join_unknown_ne_safe _

end QCore.FragmentPartialLink

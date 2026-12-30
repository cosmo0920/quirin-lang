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

import Init.Data.List.Lemmas
import QCore.KeyedRemovedSelection

/-!
# Checked comparator effects for keyed lookup (card KEYED-LOOKUP-COMPARATOR-EFFECTS)

Abstract model of the comparator-effect gate in `rule-33-removed-selection` and
`legacy_selection.rs` for `get_object_item`'s two loop-condition comparators
(`strcmp` and `case_insensitive_strcmp` in cJSON).

Each comparator identifier matched by `legacy_lookup::read_keyed` must be
discharged by one of two fail-closed routes:
1. **Declaration route** (`acceptComparatorDeclaration`): an in-force contract
   whose arguments are all `Borrowed`, whose result is scalar (`None`), and
   which carries no container, link, write, retaining, lifetime, guarded, or
   relational effect.
2. **Checked-body route** (`acceptComparatorBody`): a same-unit definition that
   runs this body (no external-linkage `inline`), takes two `const [unsigned]
   char *` parameters and returns `int`, performs no heap/struct/global store,
   and makes only non-recursive direct calls to declared pure helpers.

Any uncontracted external comparator, or any comparator that mutates, releases,
or retains, is refused fail-closed. When both comparators are chain-preserving,
the keyed lookup scan leaves the parent's `child`/`next` chain and live set
unchanged and returns either `none` or a member of the chain.
-/
namespace QCore.KeyedLookupComparatorEffects

open QCore.KeyedRemovedSelection (KeyedEntry)

/-- Facts for admitting a comparator (or helper called by a comparator body)
through an in-force pure declaration.
Shared with `rule_33_removed_selection::ComparatorDeclarationFacts`. -/
structure ComparatorDeclarationFacts where
  inForce : Bool
  allArgsBorrowed : Bool
  scalarResult : Bool
  noContainerOrGlobalEffect : Bool
deriving DecidableEq, Repr

/-- `rule_33_removed_selection::accept_comparator_declaration`. -/
def acceptComparatorDeclaration (f : ComparatorDeclarationFacts) : Bool :=
  f.inForce && f.allArgsBorrowed && f.scalarResult && f.noContainerOrGlobalEffect

theorem accept_declaration_needs_every_fact (f : ComparatorDeclarationFacts) :
    acceptComparatorDeclaration f = true ↔
      f.inForce = true ∧ f.allArgsBorrowed = true ∧
      f.scalarResult = true ∧ f.noContainerOrGlobalEffect = true := by
  cases f
  simp [acceptComparatorDeclaration, Bool.and_eq_true, and_assoc]

/-- Facts for admitting a same-unit comparator through its checked body.
Shared with `rule_33_removed_selection::ComparatorBodyFacts`. -/
structure ComparatorBodyFacts where
  runsThisBody : Bool
  constCharPtrParamsAndIntReturn : Bool
  noHeapOrGlobalWrite : Bool
  allCallsPureDeclared : Bool
deriving DecidableEq, Repr

/-- `rule_33_removed_selection::accept_comparator_body`. -/
def acceptComparatorBody (f : ComparatorBodyFacts) : Bool :=
  f.runsThisBody && f.constCharPtrParamsAndIntReturn &&
    f.noHeapOrGlobalWrite && f.allCallsPureDeclared

theorem accept_body_needs_every_fact (f : ComparatorBodyFacts) :
    acceptComparatorBody f = true ↔
      f.runsThisBody = true ∧ f.constCharPtrParamsAndIntReturn = true ∧
      f.noHeapOrGlobalWrite = true ∧ f.allCallsPureDeclared = true := by
  cases f
  simp [acceptComparatorBody, Bool.and_eq_true, and_assoc]

/-- Combined evidence for one comparator identifier.
Shared with `rule_33_removed_selection::ComparatorEvidence`. -/
structure ComparatorEvidence where
  decl : ComparatorDeclarationFacts
  body : ComparatorBodyFacts
deriving DecidableEq, Repr

/-- `rule_33_removed_selection::accept_comparator`. -/
def acceptComparator (e : ComparatorEvidence) : Bool :=
  acceptComparatorDeclaration e.decl || acceptComparatorBody e.body

/-- `rule_33_removed_selection::accept_both_comparators`. -/
def acceptBothComparators (cmpS cmpI : ComparatorEvidence) : Bool :=
  acceptComparator cmpS && acceptComparator cmpI

theorem accept_both_requires_each (cmpS cmpI : ComparatorEvidence) :
    acceptBothComparators cmpS cmpI = true ↔
      acceptComparator cmpS = true ∧ acceptComparator cmpI = true := by
  simp [acceptBothComparators, Bool.and_eq_true]

/-- An undeclared external comparator (no in-force declaration and no same-unit
body that runs) is refused fail-closed. -/
theorem undeclared_external_comparator_refused (e : ComparatorEvidence)
    (hNoDecl : e.decl.inForce = false) (hNoBody : e.body.runsThisBody = false) :
    acceptComparator e = false := by
  simp [acceptComparator, acceptComparatorDeclaration, acceptComparatorBody, hNoDecl, hNoBody]

/-- A comparator with a container/global/release/retaining effect on its
declaration and a heap/global write in its body is refused fail-closed. -/
theorem mutating_or_releasing_comparator_refused (e : ComparatorEvidence)
    (hDeclEffect : e.decl.noContainerOrGlobalEffect = false)
    (hBodyWrite : e.body.noHeapOrGlobalWrite = false) :
    acceptComparator e = false := by
  simp [acceptComparator, acceptComparatorDeclaration, acceptComparatorBody,
    hDeclEffect, hBodyWrite]

/-- Abstract parent chain and live set observed across comparator calls. -/
structure ChainState where
  entries : List KeyedEntry
  live : List Nat
deriving DecidableEq, Repr

/-- A comparator step is chain-preserving when it leaves the parent's
`child`/`next` chain and live set unchanged. -/
def ChainPreserving (step : ChainState → String → Option String → ChainState × Int) : Prop :=
  ∀ s target key, (step s target key).1 = s

/-- Instrumented scan modelling `get_object_item`'s loop with arbitrary
comparator steps `stepS` (case-sensitive) and `stepI` (case-insensitive). -/
def scanWithComparators
    (stepS stepI : ChainState → String → Option String → ChainState × Int)
    (target : String) (cs : Bool) (s : ChainState) :
    List KeyedEntry → ChainState × Option Nat
  | [] => (s, none)
  | e :: rest =>
    if cs then
      match e.key with
      | none => (s, none)
      | some k =>
        let (s', cmp) := stepS s target (some k)
        if cmp == 0 then (s', some e.child)
        else scanWithComparators stepS stepI target true s' rest
    else
      let (s', cmp) := stepI s target e.key
      if cmp == 0 then
        match e.key with
        | none => (s', none)
        | some _ => (s', some e.child)
      else scanWithComparators stepS stepI target false s' rest

/-- When both comparators are chain-preserving, `scanWithComparators` leaves
the parent's `child`/`next` chain and live set unchanged and selects only a
member of the scanned chain. -/
theorem chain_preserving_comparators_preserve_state_and_membership
    (stepS stepI : ChainState → String → Option String → ChainState × Int)
    (hS : ChainPreserving stepS) (hI : ChainPreserving stepI)
    (target : String) (cs : Bool) (s : ChainState) :
    ∀ (entries : List KeyedEntry),
      (scanWithComparators stepS stepI target cs s entries).1 = s ∧
      ∀ c, (scanWithComparators stepS stepI target cs s entries).2 = some c →
        c ∈ entries.map (·.child)
  | [] => by
    simp [scanWithComparators]
  | e :: rest => by
    unfold scanWithComparators
    cases cs with
    | true =>
      simp only [↓reduceIte]
      cases hk : e.key with
      | none =>
        simp
      | some k =>
        dsimp only
        have hstep : (stepS s target (some k)).1 = s := hS s target (some k)
        rw [hstep]
        by_cases hcmp : ((stepS s target (some k)).2 == 0) = true
        · simp only [hcmp, ↓reduceIte, Option.some.injEq]
          exact ⟨trivial, fun c hc => hc ▸ List.mem_cons_self⟩
        · simp only [hcmp, Bool.false_eq_true, ↓reduceIte]
          have ih := chain_preserving_comparators_preserve_state_and_membership
            stepS stepI hS hI target true s rest
          exact ⟨ih.1, fun c hc => List.mem_cons_of_mem _ (ih.2 c hc)⟩
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte]
      have hstep : (stepI s target e.key).1 = s := hI s target e.key
      rw [hstep]
      by_cases hcmp : ((stepI s target e.key).2 == 0) = true
      · simp only [hcmp, ↓reduceIte]
        cases hk : e.key with
        | none =>
          simp
        | some _ =>
          simp only [Option.some.injEq]
          exact ⟨trivial, fun c hc => hc ▸ List.mem_cons_self⟩
      · simp only [hcmp, Bool.false_eq_true, ↓reduceIte]
        have ih := chain_preserving_comparators_preserve_state_and_membership
          stepS stepI hS hI target false s rest
        exact ⟨ih.1, fun c hc => List.mem_cons_of_mem _ (ih.2 c hc)⟩

/-- Shared with `rule_33_removed_selection::COMPARATOR_DECLARATION_VECTORS`. -/
def declarationVectors : List (ComparatorDeclarationFacts × Bool) := [
  (⟨true, true, true, true⟩, true),
  (⟨false, true, true, true⟩, false),
  (⟨true, false, true, true⟩, false),
  (⟨true, true, false, true⟩, false),
  (⟨true, true, true, false⟩, false)
]

theorem declaration_vectors_hold :
    declarationVectors.all (fun (f, expected) => acceptComparatorDeclaration f == expected) = true := by
  decide

/-- Shared with `rule_33_removed_selection::COMPARATOR_BODY_VECTORS`. -/
def bodyVectors : List (ComparatorBodyFacts × Bool) := [
  (⟨true, true, true, true⟩, true),
  (⟨false, true, true, true⟩, false),
  (⟨true, false, true, true⟩, false),
  (⟨true, true, false, true⟩, false),
  (⟨true, true, true, false⟩, false)
]

theorem body_vectors_hold :
    bodyVectors.all (fun (f, expected) => acceptComparatorBody f == expected) = true := by
  decide

/-- Shared with `rule_33_removed_selection::BOTH_COMPARATOR_VECTORS`. -/
def bothComparatorVectors : List (ComparatorEvidence × ComparatorEvidence × Bool) := [
  -- Declared strcmp + checked-body case_insensitive_strcmp: admitted.
  (⟨⟨true, true, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, true, true⟩⟩, true),
  -- Both declared: admitted.
  (⟨⟨true, true, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨true, true, true, true⟩, ⟨false, false, false, false⟩⟩, true),
  -- Both checked bodies: admitted.
  (⟨⟨false, false, false, false⟩, ⟨true, true, true, true⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, true, true⟩⟩, true),
  -- Undeclared external first comparator: refused.
  (⟨⟨false, true, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, true, true⟩⟩, false),
  -- Second comparator body writes heap/global: refused.
  (⟨⟨true, true, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, false, true⟩⟩, false),
  -- Second comparator calls uncontracted helper: refused.
  (⟨⟨true, true, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, true, false⟩⟩, false),
  -- First comparator releases/mutates via declaration: refused.
  (⟨⟨true, false, true, true⟩, ⟨false, false, false, false⟩⟩,
   ⟨⟨false, false, false, false⟩, ⟨true, true, true, true⟩⟩, false)
]

theorem both_comparator_vectors_hold :
    bothComparatorVectors.all
      (fun (s, i, expected) => acceptBothComparators s i == expected) = true := by
  decide

end QCore.KeyedLookupComparatorEffects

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

import Std

namespace QCore.ResourceViewClassification

/-! Rule model for classifying the modules no contract loader admits (card
FQ-57, follow-up W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED).

`providers/contracts.py sync` and `check` compute each load-path crate's
resource, bounds and outer views with the loaders themselves (card
W44-PROVIDER-RESOURCE-VIEW). A module in no view used to be left out silently,
whatever the reason. `classify_view_refusals` now classifies every owned
module from three facts: whether it is in a view, whether its text claims the
resource vocabulary (a `requires resource_contract_v1;` selector or a
`contract inherit`, outside comments), and whether the reviewed record
`providers/resource-view-exclusions.json` names it. This module models:

* `classify`, row for row as Python `classify_module` (`classify_table`);
* a module that claims the resource vocabulary and is in no view is refused,
  recorded or not (`malformed_resource_refused`): it is never excluded;
* an unrecorded module in no view is refused (`unclassified_refused`);
* a recorded module in a view is refused (`recorded_view_refused`);
* only a recorded module that claims no resource vocabulary is excluded
  (`excluded_iff`);
* the check over a crate passes only when every module classifies without
  refusal (`check_ok_iff`), so a refusal anywhere fails `sync` and `check`
  (`check_refuses_malformed`, `check_refuses_unclassified`);
* classification never changes a view: the views the check returns are the
  loaders' views it was given (`check_preserves_views`), so no refused module
  is admitted (`check_admits_nothing`).

Modules are modelled as natural numbers. The resource-vocabulary claim is a
lexical reading of the module text, a premise rather than a parse; it is used
only to refuse more. Correspondence with the Python implementation is
maintained by review and the shared decision table; it is not an extraction
theorem (constraint 28). -/

abbrev Module := Nat

inductive Class where
  | view
  | excluded
  | staleExclusion
  | malformedResource
  | unclassified
  deriving DecidableEq, Repr

def Class.refuses : Class → Bool
  | .view => false
  | .excluded => false
  | .staleExclusion => true
  | .malformedResource => true
  | .unclassified => true

/-- One module's class from: in some loader's view, claims the resource
vocabulary, recorded in the exclusion record. -/
def classify (inView claimsResource recorded : Bool) : Class :=
  if inView then
    (if recorded then .staleExclusion else .view)
  else if claimsResource then .malformedResource
  else if recorded then .excluded
  else .unclassified

/-- The eight rows, as `test_classification_matches_the_lean_table` pins them
for Python `classify_module`. -/
theorem classify_table :
    classify true true true = .staleExclusion ∧
    classify true true false = .view ∧
    classify true false true = .staleExclusion ∧
    classify true false false = .view ∧
    classify false true true = .malformedResource ∧
    classify false true false = .malformedResource ∧
    classify false false true = .excluded ∧
    classify false false false = .unclassified := by
  simp [classify]

theorem malformed_resource_refused (recorded : Bool) :
    classify false true recorded = .malformedResource := by
  simp [classify]

theorem unclassified_refused (claimsResource : Bool) :
    (classify false claimsResource false).refuses = true := by
  cases claimsResource <;> simp [classify, Class.refuses]

theorem recorded_view_refused (claimsResource : Bool) :
    classify true claimsResource true = .staleExclusion := by
  simp [classify]

theorem excluded_iff {inView claimsResource recorded : Bool} :
    classify inView claimsResource recorded = .excluded ↔
      inView = false ∧ claimsResource = false ∧ recorded = true := by
  cases inView <;> cases claimsResource <;> cases recorded <;> simp [classify]

theorem view_iff {inView claimsResource recorded : Bool} :
    classify inView claimsResource recorded = .view ↔
      inView = true ∧ recorded = false := by
  cases inView <;> cases claimsResource <;> cases recorded <;> simp [classify]

/-- A module claiming the resource vocabulary is never excluded. -/
theorem resource_claim_never_excluded (inView recorded : Bool) :
    classify inView true recorded ≠ .excluded := by
  cases inView <;> cases recorded <;> simp [classify]

/-- An owned module: identity, in a view, claims the resource vocabulary,
recorded. -/
structure Owned where
  module : Module
  inView : Bool
  claimsResource : Bool
  recorded : Bool

def Owned.cls (m : Owned) : Class := classify m.inView m.claimsResource m.recorded

inductive Refusal where
  | refused (module : Module) (cls : Class)
  deriving DecidableEq, Repr

/-- The check over a crate: the first refusing module refuses; otherwise the
given views are returned unchanged. -/
def check (views : List Module) : List Owned → Except Refusal (List Module)
  | [] => .ok views
  | m :: rest =>
    if m.cls.refuses then .error (.refused m.module m.cls) else check views rest

theorem check_ok_iff {views : List Module} {ms : List Owned} {r : List Module} :
    check views ms = .ok r ↔ r = views ∧ ∀ m ∈ ms, m.cls.refuses = false := by
  induction ms with
  | nil =>
    constructor
    · intro h
      cases h
      exact ⟨rfl, fun _ hm => nomatch hm⟩
    · rintro ⟨rfl, _⟩
      rfl
  | cons m rest ih =>
    cases h : m.cls.refuses
    · have step : check views (m :: rest) = check views rest := by
        simp only [check, h]; rfl
      rw [step, ih]
      constructor
      · rintro ⟨hr, hall⟩
        refine ⟨hr, fun x hx => ?_⟩
        cases List.mem_cons.mp hx with
        | inl e => rw [e]; exact h
        | inr e => exact hall x e
      · rintro ⟨hr, hall⟩
        exact ⟨hr, fun x hx => hall x (List.mem_cons_of_mem _ hx)⟩
    · have step : check views (m :: rest) = .error (.refused m.module m.cls) := by
        simp only [check, h]; rfl
      rw [step]
      constructor
      · intro e
        cases e
      · rintro ⟨_, hall⟩
        have := hall m (List.mem_cons_self ..)
        rw [h] at this
        cases this

theorem check_preserves_views {views : List Module} {ms : List Owned} {r : List Module}
    (h : check views ms = .ok r) : r = views :=
  (check_ok_iff.mp h).1

/-- Nothing the check passes is admitted to a view by it: every module in the
result was already in the loaders' view. -/
theorem check_admits_nothing {views : List Module} {ms : List Owned} {r : List Module}
    (h : check views ms = .ok r) {x : Module} (hx : x ∈ r) : x ∈ views := by
  rw [check_preserves_views h] at hx
  exact hx

theorem check_refuses_malformed {views : List Module} {ms : List Owned} {m : Owned}
    (hm : m ∈ ms) (hv : m.inView = false) (hc : m.claimsResource = true) :
    ∀ r, check views ms ≠ .ok r := by
  intro r h
  have := (check_ok_iff.mp h).2 m hm
  simp [Owned.cls, hv, hc, classify, Class.refuses] at this

theorem check_refuses_unclassified {views : List Module} {ms : List Owned} {m : Owned}
    (hm : m ∈ ms) (hv : m.inView = false) (hr : m.recorded = false) :
    ∀ r, check views ms ≠ .ok r := by
  intro r h
  have := (check_ok_iff.mp h).2 m hm
  cases hc : m.claimsResource <;>
    simp [Owned.cls, hv, hr, hc, classify, Class.refuses] at this

/-- Every module out of every view that the check passes is recorded and
claims no resource vocabulary. -/
theorem check_ok_out_of_view_excluded {views : List Module} {ms : List Owned}
    {r : List Module} (h : check views ms = .ok r) {m : Owned} (hm : m ∈ ms)
    (hv : m.inView = false) : m.recorded = true ∧ m.claimsResource = false := by
  have := (check_ok_iff.mp h).2 m hm
  cases hc : m.claimsResource <;> cases hr : m.recorded <;>
    simp [Owned.cls, hv, hc, hr, classify, Class.refuses] at this ⊢

end QCore.ResourceViewClassification

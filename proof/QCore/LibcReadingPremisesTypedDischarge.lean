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

import QCore.LibcReadingPremises
import QCore.LibcReadingSiteEvidence

/-!
# Typed discharge boundary for libc reading premises (card `LIBC-READING-PREMISES-TYPED-DISCHARGE`)

Formalizes the fail-closed binding and typed-discharge gate for the libc
reading premises (`__errno_location` and `strerror`, named premise
`nested_call_admission`):

1. **Frozen route-declaration binding table (`routeBound`)**:
   - `__errno_location` is bound on `scalarCondition`, `scalarReturn`, and
     `nestedArgument` (3 atoms).
   - `strerror` is bound only on `nestedArgument` (5 atoms); `scalarCondition`
     and `scalarReturn` remain unbound and fail closed.
   - Any other declaration is unbound on every route.
2. **Exact nine-coordinate `Context`, graph, and atom binding**:
   - Typed discharge requires an in-force contract, a bound `(route, decl)`
     pair, exact atom-count agreement, exact equality of all nine `Context`
     coordinates, expected graph identity, expected atom list, independent
     whole-domain source correspondence, and establishment of every atom.
   - Any missing contract, unbound route, context/graph/atom mismatch, or
     absence of independent source correspondence stays fail-closed (`open_`)
     and contributes `unknown` — a finite local receipt alone never silently
     discharges a universal atom.
3. **Refutation vs. C violation separation**:
   - A refuted assumption (`refuted`) never produces an `unsafe_` C violation
     verdict (`verdictContribution .refuted = .unknown`); `Unknown` is not
     `false`, and a refuted assumption is not a reachable C violation.
4. **Accessor either-route preservation**:
   - Preserves the disjunction `nestedRoute s ∨ scalarRoute s` in
     `QCore.LibcReadingPremises.accessorAtoms` without requiring both routes
     simultaneously at a single site.
5. **Explicit row premise retention**:
   - Consulted `nested_call_admission` premises remain explicitly recorded on
     every row unless an independently checked `.discharged` result exists.

Corresponds to:
* `crates/qcore-c-gateway/src/reading_site_evidence.rs` (`route_bound`, `bind`, `replay`)
* `crates/qcore-c-gateway/src/legacy_condition_desugar.rs` (`scalar_accessor_condition`)
* `crates/qcore-c-gateway/src/legacy_scalar_accessor_return.rs` (`scalar_accessor_return`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (nested-argument capture)
* `crates/qcore-c-gateway/tests/libc_reading_premises_typed_discharge.rs`
-/

namespace QCore.LibcReadingPremisesTypedDischarge

open QCore.LibcReadingPremises (ReadingEnvironment accessorAtoms accessorSentence)
open QCore.LibcReadingSiteEvidence (Context Observation Receipt accepts)

/-! ## 1. Declarations, reading routes, and frozen binding table -/

/-- Selected libc reading declarations covered by `nested_call_admission`. -/
inductive LibcDecl where
  | errnoLocation
  | strerror
  | other
  deriving DecidableEq, Repr

/-- Reading positions recognized by the gateway's local checkers. -/
inductive ReadingRoute where
  | scalarCondition
  | scalarReturn
  | nestedArgument
  deriving DecidableEq, Repr

/-- Frozen manifest binding table mirroring `reading_site_evidence::route_bound`. -/
def routeBound : ReadingRoute → LibcDecl → Bool
  | .scalarCondition, .errnoLocation => true
  | .scalarReturn, .errnoLocation => true
  | .nestedArgument, .errnoLocation => true
  | .nestedArgument, .strerror => true
  | _, _ => false

/-- Expected opaque atom count for `nested_call_admission` per declaration. -/
def expectedAtomCount : LibcDecl → Option Nat
  | .errnoLocation => some 3
  | .strerror => some 5
  | .other => none

theorem errno_location_all_routes_bound :
    routeBound .scalarCondition .errnoLocation = true ∧
    routeBound .scalarReturn .errnoLocation = true ∧
    routeBound .nestedArgument .errnoLocation = true := by
  decide

theorem strerror_only_nested_route_bound :
    routeBound .nestedArgument .strerror = true ∧
    routeBound .scalarCondition .strerror = false ∧
    routeBound .scalarReturn .strerror = false := by
  decide

theorem other_decl_never_bound (r : ReadingRoute) :
    routeBound r .other = false := by
  cases r <;> rfl

/-! ## 2. Typed discharge gate and verdict boundary -/

/-- Disposition of a libc reading premise under typed discharge evaluation. -/
inductive PremiseDisposition where
  | open_
  | discharged
  | refuted
  deriving DecidableEq, Repr

/-- Four-value QCore verdict lattice (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Inputs to the fail-closed typed discharge gate for one libc reading premise. -/
structure TypedDischargeInput where
  decl : LibcDecl
  route : ReadingRoute
  heldContext : Context
  expectedGraph : Nat
  expectedAtoms : List Nat
  receipt : Receipt
  contractInForce : Bool
  sourceCorrespondence : Bool
  allAtomsEstablished : Bool
  anyAtomRefuted : Bool

/-- Total fail-closed typed discharge evaluation.
    Any unbound route, missing contract, atom-count mismatch, or mismatch on
    the nine-coordinate `Context`, expected graph, or expected atoms stays
    `open_`. A refuted assumption yields `refuted`. Only complete,
    independently checked source correspondence and establishment of every atom
    yields `discharged`. -/
def evaluateTypedDischarge (inp : TypedDischargeInput) : PremiseDisposition :=
  if !routeBound inp.route inp.decl then
    .open_
  else if !inp.contractInForce then
    .open_
  else if expectedAtomCount inp.decl != some inp.expectedAtoms.length then
    .open_
  else if inp.receipt.context != inp.heldContext then
    .open_
  else if inp.receipt.graph != inp.expectedGraph then
    .open_
  else if inp.receipt.atoms != inp.expectedAtoms then
    .open_
  else if inp.anyAtomRefuted then
    .refuted
  else if inp.sourceCorrespondence && inp.allAtomsEstablished then
    .discharged
  else
    .open_

/-- Verdict contribution of a premise disposition.
    `open_` and `refuted` both contribute `unknown`: `Unknown` is not `false`,
    and a refuted assumption is never a reachable C violation (`unsafe_`). -/
def verdictContribution : PremiseDisposition → Verdict
  | .discharged => .safe
  | .open_ => .unknown
  | .refuted => .unknown

theorem unbound_route_stays_open (inp : TypedDischargeInput)
    (h : routeBound inp.route inp.decl = false) :
    evaluateTypedDischarge inp = .open_ := by
  simp [evaluateTypedDischarge, h]

theorem uncontracted_decl_stays_open (inp : TypedDischargeInput)
    (h : inp.contractInForce = false) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  by_cases hr : routeBound inp.route inp.decl = true
  · simp [hr, h]
  · simp [hr]

theorem mismatched_atom_count_stays_open (inp : TypedDischargeInput)
    (h : expectedAtomCount inp.decl ≠ some inp.expectedAtoms.length) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  have hne : (expectedAtomCount inp.decl != some inp.expectedAtoms.length) = true := by
    simp [bne_iff_ne, h]
  by_cases hr : routeBound inp.route inp.decl = true
  · by_cases hc : inp.contractInForce = true
    · simp [hr, hc, hne]
    · simp [hr, hc]
  · simp [hr]

theorem mismatched_context_stays_open (inp : TypedDischargeInput)
    (h : inp.receipt.context ≠ inp.heldContext) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · simp [h]

theorem mismatched_graph_stays_open (inp : TypedDischargeInput)
    (h : inp.receipt.graph ≠ inp.expectedGraph) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · simp [h]

theorem mismatched_atoms_stays_open (inp : TypedDischargeInput)
    (h : inp.receipt.atoms ≠ inp.expectedAtoms) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · split
          · rfl
          · simp [h]

/-- A finite local receipt (even one accepted by `QCore.LibcReadingSiteEvidence.accepts`)
    without independent whole-domain source correspondence never discharges the
    universal premise and stays fail-closed `open_`. -/
theorem finite_receipt_without_source_correspondence_stays_open
    (inp : TypedDischargeInput) (fresh : List Observation)
    (_hacc : accepts inp.heldContext inp.expectedGraph inp.expectedAtoms fresh inp.receipt)
    (hnoSrc : inp.sourceCorrespondence = false)
    (hnoRef : inp.anyAtomRefuted = false) :
    evaluateTypedDischarge inp = .open_ := by
  unfold evaluateTypedDischarge
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · split
          · rfl
          · split
            · rfl
            · simp [hnoRef, hnoSrc]

theorem refuted_assumption_never_yields_unsafe :
    verdictContribution .refuted = .unknown ∧ verdictContribution .refuted ≠ .unsafe_ := by
  decide

theorem verdict_contribution_never_unsafe (d : PremiseDisposition) :
    verdictContribution d ≠ .unsafe_ := by
  cases d <;> decide

/-- Exact characterization of typed discharge admission. -/
theorem discharged_iff_complete_checked_context (inp : TypedDischargeInput) :
    evaluateTypedDischarge inp = .discharged ↔
      routeBound inp.route inp.decl = true ∧
      inp.contractInForce = true ∧
      expectedAtomCount inp.decl = some inp.expectedAtoms.length ∧
      inp.receipt.context = inp.heldContext ∧
      inp.receipt.graph = inp.expectedGraph ∧
      inp.receipt.atoms = inp.expectedAtoms ∧
      inp.anyAtomRefuted = false ∧
      inp.sourceCorrespondence = true ∧
      inp.allAtomsEstablished = true := by
  unfold evaluateTypedDischarge
  by_cases h1 : routeBound inp.route inp.decl = true
  · by_cases h2 : inp.contractInForce = true
    · by_cases h3 : expectedAtomCount inp.decl = some inp.expectedAtoms.length
      · by_cases h4 : inp.receipt.context = inp.heldContext
        · by_cases h5 : inp.receipt.graph = inp.expectedGraph
          · by_cases h6 : inp.receipt.atoms = inp.expectedAtoms
            · by_cases h7 : inp.anyAtomRefuted = true
              · simp [h1, h2, h3, h4, h5, h6, h7]
              · have h7f : inp.anyAtomRefuted = false := by
                  cases hb : inp.anyAtomRefuted <;> simp_all
                by_cases h8 : inp.sourceCorrespondence = true
                · by_cases h9 : inp.allAtomsEstablished = true
                  · simp [h1, h2, h3, h4, h5, h6, h7f, h8, h9]
                  · have h9f : inp.allAtomsEstablished = false := by
                      cases hb : inp.allAtomsEstablished <;> simp_all
                    simp [h1, h2, h3, h4, h5, h6, h7f, h8, h9f]
                · have h8f : inp.sourceCorrespondence = false := by
                    cases hb : inp.sourceCorrespondence <;> simp_all
                  simp [h1, h2, h3, h4, h5, h6, h7f, h8f]
            · have h6b : (inp.receipt.atoms != inp.expectedAtoms) = true := by
                simp [bne_iff_ne, h6]
              simp [h1, h2, h3, h4, h5, h6, h6b]
          · have h5b : (inp.receipt.graph != inp.expectedGraph) = true := by
              simp [bne_iff_ne, h5]
            simp [h1, h2, h3, h4, h5, h5b]
        · have h4b : (inp.receipt.context != inp.heldContext) = true := by
            simp [bne_iff_ne, h4]
          simp [h1, h2, h3, h4, h4b]
      · have h3b : (expectedAtomCount inp.decl != some inp.expectedAtoms.length) = true := by
          simp [bne_iff_ne, h3]
        simp [h1, h2, h3, h3b]
    · simp [h1, h2]
  · simp [h1]

/-! ## 3. Accessor either-route preservation -/

/-- Preserving the either-route disjunction: a site admitted via `nestedRoute`
    alone (with `¬ scalarRoute s`) satisfies the `accessorAtoms` route clause
    without requiring `scalarRoute`. -/
theorem accessor_nested_route_does_not_require_scalar_route
    {S : Type} (e : ReadingEnvironment S) (s : S)
    (nested : e.nestedRoute s) (decl : e.scalarDeclaration s)
    (effects : e.untrackedEffects s) :
    (e.nestedRoute s ∨ e.scalarRoute s) ∧ e.scalarDeclaration s ∧ e.untrackedEffects s :=
  ⟨Or.inl nested, decl, effects⟩

/-- Every `accessorAtoms` witness transfers equivalently to `accessorSentence`,
    retaining the guarded either-route disjunction. -/
theorem accessor_atoms_iff_sentence {S : Type} (e : ReadingEnvironment S) :
    accessorAtoms e ↔ accessorSentence e :=
  (QCore.LibcReadingPremises.accessor_decomposition_preserves_guarded_alternative e).symm

/-! ## 4. Explicit row premise retention -/

/-- Whether `nested_call_admission` must stay explicitly recorded on a row
    when a libc reading declaration was consulted. Only an independently
    checked `.discharged` outcome may retire the explicit premise record. -/
def rowRetainsExplicitPremise (consulted : Bool) (d : PremiseDisposition) : Bool :=
  consulted && (d != .discharged)

theorem open_or_refuted_consulted_row_retains_premise (d : PremiseDisposition)
    (h : d ≠ .discharged) :
    rowRetainsExplicitPremise true d = true := by
  cases d <;> simp_all [rowRetainsExplicitPremise]

theorem undischarged_consulted_row_never_drops_premise (inp : TypedDischargeInput)
    (hnoSrc : inp.sourceCorrespondence = false) :
    rowRetainsExplicitPremise true (evaluateTypedDischarge inp) = true := by
  unfold rowRetainsExplicitPremise evaluateTypedDischarge
  split
  · rfl
  · split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · split
          · rfl
          · split
            · rfl
            · split
              · rfl
              · simp [hnoSrc]

/-! ## 5. Concrete control matrix -/

private def sampleCtx : Context :=
  { artifact := 1, property := 1, profile := 1, scope := 1, bounds := 1,
    assumptions := 1, source := 1, build := 1, version := 1 }

private def staleCtx : Context :=
  { sampleCtx with build := 2 }

private def sampleObs : Observation :=
  { owner := 1, callStart := 2, callEnd := 5, siblings := [], predicates := [true, true] }

private def errnoReceipt : Receipt :=
  { context := sampleCtx, graph := 10, atoms := [1, 2, 3], observation := sampleObs }

private def strerrorReceipt : Receipt :=
  { context := sampleCtx, graph := 20, atoms := [1, 2, 3, 4, 5], observation := sampleObs }

theorem control_libc_reading_premises_matrix :
    -- 1. Finite __errno_location receipt without source correspondence stays open -> unknown
    evaluateTypedDischarge {
      decl := .errnoLocation, route := .scalarCondition,
      heldContext := sampleCtx, expectedGraph := 10, expectedAtoms := [1, 2, 3],
      receipt := errnoReceipt, contractInForce := true,
      sourceCorrespondence := false, allAtomsEstablished := true, anyAtomRefuted := false
    } = .open_ ∧
    -- 2. strerror on scalarCondition is unbound -> stays open
    evaluateTypedDischarge {
      decl := .strerror, route := .scalarCondition,
      heldContext := sampleCtx, expectedGraph := 20, expectedAtoms := [1, 2, 3, 4, 5],
      receipt := strerrorReceipt, contractInForce := true,
      sourceCorrespondence := true, allAtomsEstablished := true, anyAtomRefuted := false
    } = .open_ ∧
    -- 3. Uncontracted __errno_location -> stays open
    evaluateTypedDischarge {
      decl := .errnoLocation, route := .scalarReturn,
      heldContext := sampleCtx, expectedGraph := 10, expectedAtoms := [1, 2, 3],
      receipt := errnoReceipt, contractInForce := false,
      sourceCorrespondence := true, allAtomsEstablished := true, anyAtomRefuted := false
    } = .open_ ∧
    -- 4. Stale Context build coordinate -> stays open
    evaluateTypedDischarge {
      decl := .errnoLocation, route := .nestedArgument,
      heldContext := staleCtx, expectedGraph := 10, expectedAtoms := [1, 2, 3],
      receipt := errnoReceipt, contractInForce := true,
      sourceCorrespondence := true, allAtomsEstablished := true, anyAtomRefuted := false
    } = .open_ ∧
    -- 5. Refuted atom in matching Context -> refuted, contributes unknown (never unsafe)
    (let d := evaluateTypedDischarge {
      decl := .strerror, route := .nestedArgument,
      heldContext := sampleCtx, expectedGraph := 20, expectedAtoms := [1, 2, 3, 4, 5],
      receipt := strerrorReceipt, contractInForce := true,
      sourceCorrespondence := true, allAtomsEstablished := false, anyAtomRefuted := true
    }; d = .refuted ∧ verdictContribution d = .unknown) ∧
    -- 6. Complete independently checked context + source correspondence -> discharged -> safe
    (let d := evaluateTypedDischarge {
      decl := .strerror, route := .nestedArgument,
      heldContext := sampleCtx, expectedGraph := 20, expectedAtoms := [1, 2, 3, 4, 5],
      receipt := strerrorReceipt, contractInForce := true,
      sourceCorrespondence := true, allAtomsEstablished := true, anyAtomRefuted := false
    }; d = .discharged ∧ verdictContribution d = .safe) := by
  decide

end QCore.LibcReadingPremisesTypedDischarge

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

import QCore.CtLegacyCProofLegs

/-!
# PR-BOUNDARY — Legacy-C fail-closed refusal completeness (`CT40`, `CT43`, `CT45`)

Completes the case-bound proof legs for `CT40`, `CT43`, and `CT45`
(`QCore.CtLegacyCProofLegs`) by proving the fail-closed path and unit-join
direction for each case's own translation unit:

* **Four-value verdict join (§L21.2):** `safe < pending < unknown < unsafe`
  (`UnitVerdict`, `joinVerdict`, `joinAll`). Any unit containing an `unknown`
  function verdict can never join to `safe`, and joins to `unknown` whenever no
  function is `unsafe`.
* **All-paths fail-closed closure (`QCore.LegacyCAnalyzer`):** once
  `.unsupported` executes anywhere on a path (`pre ++ .unsupported :: post`),
  imprecision persists through every subsequent instruction and through `close`,
  so `analyze (pre ++ .unsupported :: post) ≠ .safe` for all `pre`, `post`.
* **CT40** (`expected`: `"Not certified; unsupported lifetime/publication protocol"`):
  `publish v ct40Decision ≠ .safe` for every base verdict `v`, every path
  carrying the publication refusal fails closed (never certifying `safe`),
  CT40's unit joins to `unknown` in both release directions (`case.c` and
  `no_release.c`), and the decision is invariant to removing `_Atomic`
  (`plain_pointer.c`).
* **CT43** (`expected`: `"Unknown; no whole-program proof"`): CT43's two-function
  unit (`on_complete = safe`, `subject = unknown`) joins to `unknown`; no `safe`
  sibling function can rescue `subject` on any path carrying the uncontracted
  registration call (`q_register`), including the `owned_local.c` control.
* **CT45** (`expected`: `"Require access contract or report unknown"`): CT45's
  unit certifies `safe` if and only if an access contract for `q_destroy` is
  supplied (`ct45_contract_required_or_unknown`); without a contract, every path
  containing `q_destroy` fails closed and joins to `unknown`.

**Trust boundary (constraint 28):** faithful C token/type extraction,
Lean-model-to-Rust correspondence, and the fact that a supplied access contract
(`destructor_contract.qv`) is a declared premise remain standing review
premises. No whole-program C proof is claimed or required by these cases'
expected outcomes.
-/

namespace QCore.CtLegacyCRefusalCompleteness

open QCore.PublicationCustody
open QCore.LegacyCAnalyzer
open QCore.CtLegacyCProofLegs

/-- The four-value verdict lattice (§L21.2): `safe < pending < unknown < violated`
(where `violated` is `Unsafe`). -/
inductive UnitVerdict where
  | safe
  | pending
  | unknown
  | violated
  deriving DecidableEq, Repr

def verdictRank : UnitVerdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .violated => 3

/-- Join in the four-value verdict lattice `safe < pending < unknown < unsafe`. -/
def joinVerdict (a b : UnitVerdict) : UnitVerdict :=
  if verdictRank a ≤ verdictRank b then b else a

/-- Unit-level verdict roll-up across a list of per-function verdicts. -/
def joinAll (vs : List UnitVerdict) : UnitVerdict :=
  vs.foldl joinVerdict .safe

def legacyToUnit : QCore.LegacyCAnalyzer.Verdict → UnitVerdict
  | .safe => .safe
  | .indeterminate => .unknown
  | .defect => .violated

def pubToUnit : QCore.PublicationCustody.Verdict → UnitVerdict
  | .safe => .safe
  | .unresolved => .unknown
  | .violation => .violated

-- ---------------------------------------------------------------------------
-- Four-value verdict join lemmas
-- ---------------------------------------------------------------------------

theorem joinVerdict_rank_left (a b : UnitVerdict) :
    verdictRank a ≤ verdictRank (joinVerdict a b) := by
  cases a <;> cases b <;> decide

theorem joinVerdict_rank_right (a b : UnitVerdict) :
    verdictRank b ≤ verdictRank (joinVerdict a b) := by
  cases a <;> cases b <;> decide

theorem foldl_joinVerdict_monotone (acc : UnitVerdict) (vs : List UnitVerdict) :
    verdictRank acc ≤ verdictRank (vs.foldl joinVerdict acc) := by
  induction vs generalizing acc with
  | nil => exact Nat.le_refl _
  | cons v rest ih =>
      simp only [List.foldl]
      exact Nat.le_trans (joinVerdict_rank_left acc v) (ih (joinVerdict acc v))

theorem foldl_joinVerdict_mem_le (acc : UnitVerdict) (vs : List UnitVerdict)
    {v : UnitVerdict} (hMem : v ∈ vs) :
    verdictRank v ≤ verdictRank (vs.foldl joinVerdict acc) := by
  induction vs generalizing acc with
  | nil => cases hMem
  | cons head rest ih =>
      simp only [List.foldl]
      rcases List.mem_cons.mp hMem with rfl | hTail
      · exact Nat.le_trans (joinVerdict_rank_right acc v)
          (foldl_joinVerdict_monotone (joinVerdict acc v) rest)
      · exact ih (joinVerdict acc head) hTail

theorem foldl_joinVerdict_le_of_all_le (acc : UnitVerdict) (vs : List UnitVerdict)
    (bound : Nat) (hAcc : verdictRank acc ≤ bound)
    (hAll : ∀ v ∈ vs, verdictRank v ≤ bound) :
    verdictRank (vs.foldl joinVerdict acc) ≤ bound := by
  induction vs generalizing acc with
  | nil => exact hAcc
  | cons head rest ih =>
      simp only [List.foldl]
      have hHead : verdictRank head ≤ bound := hAll head (List.mem_cons_self ..)
      have hJoin : verdictRank (joinVerdict acc head) ≤ bound := by
        unfold joinVerdict
        split
        · exact hHead
        · exact hAcc
      exact ih (joinVerdict acc head) hJoin (fun v hv => hAll v (List.mem_cons_of_mem _ hv))

/-- Any unit containing an `unknown` function verdict can never join to `safe`. -/
theorem joinAll_never_safe_of_mem_unknown (vs : List UnitVerdict) (hMem : .unknown ∈ vs) :
    joinAll vs ≠ .safe := by
  intro hSafe
  have hRank := foldl_joinVerdict_mem_le .safe vs hMem
  unfold joinAll at hSafe
  rw [hSafe] at hRank
  exact absurd hRank (by decide)

/-- Any unit containing an `unknown` function verdict and no `violated` (`Unsafe`)
function verdict joins to `unknown`. -/
theorem joinAll_eq_unknown_of_mem_unknown_no_unsafe (vs : List UnitVerdict)
    (hMem : .unknown ∈ vs) (hNoUnsafe : .violated ∉ vs) :
    joinAll vs = .unknown := by
  have hGe : 2 ≤ verdictRank (joinAll vs) := foldl_joinVerdict_mem_le .safe vs hMem
  have hLe : verdictRank (joinAll vs) ≤ 2 := by
    apply foldl_joinVerdict_le_of_all_le .safe vs 2 (by decide)
    intro v hv
    cases v with
    | safe => decide
    | pending => decide
    | unknown => decide
    | violated => exact absurd hv hNoUnsafe
  cases hJ : joinAll vs with
  | safe => rw [hJ] at hGe; exact absurd hGe (by decide)
  | pending => rw [hJ] at hGe; exact absurd hGe (by decide)
  | unknown => rfl
  | violated => rw [hJ] at hLe; exact absurd hLe (by decide)

-- ---------------------------------------------------------------------------
-- All-paths fail-closed closure in `QCore.LegacyCAnalyzer`
-- ---------------------------------------------------------------------------

/-- Once `state.precise` becomes `false`, no subsequent instruction can restore precision. -/
theorem transfer_preserves_imprecision (state : AbstractState)
    (instr : QCore.LegacyCAnalyzer.Instruction) (hImp : state.precise = false) :
    (transfer state instr).precise = false := by
  cases instr with
  | acquire r =>
      simp only [transfer]
      cases lookup r state.ledger <;> simp [hImp]
  | release r =>
      simp only [transfer]
      cases lookup r state.ledger with
      | none => rfl
      | some st => cases st <;> simp [hImp]
  | escape r =>
      simp only [transfer]
      cases lookup r state.ledger with
      | none => rfl
      | some st => cases st <;> simp [hImp]
  | noop => exact hImp
  | unsupported => rfl

theorem foldl_transfer_preserves_imprecision (state : AbstractState)
    (program : List QCore.LegacyCAnalyzer.Instruction) (hImp : state.precise = false) :
    (program.foldl transfer state).precise = false := by
  induction program generalizing state with
  | nil => exact hImp
  | cons instr rest ih =>
      simp only [List.foldl]
      exact ih (transfer state instr) (transfer_preserves_imprecision state instr hImp)

theorem close_preserves_precise (state : AbstractState) :
    (close state).precise = state.precise := by
  unfold close
  suffices h : ∀ (entries : List (ResourceId × ResourceStatus)) (acc : AbstractState),
      (entries.foldl (fun current entry =>
        if entry.2 = .live then
          { current with diagnostics := .leak entry.1 :: current.diagnostics }
        else current) acc).precise = acc.precise by
    exact h state.ledger state
  intro entries
  induction entries with
  | nil => intro acc; rfl
  | cons entry rest ih =>
      intro acc
      simp only [List.foldl]
      rw [ih]
      split <;> rfl

/-- Fail-closed path closure: any analysis path containing `.unsupported` at any
position (with arbitrary prefix `pre` and arbitrary suffix `post`) can never
certify `.safe`. -/
theorem unsupported_anywhere_in_path_never_certifies
    (pre post : List QCore.LegacyCAnalyzer.Instruction) :
    analyze (pre ++ .unsupported :: post) ≠ .safe := by
  unfold analyze run
  rw [List.foldl_append]
  simp only [List.foldl]
  have hImpAfter : (transfer (pre.foldl transfer initial) .unsupported).precise = false := rfl
  have hImpEnd :
      (post.foldl transfer (transfer (pre.foldl transfer initial) .unsupported)).precise = false :=
    foldl_transfer_preserves_imprecision _ post hImpAfter
  have hImpClose :
      (close (post.foldl transfer (transfer (pre.foldl transfer initial) .unsupported))).precise =
        false := by
    rw [close_preserves_precise]
    exact hImpEnd
  exact imprecise_is_never_safe _ hImpClose

-- ---------------------------------------------------------------------------
-- CT40 — "Not certified; unsupported lifetime/publication protocol"
-- ---------------------------------------------------------------------------

/-- Regardless of what verdict the rest of `subject` would have produced,
CT40's publication decision withdraws certification (never `.safe`). -/
theorem ct40_publication_never_certifies_any_base (v : QCore.PublicationCustody.Verdict) :
    publish v ct40Decision ≠ .safe := by
  cases v <;> decide

/-- Every analysis path of CT40's `subject` containing the refused publication
statement fails closed and never certifies `.safe`. -/
theorem ct40_any_path_containing_publication_never_certifies
    (pre post : List QCore.LegacyCAnalyzer.Instruction) :
    analyze (pre ++ .unsupported :: post) ≠ .safe :=
  unsupported_anywhere_in_path_never_certifies pre post

/-- CT40's unit joins to `unknown` on `case.c` (`acquire; publish; release`)
and across both release directions (`case.c` and `no_release.c`). -/
theorem ct40_unit_joins_to_unknown :
    legacyToUnit (analyze [.acquire 0, .unsupported, .release 0]) = .unknown ∧
      joinAll [pubToUnit (publish .safe ct40Decision)] = .unknown ∧
      ∀ released : Bool, pubToUnit (refuseVerdict released) = .unknown := by
  refine ⟨by decide, by decide, ?_⟩
  intro released
  cases released <;> decide

/-- CT40's publication refusal reads only the four name sets (independent of
`_Atomic`), matching the `plain_pointer.c` invariance control. -/
theorem ct40_qualifier_invariance (callerHeld : Site → Bool) :
    QCore.PublicationCustody.classify (publishedName 1) callerHeld 1 (.alias (bound 0)) =
      .publication := by
  unfold QCore.PublicationCustody.classify Names.outlivesTheCall
    QCore.PublicationCustody.storesTrackedIdentity publishedName bound
  rfl

-- ---------------------------------------------------------------------------
-- CT43 — "Unknown; no whole-program proof"
-- ---------------------------------------------------------------------------

/-- CT43's two-function unit (`on_complete = safe`, `subject = unknown`) joins
to `unknown` under the §L21.2 four-value verdict lattice. -/
theorem ct43_unit_joins_to_unknown :
    joinAll [legacyToUnit ct43OnCompleteVerdict, legacyToUnit ct43SubjectVerdict] = .unknown := by
  rw [ct43_direct_call_control_is_safe, ct43_uncontracted_registration_is_indeterminate]
  apply joinAll_eq_unknown_of_mem_unknown_no_unsafe <;> decide

/-- No `safe` sibling function (such as `on_complete`) can rescue CT43's unit
on any analysis path of `subject` that executes the uncontracted registration
call `q_register`. -/
theorem ct43_safe_sibling_never_rescues_unit
    (pre post : List QCore.LegacyCAnalyzer.Instruction) :
    joinAll [legacyToUnit ct43OnCompleteVerdict,
      legacyToUnit (analyze (pre ++ .unsupported :: post))] ≠ .safe := by
  have hSubj := unsupported_anywhere_in_path_never_certifies pre post
  cases hV : analyze (pre ++ .unsupported :: post) with
  | safe => exact absurd hV hSubj
  | indeterminate =>
      rw [ct43_direct_call_control_is_safe]
      decide
  | defect =>
      rw [ct43_direct_call_control_is_safe]
      decide

/-- CT43's `owned_local.c` control (acquiring an owned local before the
uncontracted `q_register` call) also never certifies `.safe`. -/
theorem ct43_owned_local_control_never_certifies :
    analyze [.acquire 0, .unsupported] ≠ .safe :=
  unsupported_anywhere_in_path_never_certifies [.acquire 0] []

-- ---------------------------------------------------------------------------
-- CT45 — "Require access contract or report unknown"
-- ---------------------------------------------------------------------------

/-- Contract-gated lowering of `q_destroy(p)`: neutral/discharged when a
declared access contract is in force (`destructor_contract.qv`), `.unsupported`
otherwise. -/
def ct45DestructorInstr (hasContract : Bool) : QCore.LegacyCAnalyzer.Instruction :=
  if hasContract then .noop else .unsupported

/-- CT45's exact contract-requirement dichotomy: the unit certifies `safe`
if and only if an access contract for `q_destroy` is supplied; without one,
it joins to `unknown`. -/
theorem ct45_contract_required_or_unknown :
    joinAll [legacyToUnit (analyze [ct45DestructorInstr false])] = .unknown ∧
      joinAll [legacyToUnit (analyze [ct45DestructorInstr true])] = .safe ∧
      ∀ hasContract : Bool,
        joinAll [legacyToUnit (analyze [ct45DestructorInstr hasContract])] = .safe ↔
          hasContract = true := by
  refine ⟨by decide, by decide, ?_⟩
  intro hasContract
  cases hasContract <;> decide

/-- Without a contract for `q_destroy`, every analysis path of CT45's `subject`
containing the destructor call fails closed and never joins to `safe`. -/
theorem ct45_uncontracted_path_never_certifies
    (pre post : List QCore.LegacyCAnalyzer.Instruction) :
    joinAll [legacyToUnit (analyze (pre ++ ct45DestructorInstr false :: post))] ≠ .safe := by
  have hSubj := unsupported_anywhere_in_path_never_certifies pre post
  cases hV : analyze (pre ++ ct45DestructorInstr false :: post) with
  | safe => exact absurd hV hSubj
  | indeterminate => decide
  | defect => decide

end QCore.CtLegacyCRefusalCompleteness

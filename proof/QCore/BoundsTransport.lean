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

import QCore.IndexExtent
import QCore.BoundsPinHold
import QCore.RefutedContractWithdrawal

/-!
# Transport of bounds declarations on the audit routes (cards CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS and FL-02 `CG16-BOUNDS-CONTRACT-TRANSPORT`, rules 14h–14j)

The abstract rules implemented by `crates/qcore-audit/src/refuted_contracts.rs`
(`run_two_phases_with_bounds`), `crates/qcore-audit/src/bounds_selection.rs`
(`apply_refutation_table`, `load_views`, the tip records of `apply_bounds_pins`),
`crates/qcore-audit/src/checkpoint_run.rs` / `compose.rs` (schema-6 `.qo`
checkpoint transport for bounds) and `crates/qcore-contract/src/bounds_contract.rs`
(`load_published_bounds_contracts`, `bounds_declarations_agree`,
`verify_bounds_inclusion_evidence`), contract specification C09.1 with C06.1,
C06.2, C06.4 and G05a.

* **Refutation (rule 14h).** The bounds table is the union of every unit's
  refuting bodies (`QCore.RefutedContractWithdrawal.table`, so independent of
  unit order and grouping). In the second phase a call to a declaration in the
  table, outside its own body, is CG16's unstated call: its obligation is
  unresolved, so the caller is never `Safe`, and the withdrawal accuses
  nothing. An empty table changes nothing. The table is read from evidence
  computed under the declarations as loaded, so the second phase finds the same
  table as the first.
* **Tips (rule 14i).** A bounds declaration tracking a tip is in force exactly
  when its text is the pinned one, the tip resolves and the audited sites equal
  the tip's; otherwise it is held (`QCore.BoundsPinHold.standing`), and it is a
  listed assumption exactly when in force.
* **Checkpoints (rule 14j, schema 6).** A `.qo` checkpoint carries the bounds
  environment digest and bounds refutation table digest in `RunIdentity`, the
  selection record and declaration metadata in `GlobalSection`, and each unit's
  bounds rows and body evidence in `ContractsSection`. A checkpoint is reused
  or composed only when the bounds selection, refutation table digest and
  environment digest all match; composing a bounds selection from checkpoints
  recorded without bounds is refused.
* **G05a inclusion and inheritance (rule 14j).** A published bounds module
  using `#include` or `contract inherit` is elaborated against the load path
  and admitted only when the bounds-v1 agreement gate confirms positional
  equality of every clause (including renamed quant predicates, counts and
  review markers) and evidence replay succeeds. An inherited review marker
  always holds the child; a changed parent changes the child's elaborated
  digest and takes the child out of its pin (`contract-pin-mismatch`).

## What this is not

A model of the routes' scheduling, file I/O or Git: that each route re-analyses
every unit when either table is not empty, and that tip resolution reads the
blobs it says it reads, are review premises bound by the Rust tests
`crates/qcore-audit/tests/bounds_transport.rs` and
`crates/qcore-audit/tests/checkpoint_cli.rs`.
-/

namespace QCore.BoundsTransport

open QCore.IndexExtent

/-! ## Refutation -/

/-- A call obligation of a bounds declaration in phase two: withdrawn (the
unstated call, unresolved) when the declaration is in the table and the call
is not in its own body; otherwise the judgement as decided. -/
def callJudgement (table : List Nat) (callee : Nat) (own : Bool)
    (decided : Outcome × Outcome) : Outcome × Outcome :=
  if !own && table.contains callee then (.unresolved 0, .unresolved 0) else decided

theorem the_empty_table_changes_nothing (c : Nat) (o : Bool) (d : Outcome × Outcome) :
    callJudgement [] c o d = d := by
  simp [callJudgement]

theorem its_own_body_keeps_it (t : List Nat) (c : Nat) (d : Outcome × Outcome) :
    callJudgement t c true d = d := by
  simp [callJudgement]

theorem a_refuted_declaration_is_withdrawn (t : List Nat) (c : Nat) (d : Outcome × Outcome)
    (h : c ∈ t) : callJudgement t c false d = (.unresolved 0, .unresolved 0) := by
  simp [callJudgement, h]

/-- The withdrawal accuses nothing. -/
theorem a_withdrawal_never_accuses (t : List Nat) (c : Nat) (d : Outcome × Outcome)
    (h : c ∈ t) : (callJudgement t c false d).1 ≠ .violation true := by
  rw [a_refuted_declaration_is_withdrawn t c d h]
  simp

/-- A caller of a refuted declaration, outside its own body, is never `Safe`. -/
theorem a_caller_of_a_refuted_declaration_is_never_safe (js : List (Outcome × Outcome))
    (r : Nat) (t : List Nat) (c : Nat) (d : Outcome × Outcome) (h : c ∈ t)
    (hj : callJudgement t c false d ∈ js) : boundsVerdict js r ≠ .safe := by
  intro hs
  have := (safe_only_when_every_obligation_discharges js r hs).2 _ hj
  rw [a_refuted_declaration_is_withdrawn t c d h] at this
  simp [Outcome.clear] at this

/-- The bounds table is the refutation table of C06.4's two phases: a
declaration is in it exactly when some unit's body refuted it. -/
theorem mem_bounds_table_iff {U : Type} (refutes : U → List Nat) (units : List U) (f : Nat) :
    f ∈ QCore.RefutedContractWithdrawal.table refutes units ↔ ∃ u ∈ units, f ∈ refutes u :=
  QCore.RefutedContractWithdrawal.mem_table_iff refutes units f

/-- Phase two finds the table phase one found: the evidence is computed under
the declarations as loaded, whatever table is applied. -/
def phaseTable {U : Type} (refutesAsLoaded : U → List Nat) (units : List U)
    (_applied : List Nat) : List Nat :=
  QCore.RefutedContractWithdrawal.table refutesAsLoaded units

theorem the_table_is_stable_across_phases {U : Type} (r : U → List Nat)
    (units : List U) (t : List Nat) : phaseTable r units t = phaseTable r units [] := by
  simp [phaseTable]

/-! ## Bounds publication fixpoint (card BOUNDS-REFUTED-TABLE-FIXPOINT-UNCHECKED)

Symmetric with `QCore.RefutedContractWithdrawal.publication` (card FQ-47):
a completed second phase publishes its bounds rows only when every bounds
declaration those rows refute is in the bounds table the phase applied
(`boundsPublication`); otherwise the run is refused fail-closed, since a
bounds declaration refuted outside the applied table kept serving its callers
in that phase. -/

/-- The route's decision on a published phase that applied bounds refutation
table `applied` and whose rows refute `published`
(Rust: `refuted_contracts::bounds_settled`). -/
def boundsPublication (applied published : List Nat) :
    QCore.RefutedContractWithdrawal.Publication :=
  QCore.RefutedContractWithdrawal.publication applied published

/-- A phase is published exactly when its bounds refutations are a subset of
the bounds table it applied. -/
theorem bounds_publication_settled_iff (applied published : List Nat) :
    boundsPublication applied published = .settled ↔ ∀ f ∈ published, f ∈ applied :=
  QCore.RefutedContractWithdrawal.publication_settled_iff applied published

/-- Fail-closed: a bounds refutation published outside the applied bounds
table refuses the run. -/
theorem a_bounds_refutation_outside_the_table_refuses (applied published : List Nat) (f : Nat)
    (found : f ∈ published) (outside : f ∉ applied) :
    boundsPublication applied published = .refused :=
  QCore.RefutedContractWithdrawal.a_refutation_outside_the_table_refuses
    applied published f found outside

/-- A settled bounds publication never certifies a caller of a declaration the
published rows refute: under the applied bounds table, every such caller
outside the defining body is never `Safe`. -/
theorem a_settled_bounds_publication_never_certifies_a_refuted_caller
    (applied published : List Nat)
    (hSettled : boundsPublication applied published = .settled)
    (js : List (Outcome × Outcome)) (r : Nat) (c : Nat) (d : Outcome × Outcome)
    (hFound : c ∈ published) (hj : callJudgement applied c false d ∈ js) :
    boundsVerdict js r ≠ .safe :=
  a_caller_of_a_refuted_declaration_is_never_safe js r applied c d
    ((bounds_publication_settled_iff applied published).mp hSettled c hFound) hj

/-- Refuting fewer bounds declarations than applied is settled: over-holding
only leaves more calls unresolved. -/
theorem a_bounds_phase_refuting_less_is_settled (applied published : List Nat)
    (sub : ∀ f ∈ published, f ∈ applied) : boundsPublication applied published = .settled :=
  (bounds_publication_settled_iff applied published).mpr sub

/-- When phase two's evidence is stable across phases (`phaseTable`), the
bounds publication check is always settled. -/
theorem a_stable_bounds_table_is_always_settled {U : Type} (r : U → List Nat)
    (units : List U) :
    boundsPublication (phaseTable r units [])
      (phaseTable r units (phaseTable r units [])) = .settled := by
  rw [the_table_is_stable_across_phases]
  exact (bounds_publication_settled_iff _ _).mpr (fun _ h => h)

/-- Non-vacuity: a bounds declaration refuted only in phase two, outside the
applied bounds table, would have certified its caller as `Safe`; the route
refuses that phase, and settles once the table holds it (or when phase two
refutes less). -/
theorem an_unsettled_bounds_phase_would_have_certified_its_caller :
    boundsVerdict [callJudgement [] 7 false (.inBounds, .inBounds)] 0 = .safe ∧
      boundsPublication [] [7] = .refused ∧
      boundsPublication [8] [8, 7] = .refused ∧
      boundsPublication [7] [7] = .settled ∧
      boundsPublication [7, 8] [] = .settled := by
  decide

/-! ## Tips -/

/-- Why a bounds tip entry is not in force. -/
inductive TipReason where
  | contractChanged | tipUnresolved | sourceChanged
  deriving DecidableEq, Repr

/-- The C06.2 tip decision (`QCore.ContractTipMode.decision`'s order: the
text, then resolution, then the sites). -/
def tipDecision (textMatches resolved sitesEqual : Bool) : Option TipReason :=
  if !textMatches then some .contractChanged
  else if !resolved then some .tipUnresolved
  else if !sitesEqual then some .sourceChanged
  else none

/-- The declaration's pin as the bounds standing reads it. -/
def tipPin (textMatches resolved sitesEqual : Bool) : QCore.BoundsPinHold.Pin :=
  match tipDecision textMatches resolved sitesEqual with
  | none => .inForce
  | some .contractChanged => .mismatch .contractChanged
  | some _ => .mismatch .sourceChanged

theorem a_tip_is_in_force_iff (t r s : Bool) :
    tipPin t r s = .inForce ↔ t = true ∧ r = true ∧ s = true := by
  cases t <;> cases r <;> cases s <;> simp [tipPin, tipDecision]

/-- An unresolved tip, a changed text or other sites hold the declaration. -/
theorem an_out_of_force_tip_is_held (rv t r s : Bool) (h : ¬ (t = true ∧ r = true ∧ s = true)) :
    QCore.BoundsPinHold.standing rv (tipPin t r s) = .held := by
  cases rv <;> cases t <;> cases r <;> cases s <;> simp_all [tipPin, tipDecision,
    QCore.BoundsPinHold.standing]

/-- A tip in force is listed as an assumption of the run, and only then. -/
def listedAssumption (t r s : Bool) : Bool := tipPin t r s == .inForce

theorem a_tip_assumption_is_listed_iff_in_force (t r s : Bool) :
    listedAssumption t r s = true ↔ t = true ∧ r = true ∧ s = true := by
  rw [← a_tip_is_in_force_iff]
  simp [listedAssumption]

/-! ## Checkpoints (schema 6, card FL-02) -/

/-- A checkpoint's bounds identity: `none` when recorded without
`QCORE_BOUNDS_PROPERTY`, `some ⟨envDigest, tableDigest⟩` when recorded with it. -/
structure BoundsCheckpointId where
  envDigest : Nat
  tableDigest : Nat
  deriving DecidableEq, Repr

/-- Why a cached checkpoint cannot be reused or two checkpoints cannot compose
with respect to the bounds selection. -/
inductive CheckpointMismatch where
  | boundsSelection
  | boundsRefutationTable
  | boundsEnvironment
  deriving DecidableEq, Repr

/-- The bounds-identity check in `checkpoint_run::run_difference` and
`compose::disagreement`. -/
def boundsIdentityMismatch (recorded current : Option BoundsCheckpointId) :
    Option CheckpointMismatch :=
  match recorded, current with
  | none, none => none
  | some _, none | none, some _ => some .boundsSelection
  | some r, some c =>
    if r.tableDigest != c.tableDigest then some .boundsRefutationTable
    else if r.envDigest != c.envDigest then some .boundsEnvironment
    else none

/-- Whether checkpoints carrying `carried` may compose a run where bounds
selection is `requested`. -/
def admitsBoundsComposition (carried : Option BoundsCheckpointId) (requested : Bool) : Bool :=
  !requested || carried.isSome

theorem checkpoint_reused_iff_identity_equal (r c : Option BoundsCheckpointId) :
    boundsIdentityMismatch r c = none ↔ r = c := by
  cases r with
  | none =>
    cases c <;> simp [boundsIdentityMismatch]
  | some rv =>
    cases c with
    | none => simp [boundsIdentityMismatch]
    | some cv =>
      cases rv with
      | mk re rt =>
        cases cv with
        | mk ce ct =>
          simp only [boundsIdentityMismatch, bne_iff_ne, ne_eq]
          by_cases ht : rt = ct
          · subst ht
            by_cases he : re = ce
            · subst he; simp
            · simp [he]
          · simp [ht]

theorem changed_bounds_env_refuses_reuse (e1 e2 t : Nat) (h : e1 ≠ e2) :
    boundsIdentityMismatch (some ⟨e1, t⟩) (some ⟨e2, t⟩) = some .boundsEnvironment := by
  simp [boundsIdentityMismatch, h]

theorem changed_bounds_table_refuses_reuse (e1 e2 t1 t2 : Nat) (h : t1 ≠ t2) :
    boundsIdentityMismatch (some ⟨e1, t1⟩) (some ⟨e2, t2⟩) = some .boundsRefutationTable := by
  simp [boundsIdentityMismatch, h]

theorem selection_mismatch_refuses_reuse (cid : BoundsCheckpointId) :
    boundsIdentityMismatch none (some cid) = some .boundsSelection ∧
    boundsIdentityMismatch (some cid) none = some .boundsSelection := by
  simp [boundsIdentityMismatch]

theorem composition_refuses_bounds_without_carried_selection :
    admitsBoundsComposition none true = false := by
  decide

theorem composition_admits_bounds_when_carried (cid : BoundsCheckpointId) :
    admitsBoundsComposition (some cid) true = true := by
  simp [admitsBoundsComposition]

/-! ## G05a bounds inclusion and inheritance (card FL-02) -/

/-- A bounds count resolved to a positional parameter index or a constant. -/
inductive PosCount where
  | const (n : Nat)
  | param (idx : Nat)
  deriving DecidableEq, Repr

/-- A quant-check bound term resolved to a positional parameter index. -/
structure PosBoundTerm where
  const : Int
  formal : Option Nat
  deriving DecidableEq, Repr

/-- A quant-check predicate resolved to positional parameter indices. -/
inductive PosQuantPred where
  | cmp (rel : Nat) (bound : PosBoundTerm)
  | and (l r : PosQuantPred)
  | or (l r : PosQuantPred)
  deriving DecidableEq, Repr

/-- One positional bounds clause for the agreement gate. -/
structure PosBoundsClause where
  reviewed : Bool
  paramIdx : Nat
  count : Option PosCount
  pred : Option PosQuantPred
  deriving DecidableEq, Repr

/-- A positional bounds declaration for the bounds-v1 agreement gate. -/
structure PosBoundsDecl where
  arity : Nat
  contractReviewed : Bool
  clauses : List PosBoundsClause
  deriving DecidableEq, Repr

/-- The bounds-v1 agreement gate (`bounds_contract::bounds_declarations_agree`). -/
def boundsAgreement (child parent : PosBoundsDecl) : Bool :=
  child == parent

/-- Whether a declaration carries a review hold (`bounds_review_pending`). -/
def declReviewHeld (d : PosBoundsDecl) : Bool :=
  d.contractReviewed || d.clauses.any (fun c => c.reviewed)

/-- Effective pin standing of an inherited bounds declaration: `elaboratedDigest`
is computed from the elaborated child text, so a changed parent changes it. -/
def inheritedPinStanding (d : PosBoundsDecl) (elaboratedDigest pinnedDigest : Nat)
    (sitesMatch : Bool) : Standing :=
  let pin :=
    if elaboratedDigest != pinnedDigest then .mismatch .contractChanged
    else if !sitesMatch then .mismatch .sourceChanged
    else .inForce
  QCore.BoundsPinHold.standing (declReviewHeld d) pin

theorem agreement_preserves_review_hold (child parent : PosBoundsDecl)
    (h : boundsAgreement child parent = true) :
    declReviewHeld child = declReviewHeld parent := by
  have heq : child = parent := beq_iff_eq.mp h
  rw [heq]

theorem inherited_review_marker_holds_child (child parent : PosBoundsDecl)
    (hAgree : boundsAgreement child parent = true)
    (hRev : declReviewHeld parent = true)
    (e p : Nat) (s : Bool) :
    inheritedPinStanding child e p s = .held := by
  have hc : declReviewHeld child = true := by
    rw [agreement_preserves_review_hold child parent hAgree, hRev]
  simp [inheritedPinStanding, hc, QCore.BoundsPinHold.standing]

theorem changed_parent_invalidates_child_pin (child : PosBoundsDecl)
    (e p : Nat) (s : Bool) (h : e ≠ p) :
    inheritedPinStanding child e p s = .held := by
  have hne : (e != p) = true := bne_iff_ne.mpr h
  cases hr : declReviewHeld child <;>
    simp [inheritedPinStanding, hne, hr, QCore.BoundsPinHold.standing]

theorem disagreeing_quant_pred_refused (a : Nat) (r : Bool) (pIdx : Nat)
    (pr1 pr2 : PosQuantPred) (h : pr1 ≠ pr2) :
    boundsAgreement ⟨a, r, [⟨false, pIdx, none, some pr1⟩]⟩
      ⟨a, r, [⟨false, pIdx, none, some pr2⟩]⟩ = false := by
  simp [boundsAgreement, h]

theorem disagreeing_count_refused (a : Nat) (r : Bool) (pIdx : Nat)
    (c1 c2 : PosCount) (h : c1 ≠ c2) :
    boundsAgreement ⟨a, r, [⟨false, pIdx, some c1, none⟩]⟩
      ⟨a, r, [⟨false, pIdx, some c2, none⟩]⟩ = false := by
  simp [boundsAgreement, h]

theorem dropped_review_marker_refused (a : Nat) (cs : List PosBoundsClause) :
    boundsAgreement ⟨a, false, cs⟩ ⟨a, true, cs⟩ = false := by
  simp [boundsAgreement]

/-! ## Vectors shared with Rust (`crates/qcore-audit/tests/bounds_transport.rs`) -/

/-- (text matches, resolved, sites equal, reason). -/
def tipVectors : List (Bool × Bool × Bool × Option TipReason) := [
  (true, true, true, none),
  (true, true, false, some .sourceChanged),
  (true, false, true, some .tipUnresolved),
  (false, true, true, some .contractChanged),
  (false, false, false, some .contractChanged)
]

theorem tip_vectors_hold :
    tipVectors.all (fun (t, r, s, x) => tipDecision t r s == x) = true := by decide

theorem tip_vectors_count : tipVectors.length = 5 := by decide

/-- (recorded, current, expected mismatch) for schema-6 bounds checkpoint identity, bound
to `run_difference` and `compose::disagreement` by the `checkpoint_vectors_match_lean`
unit tests in `crates/qcore-audit/src/checkpoint_run.rs` and `compose.rs`. -/
def checkpointVectors :
    List (Option BoundsCheckpointId × Option BoundsCheckpointId × Option CheckpointMismatch) := [
  (none, none, none),
  (some ⟨1, 10⟩, some ⟨1, 10⟩, none),
  (none, some ⟨1, 10⟩, some .boundsSelection),
  (some ⟨1, 10⟩, none, some .boundsSelection),
  (some ⟨1, 10⟩, some ⟨2, 10⟩, some .boundsEnvironment),
  (some ⟨1, 10⟩, some ⟨1, 20⟩, some .boundsRefutationTable),
  (some ⟨1, 10⟩, some ⟨2, 20⟩, some .boundsRefutationTable)
]

theorem checkpoint_vectors_hold :
    checkpointVectors.all (fun (r, c, x) => boundsIdentityMismatch r c == x) = true := by decide

theorem checkpoint_vectors_count : checkpointVectors.length = 7 := by decide

end QCore.BoundsTransport

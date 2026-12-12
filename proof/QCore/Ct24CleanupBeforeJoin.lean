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

import QCore.CleanupTaskComposition
import QCore.ReadShare

/-!
# CTP-8 — CT24 case-bound proof leg ("Cleanup destroys an owner before child join")

Route (b) binding: binds `compiler/tests/fixtures/ct/CT24/case.qr` (on
`source.epoch.tasks.v1`) to `QCore.ReadShare`, `QCore.ErrorRegion`, and
`QCore.CleanupTaskComposition`.

CT24's parent allocates `owner` (resource 1), lends its worker (child 2) a
counted `FULL` (`1024`) read share at the spawn, and then — directly in the
exact `Result::Ok` arm before the join — executes a handled `error region`
whose pack adopts `owner` with parent-local credit remainder `3`. Erasure
places `drop owner;` at the region's own source position, where the unedited
scoped-task ledger refuses the release at `Q600 LoanOutstanding`.

This module lifts `QCore.CleanupTaskComposition.executeCleanup` onto
`QCore.ReadShare`'s counted read-share ledger (`FULL = 1024`), proves that
releasing an owner while any counted read share is outstanding refuses in every
run (and therefore no admissible model run contains CT24's shape), cross-checks
agreement with `QCore.CleanupTaskComposition`, pins `ct24_refusal_digest`, and
proves both controls (`after_join.qr` and `independent_owner.qr`) admitted with
distinct digests.

Scope boundary: this leg covers the composed cleanup-release refusal rule on
CT24's artifact (the erased `drop owner;` against the counted read-share
ledger). The refused artifact stops at `task_ledger_check` before epoch
lowering or C emission, so no epoch-bound or native-execution refinement is
claimed, and faithful Rust-to-Lean correspondence remains evidence rule 28's
review premise.
-/

namespace QCore.Ct24CleanupBeforeJoin

open QCore.ErrorRegion

def DIGEST_SEED : Nat := 1469598103934665603
def DIGEST_MUL : Nat := 1000003
def DIGEST_MOD : Nat := 2 ^ 64

def mixCodes (codes : List Nat) : Nat :=
  codes.foldl (fun acc code => (acc * DIGEST_MUL + code + 1) % DIGEST_MOD) DIGEST_SEED

/-- Steps extracted from the erased task IR and composed region of CT24 and its
controls: allocation, counted read-share lend/reclaim, and the region's
synthesized cleanup release (`drop owner;` + pack discharge). -/
inductive CleanupStep where
  | alloc (owner resource : Nat)
  | lend (resource creator borrower share : Nat)
  | reclaim (resource owner borrower share : Nat)
  | cleanupRelease (task resource remainder : Nat)
  deriving DecidableEq, Repr

def encodeStep : CleanupStep → Nat
  | .alloc owner resource => 1 + 8 * (owner + 64 * resource)
  | .lend resource creator borrower share =>
      2 + 8 * (resource + 64 * (creator + 64 * (borrower + 64 * share)))
  | .reclaim resource owner borrower share =>
      3 + 8 * (resource + 64 * (owner + 64 * (borrower + 64 * share)))
  | .cleanupRelease task resource remainder =>
      4 + 8 * (task + 64 * (resource + 64 * remainder))

def mixSteps (steps : List CleanupStep) : Nat :=
  mixCodes (steps.map encodeStep)

/-- Composed cleanup-and-share state: the counted read-share custody ledger
plus the last completed cleanup-pack discharge, if any. -/
structure State where
  custody : QCore.ReadShare.Custody
  discharged : Option DischargeResult

def emptyState : State :=
  { custody := fun _ => none, discharged := none }

/-- One transition of the composed cleanup/share ledger. A `cleanupRelease`
runs `QCore.ReadShare.release` first and only discharges the opened cleanup
pack when the task ledger admits that release, mirroring
`QCore.CleanupTaskComposition.executeCleanup` over counted read shares. -/
def step (s : State) : CleanupStep → Option State
  | .alloc owner resource =>
      some { s with custody := fun r => if r = resource then some (.owned owner) else s.custody r }
  | .lend resource creator borrower share =>
      (QCore.ReadShare.lend s.custody resource creator (.borrower borrower) share).map
        (fun c => { s with custody := c })
  | .reclaim resource owner borrower share =>
      (QCore.ReadShare.reclaim s.custody resource owner (.borrower borrower) share).map
        (fun c => { s with custody := c })
  | .cleanupRelease task resource remainder => do
      let afterRelease ← QCore.ReadShare.release s.custody resource task
      let pack : CleanupPack :=
        { region := 1, error := 1, baseline := [], actions := [resource], creditRemainder := remainder }
      let result ← discharge (.opened pack)
      pure { custody := afterRelease, discharged := some result }

def replayFrom (s : State) : List CleanupStep → Option State
  | [] => some s
  | st :: rest =>
      match step s st with
      | none => none
      | some next => replayFrom next rest

def replay (steps : List CleanupStep) : Option State :=
  replayFrom emptyState steps

theorem replayFrom_append (s : State) (xs ys : List CleanupStep) :
    replayFrom s (xs ++ ys) = (replayFrom s xs).bind (fun u => replayFrom u ys) := by
  induction xs generalizing s with
  | nil => rfl
  | cons x rest ih =>
      simp only [List.cons_append, replayFrom]
      cases h : step s x with
      | none => rfl
      | some next => exact ih next

/-- General refusal theorem: whenever `resource` carries an outstanding counted
read share, a cleanup release of `resource` by its owner refuses. -/
theorem cleanupRelease_while_lent_refuses
    (s : State) {resource owner remainder : Nat}
    {shares : List (QCore.ReadShare.Holder × Nat)}
    (lent : s.custody resource = some (.loaned owner shares)) :
    step s (.cleanupRelease owner resource remainder) = none := by
  have hNoRelease :=
    (QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority s.custody lent owner).2.2
  simp [step, hNoRelease]

/-- Equivalently, no admissible model run contains a cleanup release of an
owner while a counted read share lent to an unjoined child is outstanding. -/
theorem no_admissible_run_contains_cleanup_before_reclaim
    (prefixSteps suffixSteps : List CleanupStep) (s : State)
    {resource owner remainder : Nat}
    {shares : List (QCore.ReadShare.Holder × Nat)}
    (reached : replay prefixSteps = some s)
    (lent : s.custody resource = some (.loaned owner shares)) :
    replay (prefixSteps ++ .cleanupRelease owner resource remainder :: suffixSteps) = none := by
  rw [replay, replayFrom_append]
  change (replay prefixSteps).bind
    (fun u => replayFrom u (.cleanupRelease owner resource remainder :: suffixSteps)) = none
  rw [reached]
  simp [replayFrom, cleanupRelease_while_lent_refuses s lent]

/-! ## CT24's own shape and controls -/

/-- CT24 (`case.qr`): parent 0 allocates `owner` (1), lends child 2 a `FULL`
(`1024`) read share, then executes the handled cleanup region adopting `owner`
with remainder `3` before the join. -/
def ct24Steps : List CleanupStep :=
  [.alloc 0 1, .lend 1 0 2 1024, .cleanupRelease 0 1 3]

/-- CT24 control 1 (`after_join.qr`): the same loan and cleanup, with the join
(reclaim) moved before the cleanup region. -/
def ct24AfterJoinSteps : List CleanupStep :=
  [.alloc 0 1, .lend 1 0 2 1024, .reclaim 1 0 2 1024, .cleanupRelease 0 1 3]

/-- CT24 control 2 (`independent_owner.qr`): parent 0 allocates `owner` (1) and
runs the cleanup region before joining a scalar-copy worker that holds no share
of `owner`. -/
def ct24IndependentOwnerSteps : List CleanupStep :=
  [.alloc 0 1, .cleanupRelease 0 1 3]

/-- Two-resource attribution shape: resource 1 remains loaned to child 2 while
parent 0 cleans independent resource 3 before join. -/
def ct24TwoResourceIndependentSteps : List CleanupStep :=
  [.alloc 0 1, .lend 1 0 2 1024, .alloc 0 3, .cleanupRelease 0 3 3]

/-- Pinned digest of CT24's extracted refusal shape, cross-checked against
`compiler/tests/ct24_proof_leg.rs::CT24_LEAN_REFUSAL_DIGEST` by
`compiler/tests/proof_leg_digests.rs`. -/
theorem ct24_refusal_digest : mixSteps ct24Steps = 9020470589488188681 := by decide

/-- CT24's own shape is refused by the counted read-share task ledger at the
region's synthesized release (via `no_admissible_run_contains_cleanup_before_reclaim`
and `QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority`). -/
theorem ct24_cleanup_before_join_is_refused : replay ct24Steps = none := by
  have hSome : (replay (ct24Steps.take 2)).isSome = true := by decide
  obtain ⟨s, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hLoaned : s.custody 1 = some (.loaned 0 [(.borrower 2, 1024)]) := by
    have hVal : (replay (ct24Steps.take 2)).map (fun u => u.custody 1) =
        some (some (.loaned 0 [(.borrower 2, 1024)])) := by decide
    rw [hRun] at hVal
    exact Option.some.inj hVal
  have hSplit : ct24Steps = ct24Steps.take 2 ++ [.cleanupRelease 0 1 3] := rfl
  rw [hSplit]
  exact no_admissible_run_contains_cleanup_before_reclaim (ct24Steps.take 2) [] s hRun hLoaned

/-- CT24's pre-join state also instantiates `QCore.CleanupTaskComposition`'s
whole-loan refusal theorem directly. -/
def ct24CompositionState : QCore.CleanupTaskComposition.State :=
  { pack :=
      { region := 1, error := 1, baseline := [], actions := [1], creditRemainder := 3 }
    custody := fun r => if r = 1 then some (.loaned 0 2) else none
    childGrant := 4096 }

theorem ct24_cleanup_task_composition_refuses :
    QCore.CleanupTaskComposition.executeCleanup ct24CompositionState 1 0 = none :=
  QCore.CleanupTaskComposition.cleanup_of_the_lent_owner_before_join_refuses
    ct24CompositionState rfl

/-- Control 1 (`after_join.qr`) is admitted and discharges `owner` with
abandoned credit remainder `3`. -/
theorem ct24_after_join_control_is_admitted :
    ∃ final, replay ct24AfterJoinSteps = some final ∧
      final.discharged = some
        { ledger := []
          cleanupTrace := [1]
          abandonedCredit := 3
          capability := .consumed } := by
  have hSome : (replay ct24AfterJoinSteps).isSome = true := by decide
  obtain ⟨final, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hDis : (replay ct24AfterJoinSteps).map (fun u => u.discharged) =
      some (some { ledger := [], cleanupTrace := [1], abandonedCredit := 3,
                   capability := .consumed }) := by decide
  rw [hRun] at hDis
  exact ⟨final, hRun, Option.some.inj hDis⟩

/-- Control 2 (`independent_owner.qr`) is admitted before join and discharges
`owner` with abandoned credit remainder `3`. -/
theorem ct24_independent_owner_control_is_admitted :
    ∃ final, replay ct24IndependentOwnerSteps = some final ∧
      final.discharged = some
        { ledger := []
          cleanupTrace := [1]
          abandonedCredit := 3
          capability := .consumed } := by
  have hSome : (replay ct24IndependentOwnerSteps).isSome = true := by decide
  obtain ⟨final, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hDis : (replay ct24IndependentOwnerSteps).map (fun u => u.discharged) =
      some (some { ledger := [], cleanupTrace := [1], abandonedCredit := 3,
                   capability := .consumed }) := by decide
  rw [hRun] at hDis
  exact ⟨final, hRun, Option.some.inj hDis⟩

/-- Cleaning an independent resource while another resource stays loaned
succeeds and preserves the live counted share on resource 1. -/
theorem ct24_two_resource_independent_cleanup_preserves_loan :
    ∃ final, replay ct24TwoResourceIndependentSteps = some final ∧
      final.custody 1 = some (.loaned 0 [(.borrower 2, 1024)]) ∧
      final.discharged = some
        { ledger := []
          cleanupTrace := [3]
          abandonedCredit := 3
          capability := .consumed } := by
  have hSome : (replay ct24TwoResourceIndependentSteps).isSome = true := by decide
  obtain ⟨final, hRun⟩ := Option.isSome_iff_exists.mp hSome
  have hCust : (replay ct24TwoResourceIndependentSteps).map (fun u => u.custody 1) =
      some (some (.loaned 0 [(.borrower 2, 1024)])) := by decide
  have hDis : (replay ct24TwoResourceIndependentSteps).map (fun u => u.discharged) =
      some (some { ledger := [], cleanupTrace := [3], abandonedCredit := 3,
                   capability := .consumed }) := by decide
  rw [hRun] at hCust hDis
  exact ⟨final, hRun, Option.some.inj hCust, Option.some.inj hDis⟩

/-- Neither admitting control collides with CT24's pinned refusal digest. -/
theorem ct24_controls_have_distinct_digests :
    mixSteps ct24AfterJoinSteps ≠ mixSteps ct24Steps ∧
      mixSteps ct24IndependentOwnerSteps ≠ mixSteps ct24Steps := by
  decide

end QCore.Ct24CleanupBeforeJoin

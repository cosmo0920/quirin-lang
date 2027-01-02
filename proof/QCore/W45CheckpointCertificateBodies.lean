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

/-!
# Checkpoint certificate binding outcomes without fabricated bodies (card `W45-CHECKPOINT-CERTIFICATE-BODIES`)

Formalizes the fail-closed soundness properties of `W45-CHECKPOINT-CERTIFICATE-BODIES`:

* **Closed binding-outcome derivation (`deriveCertificateRecord`)**: each unit
  checkpoint records only its certificate binding outcome (`publishedSafe`,
  `bindingRefused`, or `notPublished`), its `compile_task_identity` digest, and
  any binding-refusal reason — never a `LegacySafetyCertificate` body or
  interprocedural callee summary. A `Safe` row without a `compile_task_identity`
  digest or with a binding-refusal reason is refused fail-closed.
* **Section-to-row consistency validation (`validateCertificateOutcomes`)**:
  verification and composition check that every unit's `CertificateRecord`
  matches the outcome derived from its `preparation`, `lowering`, and `verdicts`
  steps. Any tampered outcome, altered `compile_task_identity` digest, or
  mismatched unit count is refused fail-closed.
* **Fingerprint / environment mismatch invalidation on resume**: a checkpoint
  whose run identity (including environment), unit fingerprint (including
  compile configuration / `compile_task_identity`), digest integrity, or
  certificate outcome validation fails is never reused and forces recomputation.
  Under `Determined`, reuse preserves both the row and its certificate binding
  outcome.
* **Composition preservation and non-fabrication**: composition refuses any
  checkpoint set containing an invalid certificate section, preserves the
  four-value verdict join (`Safe < Pending < Unknown < Unsafe`), and never
  fabricates certificate bodies or callee summaries.

Corresponds to:
* `crates/qcore-audit/src/checkpoint.rs` (`CertificateOutcome`, `CertificateRecord`,
  `derive_certificate_record`, `validate_certificate_outcomes`)
* `crates/qcore-audit/src/checkpoint_run.rs` (`GroupBuilder::absorb`, `reuse_decision`)
* `crates/qcore-audit/src/compose.rs` (`open_members`, `compose_to`)
* `crates/qcore-audit/tests/w45_checkpoint_certificate_bodies.rs`
-/

namespace QCore.W45CheckpointCertificateBodies

/-! ## 1. Closed certificate binding outcomes and fail-closed derivation -/

/-- Four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`, §L21.2). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join on the four-value verdict lattice (`Safe` is identity). -/
def Verdict.join : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

def Verdict.fold : List Verdict → Verdict
  | [] => .safe
  | v :: vs => v.join (Verdict.fold vs)

theorem Verdict.join_assoc (a b c : Verdict) :
    (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem Verdict.safe_join (a : Verdict) : Verdict.safe.join a = a := by
  cases a <;> rfl

theorem Verdict.fold_append (xs ys : List Verdict) :
    Verdict.fold (xs ++ ys) = (Verdict.fold xs).join (Verdict.fold ys) := by
  induction xs with
  | nil => simp [Verdict.fold, Verdict.safe_join]
  | cons x rest ih =>
    simp only [List.cons_append, Verdict.fold]
    rw [ih, Verdict.join_assoc]

/-- Closed certificate binding outcome recorded in a checkpoint's `certificates`
    section (matches `checkpoint::CertificateOutcome`). -/
inductive CertificateOutcome where
  | publishedSafe
  | bindingRefused
  | notPublished
  deriving DecidableEq, Repr

/-- Unit row status as carried in the `verdicts` step. -/
inductive RowStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  | dataOnly
  | gatewayFailure
  deriving DecidableEq, Repr

/-- Map a unit row status to its four-value verdict (`dataOnly` is `Safe`,
    `gatewayFailure` fails closed to `Unknown`). -/
def RowStatus.toVerdict : RowStatus → Verdict
  | .safe => .safe
  | .pending => .pending
  | .unknown => .unknown
  | .unsafe_ => .unsafe_
  | .dataOnly => .safe
  | .gatewayFailure => .unknown

/-- Inputs read from a unit's `preparation`, `lowering`, and `verdicts` steps
    to derive its `CertificateRecord`. -/
structure RowBindingInputs where
  file : String
  status : RowStatus
  bindingRefusalReason : Option String
  compileTaskIdentityDigest : Option String
  deriving DecidableEq, Repr

/-- One unit's certificate binding outcome record in a `.qo` checkpoint.
    Deliberately carries no certificate body and no callee summary. -/
structure CertificateRecord where
  file : String
  outcome : CertificateOutcome
  compileTaskIdentityDigest : Option String
  reason : Option String
  deriving DecidableEq, Repr

/-- Fail-closed derivation matching `checkpoint::derive_certificate_record`:
    * `Safe` with a binding refusal → refused (`none`)
    * `Safe` without a `compile_task_identity` digest → refused (`none`)
    * `Safe` with a `compile_task_identity` digest and no refusal → `publishedSafe`
    * non-`Safe` with a binding refusal → `bindingRefused`
    * non-`Safe` without a binding refusal → `notPublished` -/
def deriveCertificateRecord (inp : RowBindingInputs) : Option CertificateRecord :=
  match inp.status, inp.bindingRefusalReason, inp.compileTaskIdentityDigest with
  | .safe, some _, _ => none
  | .safe, none, none => none
  | .safe, none, some cti =>
      some {
        file := inp.file
        outcome := .publishedSafe
        compileTaskIdentityDigest := some cti
        reason := none
      }
  | _, some r, cti =>
      some {
        file := inp.file
        outcome := .bindingRefused
        compileTaskIdentityDigest := cti
        reason := some r
      }
  | _, none, cti =>
      some {
        file := inp.file
        outcome := .notPublished
        compileTaskIdentityDigest := cti
        reason := none
      }

theorem safe_with_binding_refusal_refused (inp : RowBindingInputs) (r : String)
    (hs : inp.status = .safe) (hr : inp.bindingRefusalReason = some r) :
    deriveCertificateRecord inp = none := by
  cases inp with
  | mk f st br cti =>
    simp only at hs hr
    subst hs; subst hr
    rfl

theorem safe_without_cti_refused (inp : RowBindingInputs)
    (hs : inp.status = .safe) (hcti : inp.compileTaskIdentityDigest = none) :
    deriveCertificateRecord inp = none := by
  cases inp with
  | mk f st br cti =>
    simp only at hs hcti
    subst hs; subst hcti
    cases br <;> rfl

theorem publishedSafe_requires_safe_and_cti (inp : RowBindingInputs) (rec : CertificateRecord)
    (hd : deriveCertificateRecord inp = some rec)
    (ho : rec.outcome = .publishedSafe) :
    inp.status = .safe ∧
    inp.bindingRefusalReason = none ∧
    rec.compileTaskIdentityDigest = inp.compileTaskIdentityDigest ∧
    rec.compileTaskIdentityDigest.isSome = true ∧
    rec.reason = none := by
  cases inp with
  | mk f st br cti =>
    cases st <;> cases br <;> cases cti <;>
      simp only [deriveCertificateRecord, Option.some.injEq, reduceCtorEq] at hd <;>
      (try contradiction) <;>
      (subst hd; simp at ho ⊢)

theorem bindingRefused_never_safe (inp : RowBindingInputs) (rec : CertificateRecord)
    (hd : deriveCertificateRecord inp = some rec)
    (ho : rec.outcome = .bindingRefused) :
    inp.status ≠ .safe ∧ rec.reason = inp.bindingRefusalReason := by
  cases inp with
  | mk f st br cti =>
    cases st <;> cases br <;> cases cti <;>
      simp only [deriveCertificateRecord, Option.some.injEq, reduceCtorEq] at hd <;>
      (try contradiction) <;>
      (subst hd; simp at ho ⊢)

theorem notPublished_never_safe (inp : RowBindingInputs) (rec : CertificateRecord)
    (hd : deriveCertificateRecord inp = some rec)
    (ho : rec.outcome = .notPublished) :
    inp.status ≠ .safe ∧ inp.bindingRefusalReason = none := by
  cases inp with
  | mk f st br cti =>
    cases st <;> cases br <;> cases cti <;>
      simp only [deriveCertificateRecord, Option.some.injEq, reduceCtorEq] at hd <;>
      (try contradiction) <;>
      (subst hd; simp at ho ⊢)

/-! ## 2. Section-to-row validation and tamper detection -/

/-- Validate that a checkpoint's `certificates` section matches its unit rows
    (matches `checkpoint::validate_certificate_outcomes`). -/
def validateCertificateOutcomes :
    List RowBindingInputs → List CertificateRecord → Bool
  | [], [] => true
  | inp :: inps, rec :: recs =>
      (deriveCertificateRecord inp == some rec) &&
        validateCertificateOutcomes inps recs
  | _, _ => false

theorem validateCertificateOutcomes_length_eq
    (inps : List RowBindingInputs) (recs : List CertificateRecord)
    (hv : validateCertificateOutcomes inps recs = true) :
    inps.length = recs.length := by
  induction inps generalizing recs with
  | nil =>
    cases recs with
    | nil => rfl
    | cons _ _ => simp [validateCertificateOutcomes] at hv
  | cons inp rest ih =>
    cases recs with
    | nil => simp [validateCertificateOutcomes] at hv
    | cons rec rrest =>
      simp only [validateCertificateOutcomes, Bool.and_eq_true] at hv
      simp [ih rrest hv.2]

theorem mismatched_length_refused
    (inps : List RowBindingInputs) (recs : List CertificateRecord)
    (hne : inps.length ≠ recs.length) :
    validateCertificateOutcomes inps recs = false := by
  cases hv : validateCertificateOutcomes inps recs with
  | false => rfl
  | true => exact False.elim (hne (validateCertificateOutcomes_length_eq inps recs hv))

theorem tampered_outcome_refused (inp : RowBindingInputs) (rec : CertificateRecord)
    (newOutcome : CertificateOutcome)
    (hd : deriveCertificateRecord inp = some rec)
    (hne : newOutcome ≠ rec.outcome) :
    validateCertificateOutcomes [inp] [{ rec with outcome := newOutcome }] = false := by
  simp only [validateCertificateOutcomes, hd, Bool.and_true, beq_eq_false_iff_ne]
  intro h
  have hrec : rec = { rec with outcome := newOutcome } := Option.some.inj h
  have ho : rec.outcome = newOutcome := congrArg CertificateRecord.outcome hrec
  exact hne ho.symm

theorem tampered_cti_digest_refused (inp : RowBindingInputs) (rec : CertificateRecord)
    (newCti : Option String)
    (hd : deriveCertificateRecord inp = some rec)
    (hne : newCti ≠ rec.compileTaskIdentityDigest) :
    validateCertificateOutcomes [inp] [{ rec with compileTaskIdentityDigest := newCti }] = false := by
  simp only [validateCertificateOutcomes, hd, Bool.and_true, beq_eq_false_iff_ne]
  intro h
  have hrec : rec = { rec with compileTaskIdentityDigest := newCti } := Option.some.inj h
  have hc : rec.compileTaskIdentityDigest = newCti :=
    congrArg CertificateRecord.compileTaskIdentityDigest hrec
  exact hne hc.symm

/-! ## 3. Fingerprint and environment mismatch invalidation on resume -/

/-- Run identity including environment, compiler, and contract-set digests. -/
structure RunId where
  contractsDigest : String
  compilerDigest : String
  environmentDigest : String
  deriving DecidableEq, Repr

/-- Per-unit fingerprint including the compile-configuration digest (which
    commits to `compile_task_identity`) and preparation facts. -/
structure UnitFp where
  file : String
  configurationDigest : String
  preparationDigest : String
  deriving DecidableEq, Repr

/-- A sealed checkpoint carrying identity, rows, certificate binding outcomes,
    and an integrity flag modeling SHA-256 verification. Deliberately carries
    no certificate body and no callee summary. -/
structure SealedCheckpoint where
  runId : RunId
  unitFps : List UnitFp
  rows : List RowBindingInputs
  certificates : List CertificateRecord
  digestValid : Bool
  deriving DecidableEq, Repr

/-- Verification gate corresponding to `CheckpointReader::verify`. -/
def checkpointValid (c : SealedCheckpoint) : Bool :=
  c.digestValid &&
    (c.unitFps.length == c.rows.length) &&
    validateCertificateOutcomes c.rows c.certificates

/-- Resume decision corresponding to `checkpoint_run::reuse_decision`. -/
inductive ResumeOutcome where
  | reuse (rows : List RowBindingInputs) (certs : List CertificateRecord)
  | recompute
  deriving DecidableEq, Repr

def reuseDecision (currentRun : RunId) (currentFps : List UnitFp)
    (stored : Option SealedCheckpoint) : ResumeOutcome :=
  match stored with
  | none => .recompute
  | some c =>
      if checkpointValid c && (c.runId == currentRun) && (c.unitFps == currentFps) then
        .reuse c.rows c.certificates
      else
        .recompute

theorem invalid_digest_forces_recompute (run : RunId) (fps : List UnitFp)
    (c : SealedCheckpoint) (hbad : c.digestValid = false) :
    reuseDecision run fps (some c) = .recompute := by
  simp [reuseDecision, checkpointValid, hbad]

theorem invalid_certificates_forces_recompute (run : RunId) (fps : List UnitFp)
    (c : SealedCheckpoint)
    (hbad : validateCertificateOutcomes c.rows c.certificates = false) :
    reuseDecision run fps (some c) = .recompute := by
  simp [reuseDecision, checkpointValid, hbad]

theorem environment_mismatch_forces_recompute (run : RunId) (fps : List UnitFp)
    (c : SealedCheckpoint) (hne : c.runId.environmentDigest ≠ run.environmentDigest) :
    reuseDecision run fps (some c) = .recompute := by
  have hrun : (c.runId == run) = false := by
    rw [beq_eq_false_iff_ne]
    intro heq
    exact hne (congrArg RunId.environmentDigest heq)
  simp [reuseDecision, hrun]

theorem fingerprint_mismatch_forces_recompute (run : RunId) (fps : List UnitFp)
    (c : SealedCheckpoint) (hne : c.unitFps ≠ fps) :
    reuseDecision run fps (some c) = .recompute := by
  have hfp : (c.unitFps == fps) = false := beq_eq_false_iff_ne.mpr hne
  simp [reuseDecision, hfp]

/-- Under a deterministic analysis (rows determined by `(runId, unitFps)`),
    reusing a checkpoint produced by that analysis yields the exact same rows
    and certificate binding outcomes as recomputation. -/
theorem reuse_preserves_binding_outcome
    (analyze : RunId → List UnitFp → List RowBindingInputs)
    (run : RunId) (fps : List UnitFp) (c : SealedCheckpoint)
    (hsealed : c.rows = analyze c.runId c.unitFps)
    (hreuse : reuseDecision run fps (some c) = .reuse c.rows c.certificates) :
    c.rows = analyze run fps ∧
    validateCertificateOutcomes (analyze run fps) c.certificates = true := by
  simp only [reuseDecision] at hreuse
  split at hreuse
  · rename_i hcond
    simp only [Bool.and_eq_true, beq_iff_eq, checkpointValid] at hcond
    have hv : validateCertificateOutcomes c.rows c.certificates = true := hcond.1.1.2
    have hrun : c.runId = run := hcond.1.2
    have hfps : c.unitFps = fps := hcond.2
    have hrows : c.rows = analyze run fps := by
      rw [hsealed, hrun, hfps]
    exact ⟨hrows, hrows ▸ hv⟩
  · cases hreuse

/-! ## 4. Composition preservation and non-fabrication of bodies/summaries -/

/-- What composition publishes: the ordered rows, the joined four-value verdict,
    and explicit empty lists witnessing that composition never fabricates
    certificate bodies or callee summaries. -/
structure ComposedPublication where
  rows : List RowBindingInputs
  verdict : Verdict
  fabricatedCertificateBodies : Nat
  fabricatedCalleeSummaries : Nat
  deriving DecidableEq, Repr

/-- Verdict of one checkpoint's unit rows. -/
def checkpointVerdict (c : SealedCheckpoint) : Verdict :=
  Verdict.fold (c.rows.map fun r => r.status.toVerdict)

/-- Compose a non-empty list of checkpoints from one run: fails closed (`none`)
    if the list is empty, if any checkpoint disagrees on `runId`, or if any
    checkpoint fails `checkpointValid` (including `validateCertificateOutcomes`). -/
def composeCheckpoints (cs : List SealedCheckpoint) : Option ComposedPublication :=
  match cs with
  | [] => none
  | first :: rest =>
      let allSameRun := rest.all fun c => c.runId == first.runId
      let allValid := cs.all checkpointValid
      if allSameRun && allValid then
        let allRows := (cs.map SealedCheckpoint.rows).flatten
        some {
          rows := allRows
          verdict := Verdict.fold (cs.map checkpointVerdict)
          fabricatedCertificateBodies := 0
          fabricatedCalleeSummaries := 0
        }
      else
        none

private theorem verdict_fold_map_flatten (rss : List (List RowBindingInputs)) :
    Verdict.fold (rss.map fun rs => Verdict.fold (rs.map fun r => r.status.toVerdict)) =
      Verdict.fold (rss.flatten.map fun r => r.status.toVerdict) := by
  induction rss with
  | nil => rfl
  | cons rs rest ih =>
    simp only [List.map_cons, List.flatten_cons, List.map_append, Verdict.fold, Verdict.fold_append]
    rw [ih]

/-- An admitted composition preserves the whole-run verdict join across all units. -/
theorem compose_preserves_verdict_join (cs : List SealedCheckpoint)
    (pub : ComposedPublication) (h : composeCheckpoints cs = some pub) :
    pub.verdict = Verdict.fold (pub.rows.map fun r => r.status.toVerdict) := by
  cases cs with
  | nil => simp [composeCheckpoints] at h
  | cons first rest =>
    simp only [composeCheckpoints] at h
    split at h
    · simp only [Option.some.injEq] at h
      subst h
      have hmap :
          ((first :: rest).map checkpointVerdict) =
            ((first :: rest).map SealedCheckpoint.rows).map
              (fun rs => Verdict.fold (rs.map fun r => r.status.toVerdict)) := by
        rw [List.map_map]
        rfl
      simp only [hmap]
      exact verdict_fold_map_flatten ((first :: rest).map SealedCheckpoint.rows)
    · cases h

/-- Composition never fabricates certificate bodies or callee summaries. -/
theorem compose_never_fabricates_bodies_or_summaries (cs : List SealedCheckpoint)
    (pub : ComposedPublication) (h : composeCheckpoints cs = some pub) :
    pub.fabricatedCertificateBodies = 0 ∧ pub.fabricatedCalleeSummaries = 0 := by
  cases cs with
  | nil => simp [composeCheckpoints] at h
  | cons first rest =>
    simp only [composeCheckpoints] at h
    split at h
    · simp only [Option.some.injEq] at h
      subst h
      exact ⟨rfl, rfl⟩
    · cases h

/-- Any checkpoint with invalid certificate outcomes causes composition to fail closed. -/
theorem compose_refuses_tampered_certificates (cs : List SealedCheckpoint)
    (c : SealedCheckpoint) (hmem : c ∈ cs)
    (hbad : validateCertificateOutcomes c.rows c.certificates = false) :
    composeCheckpoints cs = none := by
  cases cs with
  | nil => cases hmem
  | cons first rest =>
    simp only [composeCheckpoints]
    have hnotall : ((first :: rest).all checkpointValid) = false := by
      cases hall : ((first :: rest).all checkpointValid) with
      | false => rfl
      | true =>
        have hc : checkpointValid c = true := List.all_eq_true.mp hall c hmem
        simp [checkpointValid, hbad] at hc
    simp [hnotall]

/-- Disagreement on run identity (including environment or contracts) causes
    composition to fail closed. -/
theorem compose_refuses_run_mismatch (first second : SealedCheckpoint)
    (hne : second.runId ≠ first.runId) :
    composeCheckpoints [first, second] = none := by
  have hneq : (second.runId == first.runId) = false := beq_eq_false_iff_ne.mpr hne
  simp [composeCheckpoints, hneq]

/-! ## 5. Concrete witnesses -/

def safeRow : RowBindingInputs :=
  { file := "src/safe.c"
    status := .safe
    bindingRefusalReason := none
    compileTaskIdentityDigest := some "abc123" }

def refusedRow : RowBindingInputs :=
  { file := "src/refused.c"
    status := .unknown
    bindingRefusalReason := some "certificate context binding refused: compiler mismatch"
    compileTaskIdentityDigest := some "def456" }

theorem concrete_derivation_witness :
    deriveCertificateRecord safeRow =
      some { file := "src/safe.c"
             outcome := .publishedSafe
             compileTaskIdentityDigest := some "abc123"
             reason := none } ∧
    deriveCertificateRecord refusedRow =
      some { file := "src/refused.c"
             outcome := .bindingRefused
             compileTaskIdentityDigest := some "def456"
             reason := some "certificate context binding refused: compiler mismatch" } ∧
    deriveCertificateRecord { safeRow with compileTaskIdentityDigest := none } = none := by
  decide

end QCore.W45CheckpointCertificateBodies

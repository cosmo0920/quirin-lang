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
# No-build header provenance bound through preprocessed text (card `W44-NO-BUILD-HEADER-PROVENANCE`)

Formalizes the fail-closed header-provenance binding properties for no-build
(`quirin-audit contracts`) and gateway (`LegacySafetyCertificate`) verdicts:

* **Preprocessed-text and line-marked identity binding (`buildInputIdentity`)**:
  a certificate's effective input identity binds `raw_source_sha256`,
  `preprocessed_source_sha256`, `scope_evidence_sha256` (which hashes
  `line_marked_source` under `MainSourceDefinitions` and `preprocessed_source`
  under `PreprocessedTranslationUnit`), and `analysis_request_sha256` (including
  `include_paths`, `definitions`, `preprocessor_options`, and dialect).
* **Structural certificate containment (`checkCertificateSelfConsistent`)**:
  any tampering with `preprocessed_source`, `preprocessed_source_sha256`,
  `scope_evidence_sha256`, or `analysis_request_sha256`, or any reanalysis
  result other than `Safe`, is refused fail-closed.
* **Caller-context authentication across header mutations (`checkCertificateFor`)**:
  modifying an included header on disk (whether tracked or untracked/stale)
  changes `preprocessed_source` (or `line_marked_source` under
  `MainSourceDefinitions`), which changes the independently derived
  `ExpectedContext` and invalidates any prior certificate fail-closed, even when
  the `.c` raw source and function inventory are unchanged.
* **No-build checkpoint fingerprint invalidation (`checkpointReuseDecision`)**:
  `ContractsUnitFingerprint` / `UnitFingerprint` bind `preprocessed_sha256` and
  `PreparationFacts.line_marked_sha256`; any header mutation that alters either
  digest invalidates checkpoint reuse and forces recomputation, never reusing a
  stale verdict.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_c.rs` (`LegacyCertificateInputIdentity`,
  `LegacySafetyCertificate`, `check_legacy_safety_certificate`,
  `check_legacy_safety_certificate_for`, `legacy_certificate_expected_context`)
* `crates/qcore-audit/src/checkpoint.rs` (`UnitFingerprint`, `PreparationFacts`)
* `crates/qcore-audit/src/route_checkpoints.rs` (`ContractsUnitFingerprint`)
* `crates/qcore-audit/src/no_build.rs` (`PreparedNoBuildUnit`)
* `crates/qcore-c-gateway/tests/w44_no_build_header_provenance.rs`
-/

namespace QCore.W44NoBuildHeaderProvenance

/-! ## 1. Four-value verdict lattice -/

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

theorem Verdict.join_assoc (a b c : Verdict) :
    (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem Verdict.safe_join (a : Verdict) : Verdict.safe.join a = a := by
  cases a <;> rfl

theorem Verdict.unknown_join_ne_safe (a : Verdict) :
    Verdict.unknown.join a ≠ Verdict.safe := by
  cases a <;> decide

/-! ## 2. Effective input identity and header-provenance binding -/

/-- Preprocessing products of a translation unit with its included headers as
    read from disk (tracked or untracked). -/
structure PreprocessOutput where
  preprocessedSource : String
  lineMarkedSource : String
  deriving DecidableEq, Repr

/-- Effective input identity bound into `LegacyCertificateScope` (matches
    `LegacyCertificateInputIdentity`). -/
structure InputIdentity where
  rawSourceDigest : String
  preprocessedSourceDigest : String
  scopeEvidenceDigest : String
  analysisRequestDigest : String
  mainSourceOnly : Bool
  deriving DecidableEq, Repr

/-- Caller-held target expectation independently derived from the intended unit
    (matches `LegacyCertificateExpectedContext`). -/
structure ExpectedContext where
  inventoryDigest : String
  inputIdentity : InputIdentity
  deriving DecidableEq, Repr

/-- Scope evidence text hashed into `scope_evidence_sha256`:
    `lineMarkedSource` under `MainSourceDefinitions`, or `preprocessedSource`
    under `PreprocessedTranslationUnit`. -/
def scopeEvidenceText (mainSourceOnly : Bool) (pre : PreprocessOutput) : String :=
  if mainSourceOnly then pre.lineMarkedSource else pre.preprocessedSource

/-- Independently compute `InputIdentity` from retained artifacts and a digest
    function `digest`. -/
def buildInputIdentity
    (digest : String → String)
    (rawSource : String)
    (pre : PreprocessOutput)
    (analysisRequestDigest : String)
    (mainSourceOnly : Bool) : InputIdentity :=
  { rawSourceDigest := digest rawSource
    preprocessedSourceDigest := digest pre.preprocessedSource
    scopeEvidenceDigest := digest (scopeEvidenceText mainSourceOnly pre)
    analysisRequestDigest := analysisRequestDigest
    mainSourceOnly := mainSourceOnly }

/-- Minimal model of `LegacySafetyCertificate` for header-provenance binding. -/
structure SafetyCertificate where
  rawSource : String
  pre : PreprocessOutput
  analysisRequestDigest : String
  mainSourceOnly : Bool
  recordedIdentity : InputIdentity
  inventoryDigest : String
  verdict : Verdict
  deriving DecidableEq, Repr

/-- Structural self-consistency recheck matching `check_legacy_safety_certificate`:
    requires the certificate's verdict to be `Safe`, independent reanalysis of
    `preprocessedSource` to return `Safe`, and the recorded `InputIdentity` to
    match the recomputed digest of the retained artifacts. -/
def checkCertificateSelfConsistent
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate) : Bool :=
  decide (cert.verdict = .safe) &&
  decide (reanalyze cert.pre.preprocessedSource = .safe) &&
  decide (cert.recordedIdentity =
    buildInputIdentity digest cert.rawSource cert.pre
      cert.analysisRequestDigest cert.mainSourceOnly)

/-- Context-authenticated recheck matching `check_legacy_safety_certificate_for`:
    requires structural self-consistency and exact agreement with the caller's
    independently derived `ExpectedContext`. -/
def checkCertificateFor
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (expected : ExpectedContext) : Bool :=
  checkCertificateSelfConsistent digest reanalyze cert &&
  decide (cert.inventoryDigest = expected.inventoryDigest) &&
  decide (cert.recordedIdentity = expected.inputIdentity)

/-- Fail-closed verdict publication: a failed certificate check never publishes
    `Safe` and always yields `Unknown`. -/
def publishCheckedVerdict (recheckOk : Bool) (certVerdict : Verdict) : Verdict :=
  if recheckOk then certVerdict else .unknown

/-! ## 3. Certificate containment and header-mutation invalidation theorems -/

theorem selfConsistent_implies_safe
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (h : checkCertificateSelfConsistent digest reanalyze cert = true) :
    cert.verdict = .safe ∧ reanalyze cert.pre.preprocessedSource = .safe := by
  unfold checkCertificateSelfConsistent at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact ⟨h.1.1, h.1.2⟩

theorem non_safe_reanalysis_refused
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (h : reanalyze cert.pre.preprocessedSource ≠ .safe) :
    checkCertificateSelfConsistent digest reanalyze cert = false := by
  unfold checkCertificateSelfConsistent
  cases hre : reanalyze cert.pre.preprocessedSource with
  | safe => exact absurd hre h
  | pending => simp
  | unknown => simp
  | unsafe_ => simp

theorem failed_recheck_is_unknown (v : Verdict) :
    publishCheckedVerdict false v = .unknown := rfl

theorem unknown_reanalysis_never_publishes_safe
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (h : reanalyze cert.pre.preprocessedSource = .unknown) :
    publishCheckedVerdict (checkCertificateSelfConsistent digest reanalyze cert) cert.verdict =
      .unknown := by
  have href : checkCertificateSelfConsistent digest reanalyze cert = false := by
    apply non_safe_reanalysis_refused
    rw [h]
    decide
  rw [href]
  rfl

/-- Tampering with `preprocessedSource` in a certificate whose recorded digest
    was computed from another preprocessed text is refused fail-closed whenever
    `digest` distinguishes the two texts. -/
theorem tampered_preprocessed_source_refused
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (tamperedPre : PreprocessOutput)
    (hrec : cert.recordedIdentity.preprocessedSourceDigest = digest cert.pre.preprocessedSource)
    (hdiff : digest tamperedPre.preprocessedSource ≠ digest cert.pre.preprocessedSource) :
    checkCertificateSelfConsistent digest reanalyze { cert with pre := tamperedPre } = false := by
  unfold checkCertificateSelfConsistent
  have hne :
      cert.recordedIdentity ≠
        buildInputIdentity digest cert.rawSource tamperedPre
          cert.analysisRequestDigest cert.mainSourceOnly := by
    intro heq
    have hfield := congrArg InputIdentity.preprocessedSourceDigest heq
    simp only [buildInputIdentity] at hfield
    rw [hrec] at hfield
    exact hdiff hfield.symm
  simp [hne]

/-- Tampering with `recordedIdentity.preprocessedSourceDigest` directly is
    refused fail-closed. -/
theorem tampered_preprocessed_digest_refused
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (badDigest : String)
    (hdiff : badDigest ≠ digest cert.pre.preprocessedSource) :
    checkCertificateSelfConsistent digest reanalyze
      { cert with
        recordedIdentity := { cert.recordedIdentity with preprocessedSourceDigest := badDigest } } =
      false := by
  unfold checkCertificateSelfConsistent
  have hne :
      { cert.recordedIdentity with preprocessedSourceDigest := badDigest } ≠
        buildInputIdentity digest cert.rawSource cert.pre
          cert.analysisRequestDigest cert.mainSourceOnly := by
    intro heq
    have hfield := congrArg InputIdentity.preprocessedSourceDigest heq
    simp only [buildInputIdentity] at hfield
    exact hdiff hfield
  simp [hne]

/-- Tampering with the analysis request digest (e.g., changing `include_paths`
    or `-D` definitions) without matching `recordedIdentity` is refused
    fail-closed. -/
theorem tampered_request_digest_refused
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (otherReqDigest : String)
    (hrec : cert.recordedIdentity.analysisRequestDigest = cert.analysisRequestDigest)
    (hdiff : otherReqDigest ≠ cert.analysisRequestDigest) :
    checkCertificateSelfConsistent digest reanalyze
      { cert with analysisRequestDigest := otherReqDigest } = false := by
  unfold checkCertificateSelfConsistent
  have hne :
      cert.recordedIdentity ≠
        buildInputIdentity digest cert.rawSource cert.pre
          otherReqDigest cert.mainSourceOnly := by
    intro heq
    have hfield := congrArg InputIdentity.analysisRequestDigest heq
    simp only [buildInputIdentity] at hfield
    rw [hrec] at hfield
    exact hdiff hfield.symm
  simp [hne]

/-- Unchanged header / expected context: a self-consistent certificate whose
    inventory and input identity match the caller's expected context rechecks
    `true`. -/
theorem unchanged_header_rechecks_ok
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (hself : checkCertificateSelfConsistent digest reanalyze cert = true) :
    checkCertificateFor digest reanalyze cert
      { inventoryDigest := cert.inventoryDigest
        inputIdentity := cert.recordedIdentity } = true := by
  unfold checkCertificateFor
  simp [hself]

/-- Mutating an included header on disk changes `preprocessedSource` and thus
    `preprocessedSourceDigest` in the independently derived `ExpectedContext`.
    Even when `rawSource` and `inventoryDigest` are unchanged, the stale
    certificate is refused fail-closed by `checkCertificateFor`. -/
theorem mutated_header_invalidates_certificate_for
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (mutatedPre : PreprocessOutput)
    (hrec : cert.recordedIdentity.preprocessedSourceDigest = digest cert.pre.preprocessedSource)
    (hdiff : digest mutatedPre.preprocessedSource ≠ digest cert.pre.preprocessedSource) :
    checkCertificateFor digest reanalyze cert
      { inventoryDigest := cert.inventoryDigest
        inputIdentity := buildInputIdentity digest cert.rawSource mutatedPre
          cert.analysisRequestDigest cert.mainSourceOnly } = false := by
  unfold checkCertificateFor
  have hne :
      cert.recordedIdentity ≠
        buildInputIdentity digest cert.rawSource mutatedPre
          cert.analysisRequestDigest cert.mainSourceOnly := by
    intro heq
    have hfield := congrArg InputIdentity.preprocessedSourceDigest heq
    simp only [buildInputIdentity] at hfield
    rw [hrec] at hfield
    exact hdiff hfield.symm
  simp [hne]

/-- Under `MainSourceDefinitions` (`mainSourceOnly = true`), even a header
    change that leaves plain `preprocessedSource` untouched (e.g., blank lines
    or comments shifting line markers) alters `lineMarkedSource` and thus
    `scopeEvidenceDigest`, invalidating the stale certificate fail-closed. -/
theorem line_marked_header_change_invalidates_main_source_cert
    (digest : String → String)
    (reanalyze : String → Verdict)
    (cert : SafetyCertificate)
    (mutatedPre : PreprocessOutput)
    (hmain : cert.mainSourceOnly = true)
    (hrec : cert.recordedIdentity.scopeEvidenceDigest = digest cert.pre.lineMarkedSource)
    (hdiff : digest mutatedPre.lineMarkedSource ≠ digest cert.pre.lineMarkedSource) :
    checkCertificateFor digest reanalyze cert
      { inventoryDigest := cert.inventoryDigest
        inputIdentity := buildInputIdentity digest cert.rawSource mutatedPre
          cert.analysisRequestDigest cert.mainSourceOnly } = false := by
  unfold checkCertificateFor
  have hne :
      cert.recordedIdentity ≠
        buildInputIdentity digest cert.rawSource mutatedPre
          cert.analysisRequestDigest cert.mainSourceOnly := by
    intro heq
    have hfield := congrArg InputIdentity.scopeEvidenceDigest heq
    simp only [buildInputIdentity, scopeEvidenceText, hmain, ite_true] at hfield
    rw [hrec] at hfield
    exact hdiff hfield.symm
  simp [hne]

/-! ## 4. No-build checkpoint fingerprint binding -/

/-- No-build unit checkpoint fingerprint matching `ContractsUnitFingerprint`
    (`crates/qcore-audit/src/route_checkpoints.rs`) and `UnitFingerprint`
    (`crates/qcore-audit/src/checkpoint.rs`). -/
structure CheckpointUnitFingerprint where
  compileRecordDigest : String
  rawSourceDigest : Option String
  preprocessedDigest : Option String
  lineMarkedDigest : Option String
  deriving DecidableEq, Repr

/-- Checkpoint resume decision: either reuse the stored verdict or recompute
    the unit from scratch. -/
inductive ReuseDecision where
  | reuse (verdict : Verdict)
  | recompute
  deriving DecidableEq, Repr

/-- Fail-closed checkpoint reuse rule: reuse occurs only when the checkpoint
    passes container/section digest integrity AND its unit fingerprint matches
    the current unit's fingerprint byte-for-byte. -/
def checkpointReuseDecision
    (stored : CheckpointUnitFingerprint)
    (current : CheckpointUnitFingerprint)
    (storedVerdict : Verdict)
    (integrityOk : Bool) : ReuseDecision :=
  if integrityOk && decide (stored = current) then
    .reuse storedVerdict
  else
    .recompute

theorem corrupted_checkpoint_forces_recompute
    (stored current : CheckpointUnitFingerprint)
    (v : Verdict) :
    checkpointReuseDecision stored current v false = .recompute := rfl

theorem header_preprocessed_change_invalidates_checkpoint
    (stored current : CheckpointUnitFingerprint)
    (v : Verdict)
    (integrityOk : Bool)
    (hdiff : stored.preprocessedDigest ≠ current.preprocessedDigest) :
    checkpointReuseDecision stored current v integrityOk = .recompute := by
  unfold checkpointReuseDecision
  have hne : stored ≠ current := by
    intro heq
    exact hdiff (congrArg CheckpointUnitFingerprint.preprocessedDigest heq)
  simp [hne]

theorem header_line_marked_change_invalidates_checkpoint
    (stored current : CheckpointUnitFingerprint)
    (v : Verdict)
    (integrityOk : Bool)
    (hdiff : stored.lineMarkedDigest ≠ current.lineMarkedDigest) :
    checkpointReuseDecision stored current v integrityOk = .recompute := by
  unfold checkpointReuseDecision
  have hne : stored ≠ current := by
    intro heq
    exact hdiff (congrArg CheckpointUnitFingerprint.lineMarkedDigest heq)
  simp [hne]

theorem unchanged_fingerprint_reuses_verdict
    (fp : CheckpointUnitFingerprint)
    (v : Verdict) :
    checkpointReuseDecision fp fp v true = .reuse v := by
  unfold checkpointReuseDecision
  simp

/-! ## 5. Concrete witnesses -/

private def sampleDigest (s : String) : String := "sha256:" ++ s

private def sampleReanalyze (s : String) : Verdict :=
  if s == "int w(void) { return 1; }" then .safe else .unknown

private def samplePreV1 : PreprocessOutput :=
  { preprocessedSource := "int w(void) { return 1; }"
    lineMarkedSource := "# 1 \"hdr.h\" 1\n# 1 \"unit.c\" 2\nint w(void) { return 1; }" }

private def samplePreV2 : PreprocessOutput :=
  { preprocessedSource := "int w(void) { return 2; }"
    lineMarkedSource := "# 1 \"hdr.h\" 1\n# 1 \"unit.c\" 2\nint w(void) { return 2; }" }

private def samplePreV1LineShifted : PreprocessOutput :=
  { preprocessedSource := "int w(void) { return 1; }"
    lineMarkedSource := "# 1 \"hdr.h\" 1\n\n# 2 \"unit.c\" 2\nint w(void) { return 1; }" }

private def sampleCert : SafetyCertificate :=
  { rawSource := "#include \"hdr.h\"\nint w(void) { return VAL; }"
    pre := samplePreV1
    analysisRequestDigest := "req:v1"
    mainSourceOnly := true
    recordedIdentity :=
      buildInputIdentity sampleDigest
        "#include \"hdr.h\"\nint w(void) { return VAL; }"
        samplePreV1 "req:v1" true
    inventoryDigest := "inv:w"
    verdict := .safe }

theorem concrete_unchanged_header_rechecks_ok :
    checkCertificateFor sampleDigest sampleReanalyze sampleCert
      { inventoryDigest := "inv:w"
        inputIdentity := sampleCert.recordedIdentity } = true := by
  decide

theorem concrete_mutated_header_rejected :
    checkCertificateFor sampleDigest sampleReanalyze sampleCert
      { inventoryDigest := "inv:w"
        inputIdentity :=
          buildInputIdentity sampleDigest sampleCert.rawSource samplePreV2 "req:v1" true } =
      false := by
  decide

theorem concrete_line_shifted_header_rejected :
    checkCertificateFor sampleDigest sampleReanalyze sampleCert
      { inventoryDigest := "inv:w"
        inputIdentity :=
          buildInputIdentity sampleDigest sampleCert.rawSource
            samplePreV1LineShifted "req:v1" true } =
      false := by
  decide

theorem concrete_tampered_preprocessed_source_rejected :
    checkCertificateSelfConsistent sampleDigest sampleReanalyze
      { sampleCert with pre := samplePreV2 } = false := by
  decide

theorem concrete_checkpoint_mutated_header_recomputes :
    checkpointReuseDecision
      { compileRecordDigest := "cr:1"
        rawSourceDigest := some "raw:1"
        preprocessedDigest := some "pre:hdr_v1"
        lineMarkedDigest := some "lm:hdr_v1" }
      { compileRecordDigest := "cr:1"
        rawSourceDigest := some "raw:1"
        preprocessedDigest := some "pre:hdr_v2"
        lineMarkedDigest := some "lm:hdr_v2" }
      .safe true = .recompute := by
  decide

end QCore.W44NoBuildHeaderProvenance

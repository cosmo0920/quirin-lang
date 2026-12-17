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
# Subcommand certificate replay and host-report trust (`QCore.SubcommandCertificateRoute`)

Abstract model of `W45-SUBCOMMAND-CERTIFICATE-ROUTE` and
`W45-SUBCOMMAND-HOST-REPORT-TRUST` (`crates/qcore-verifier-host/src/plugin_firewall.rs`,
`crates/qcore-audit/src/subcommand_plugins.rs`):

* **Host-report trust**: host verdicts from `--audit-report` are preserved only
  when bound by a matching sibling `<report>.invocation.json` digest
  (`report_sha256`, written by `quirin-audit` with the report) or by verified
  `.qo` checkpoints recording every unit row; unbound or tampered reports join
  every host verdict with `unknown` (never publishing a forged `safe`). Card
  FQ-63 models the classification (`classifyHostTrust`), bound to Rust by
  `crates/qcore-audit/tests/vectors/subcommand_host_report_trust.vectors.json`.
* **Certificate replay**: a subcommand `safe` claim reaches `safe` only through
  a registry-issued `CoreCertificate` after digest binding, trusted-core replay,
  and exact obligation cover; missing certs or unrecognized schemas stay
  `pending`, and unbound or refuted certificates fail closed to `unknown`.
* **Accepted case reachability**: witnesses a concrete bound, replayed claim
  reaching `safe`.
-/

namespace QCore.SubcommandCertificateRoute

/-- Four-value verdict lattice `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

/-- Provenance trust classification of `--audit-report`. -/
inductive HostTrust where
  | boundByInvocation
  | boundByCheckpoint
  | unbound
  | tampered
  deriving DecidableEq, Repr

/-- Apply host-report provenance trust to a parsed host verdict. -/
def applyHostTrust (host : Verdict) (trust : HostTrust) : Verdict :=
  match trust with
  | .boundByInvocation | .boundByCheckpoint => host
  | .unbound | .tampered => Verdict.join host .unknown

/-- What the sibling `<report>.invocation.json` says about the report's bytes
(card FQ-63; Rust `InvocationEvidence`). -/
inductive InvocationEvidence where
  | absent
  | unusable
  | noDigest
  | digestMatches
  | digestDiffers
  deriving DecidableEq, Repr

/-- What the verified `--qo` checkpoints say about the report's unit rows
(card FQ-63; Rust `CheckpointEvidence`). -/
inductive CheckpointEvidence where
  | noCheckpoints
  | allRowsRecorded
  | someRowUnrecorded
  | someRowContradicted
  deriving DecidableEq, Repr

/-- A record that contradicts the report: an unusable or disagreeing
invocation record, or a checkpoint recording one of its files by other rows. -/
def contradicts (i : InvocationEvidence) (c : CheckpointEvidence) : Bool :=
  i == .unusable || i == .digestDiffers || c == .someRowContradicted

/-- The trust decision (Rust `classify_host_report_trust`): a contradiction is
tampering; otherwise a matching invocation digest, or checkpoints recording
every row, binds the report; anything else is unbound. -/
def classifyHostTrust (i : InvocationEvidence) (c : CheckpointEvidence) : HostTrust :=
  if contradicts i c then .tampered
  else if i == .digestMatches then .boundByInvocation
  else if c == .allRowsRecorded then .boundByCheckpoint
  else .unbound

/-- Outcome of inspecting a subcommand claim's certificate artifact. -/
inductive CertReplay where
  | noCertificate
  | unrecognizedSchema
  | digestMismatch
  | unboundOrRefuted
  | boundRecord
  | accepted (fullCover : Bool)
  deriving DecidableEq, Repr

/-- Classify a subcommand plugin's `safe` proposal under trusted-core replay. -/
def classifySafeClaim (replay : CertReplay) : Verdict :=
  match replay with
  | .noCertificate => .pending
  | .unrecognizedSchema => .pending
  | .digestMismatch => .unknown
  | .unboundOrRefuted => .unknown
  | .boundRecord => .pending
  | .accepted true => .safe
  | .accepted false => .unknown

theorem unbound_host_report_never_safe (host : Verdict) :
    applyHostTrust host .unbound ≠ .safe := by
  cases host <;> decide

theorem tampered_host_report_never_safe (host : Verdict) :
    applyHostTrust host .tampered ≠ .safe := by
  cases host <;> decide

theorem bound_host_report_preserves_verdict (host : Verdict) :
    applyHostTrust host .boundByInvocation = host ∧
    applyHostTrust host .boundByCheckpoint = host := by
  cases host <;> simp [applyHostTrust]

/-- A contradicting record always makes the report tampered. -/
theorem contradiction_is_tampered (i : InvocationEvidence) (c : CheckpointEvidence)
    (h : contradicts i c = true) :
    classifyHostTrust i c = .tampered := by
  simp [classifyHostTrust, h]

/-- A bound class names its binding record, uncontradicted. -/
theorem bound_requires_binding_record (i : InvocationEvidence) (c : CheckpointEvidence) :
    (classifyHostTrust i c = .boundByInvocation →
      i = .digestMatches ∧ contradicts i c = false) ∧
    (classifyHostTrust i c = .boundByCheckpoint →
      c = .allRowsRecorded ∧ contradicts i c = false) := by
  cases i <;> cases c <;> decide

/-- End to end: a host verdict reaches the published row as `safe` only when
the host said `safe` and an uncontradicted invocation digest or full
checkpoint row record binds the report. -/
theorem safe_host_row_requires_binding (host : Verdict)
    (i : InvocationEvidence) (c : CheckpointEvidence)
    (h : applyHostTrust host (classifyHostTrust i c) = .safe) :
    host = .safe ∧ contradicts i c = false ∧
      (i = .digestMatches ∨ c = .allRowsRecorded) := by
  cases host <;> cases i <;> cases c <;> revert h <;> decide

/-- Without any binding record the report is never bound. -/
theorem no_record_is_unbound :
    classifyHostTrust .absent .noCheckpoints = .unbound ∧
    classifyHostTrust .noDigest .noCheckpoints = .unbound ∧
    classifyHostTrust .absent .someRowUnrecorded = .unbound := by
  decide

/-- Both bindings are reachable. -/
theorem bindings_reachable :
    classifyHostTrust .digestMatches .noCheckpoints = .boundByInvocation ∧
    classifyHostTrust .absent .allRowsRecorded = .boundByCheckpoint := by
  decide

theorem unbound_or_refuted_cert_is_unknown :
    classifySafeClaim .digestMismatch = .unknown ∧
    classifySafeClaim .unboundOrRefuted = .unknown ∧
    classifySafeClaim (.accepted false) = .unknown := by
  decide

theorem uncertified_stays_pending :
    classifySafeClaim .noCertificate = .pending ∧
    classifySafeClaim .unrecognizedSchema = .pending ∧
    classifySafeClaim .boundRecord = .pending := by
  decide

theorem certified_safe_requires_accepted_full_cover
    (replay : CertReplay)
    (hSafe : classifySafeClaim replay = .safe) :
    replay = .accepted true := by
  cases replay with
  | noCertificate => simp [classifySafeClaim] at hSafe
  | unrecognizedSchema => simp [classifySafeClaim] at hSafe
  | digestMismatch => simp [classifySafeClaim] at hSafe
  | unboundOrRefuted => simp [classifySafeClaim] at hSafe
  | boundRecord => cases hSafe
  | accepted full =>
    cases full with
    | false => simp [classifySafeClaim] at hSafe
    | true => rfl

theorem accepted_case_reachable :
    ∃ r : CertReplay, classifySafeClaim r = .safe :=
  ⟨.accepted true, rfl⟩

end QCore.SubcommandCertificateRoute

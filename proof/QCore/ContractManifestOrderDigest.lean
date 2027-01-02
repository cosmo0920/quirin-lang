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
# Contract manifest order-sensitive digest and fail-closed certificate re-derivation
(card `W44-CONTRACT-MANIFEST-ORDER-DIGEST`)

Formalizes the conformance boundary for `W44-CONTRACT-MANIFEST-ORDER-DIGEST`:

1. **Order-sensitivity of manifest digests:**
   A resource-contract manifest lists selected modules as an ordered sequence
   (`modules: Vec<String>`). Its published digest (`resource_contract_manifest`)
   hashes the manifest text as written, so two manifests listing the same
   distinct modules in different orders have distinct manifest digests under
   any injective digest function, while the same manifest order reproduces the
   exact same digest.
2. **Order-invariance of the loaded contract bundle (`source_assumptions`):**
   The contract loader canonicalizes disjoint module entries into a key-sorted
   map (`BTreeMap<String, String>`), rejecting duplicate module entries
   fail-closed. Reordering two distinct modules leaves the canonicalized
   source-assumptions map (and its canonical digest) unchanged.
3. **Fail-closed certificate re-derivation on digest or bundle mismatch:**
   Rechecking a certificate against an expected contract-bundle identity
   (`manifestDigest` and `sourcesDigest`) and re-deriving its contracts and
   analysis summary MUST reject fail-closed (`Unknown`, never `Safe`) whenever:
   * the manifest digest differs (including a reordered manifest against a
     pinned manifest digest),
   * the canonicalized contract-sources digest differs (missing, added, or
     modified contract module),
   * `check_source_assumptions` fails (tampered contracts vs declared sources),
   * reanalysis fails to reproduce the claimed summary, or
   * the claimed status is not `Safe`.
   Conversely, a certificate whose manifest digest, sources digest, source
   assumptions, and re-derived `Safe` summary all match passes recheck cleanly
   and certifies `Safe`.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs`
  (`load_resource_contract_manifest_text`, `read_resource_contract_files`,
  `load_resource_contract_sources`, `check_source_assumptions`)
* `crates/qcore-c-gateway/src/legacy_c.rs`
  (`check_legacy_safety_certificate`, `check_legacy_safety_certificate_for`,
  `certificate_input_identity`)
* `crates/qcore-audit/src/current.rs`
  (`resource_contract_manifest` and `resource_contract_sources` digests)
* `crates/qcore-c-gateway/tests/contract_manifest_order_digest.rs`
-/

namespace QCore.ContractManifestOrderDigest

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

/-! ## 2. Contract manifest entries, order-sensitive digest, and canonicalization -/

/-- A single contract module entry `(key, source)` in a manifest, where `key`
    models the canonical key-ordered module path in `BTreeMap<String, String>`. -/
structure ContractModule where
  key : Nat
  source : String
  deriving DecidableEq, Repr

/-- An ordered resource-contract manifest (`modules: Vec<String>`). -/
abbrev Manifest := List ContractModule

/-- Whether a manifest contains a duplicate module key (rejected fail-closed
    by `read_resource_contract_files`). -/
def hasDuplicateName : Manifest → Bool
  | [] => false
  | m :: rest => rest.any (fun other => other.key == m.key) || hasDuplicateName rest

/-- Insert a module into a key-sorted canonical list (modeling `BTreeMap`
    key order in `ResourceContracts::source_assumptions`). -/
def insertSorted (m : ContractModule) : Manifest → Manifest
  | [] => [m]
  | x :: xs =>
    if m.key ≤ x.key then
      m :: x :: xs
    else
      x :: insertSorted m xs

/-- Canonicalize a manifest into key-sorted order. -/
def canonicalize : Manifest → Manifest
  | [] => []
  | m :: rest => insertSorted m (canonicalize rest)

/-- Load a manifest fail-closed: empty manifests and manifests with duplicate
    module keys are rejected (`none`); valid manifests canonicalize into
    key-sorted `source_assumptions`. -/
def loadManifest (m : Manifest) : Option Manifest :=
  if m.isEmpty || hasDuplicateName m then
    none
  else
    some (canonicalize m)

theorem loadManifest_rejects_empty :
    loadManifest [] = none := rfl

theorem loadManifest_rejects_duplicate_pair (a b : ContractModule) (h : a.key = b.key) :
    loadManifest [a, b] = none := by
  simp [loadManifest, hasDuplicateName, h]

/-- Abstract digest function on manifests (e.g. `sha256_hex` over serialized
    manifest bytes). Collision resistance on the domain is expressed via
    `Function.Injective`. -/
abbrev ManifestHashFn := Manifest → Nat

/-- Order-sensitive manifest digest (`resource_contract_manifest`). -/
def manifestDigest (h : ManifestHashFn) (m : Manifest) : Nat :=
  h m

/-- Canonicalized source-assumptions digest (`resource_contract_sources`),
    computed over the name-sorted canonical module list. -/
def sourcesDigest (h : ManifestHashFn) (m : Manifest) : Nat :=
  h (canonicalize m)

/-- Under an injective digest function, two manifests have the same digest
    exactly when they list the same modules in the same order. -/
theorem manifestDigest_eq_iff
    (h : ManifestHashFn) (hinj : Function.Injective h) (m₁ m₂ : Manifest) :
    manifestDigest h m₁ = manifestDigest h m₂ ↔ m₁ = m₂ :=
  ⟨fun heq => hinj heq, fun heq => congrArg (manifestDigest h) heq⟩

/-- Any two distinct manifests (including reorderings of distinct entries)
    produce distinct manifest digests under an injective digest function. -/
theorem manifestDigest_order_sensitive
    (h : ManifestHashFn) (hinj : Function.Injective h)
    {m₁ m₂ : Manifest} (hne : m₁ ≠ m₂) :
    manifestDigest h m₁ ≠ manifestDigest h m₂ := by
  intro heq
  exact hne (hinj heq)

/-- Swapping two distinct modules changes the manifest list and therefore
    changes the manifest digest under an injective digest function. -/
theorem manifestDigest_swap_differs
    (h : ManifestHashFn) (hinj : Function.Injective h)
    {a b : ContractModule} (hne : a ≠ b) :
    manifestDigest h [a, b] ≠ manifestDigest h [b, a] := by
  apply manifestDigest_order_sensitive h hinj
  intro heq
  injection heq with hab
  exact hne hab

/-- Swapping two modules with strictly ordered distinct keys yields the exact
    same canonicalized `source_assumptions` list. -/
theorem canonicalize_swap_eq
    (a b : ContractModule) (hlt : a.key < b.key) :
    canonicalize [a, b] = canonicalize [b, a] := by
  have hle : a.key ≤ b.key := Nat.le_of_lt hlt
  have hnotle : ¬ (b.key ≤ a.key) := Nat.not_le_of_gt hlt
  simp [canonicalize, insertSorted, hle, hnotle]

/-- Consequently, swapping two modules with distinct keys preserves the
    canonical `source_assumptions` digest even while changing the
    order-sensitive manifest digest. -/
theorem sourcesDigest_swap_eq
    (h : ManifestHashFn) (a b : ContractModule) (hlt : a.key < b.key) :
    sourcesDigest h [a, b] = sourcesDigest h [b, a] := by
  simp [sourcesDigest, canonicalize_swap_eq a b hlt]

/-- Loading `[a, b]` and `[b, a]` when `a.key < b.key` succeeds and produces
    the identical canonical contract environment. -/
theorem loadManifest_swap_eq
    (a b : ContractModule) (hlt : a.key < b.key) :
    loadManifest [a, b] = loadManifest [b, a] := by
  have hne_ab : a.key ≠ b.key := Nat.ne_of_lt hlt
  have hne_ba : b.key ≠ a.key := Ne.symm hne_ab
  simp [loadManifest, hasDuplicateName, hne_ab, hne_ba, canonicalize_swap_eq a b hlt]

/-- Replacing a module's contract text changes the canonicalized bundle and
    therefore changes `sourcesDigest` under an injective digest function. -/
theorem sourcesDigest_content_sensitive
    (h : ManifestHashFn) (hinj : Function.Injective h)
    {a b : ContractModule} (hsrc : a.source ≠ b.source) :
    sourcesDigest h [a] ≠ sourcesDigest h [b] := by
  intro heq
  have hcanon : canonicalize [a] = canonicalize [b] := hinj heq
  simp [canonicalize, insertSorted] at hcanon
  cases hcanon
  exact hsrc rfl

/-! ## 3. Contract bundle identity and fail-closed certificate re-derivation -/

/-- Caller-held expected contract bundle identity, pairing the order-sensitive
    manifest digest with the canonicalized contract-sources digest. -/
structure ContractBundleIdentity where
  manifestDigest : Nat
  sourcesDigest : Nat
  deriving DecidableEq, Repr

/-- Construct the expected bundle identity from a digest function and manifest. -/
def bundleIdentityOf (h : ManifestHashFn) (m : Manifest) : ContractBundleIdentity :=
  { manifestDigest := manifestDigest h m
    sourcesDigest := sourcesDigest h m }

/-- Reason why fail-closed certificate re-derivation rejected a certificate. -/
inductive CertificateRejectReason where
  | manifestDigestMismatch
  | sourcesDigestMismatch
  | sourceAssumptionsMismatch
  | reanalysisMismatch
  | notSafe
  deriving DecidableEq, Repr

/-- Certificate record presented for independent re-derivation. -/
structure Certificate where
  claimedManifestDigest : Nat
  claimedSourcesDigest : Nat
  /-- Result of `check_source_assumptions(&certificate.contracts)`. -/
  sourceAssumptionsValid : Bool
  /-- Claimed program status in the certificate. -/
  claimedStatus : AnalysisStatus
  /-- Independently recomputed program status from re-analyzing the
      preprocessed source under the validated contracts. -/
  recomputedStatus : AnalysisStatus
  deriving DecidableEq, Repr

/-- Independent fail-closed certificate re-derivation against an expected
    contract-bundle identity. Every check must pass; any mismatch or failure
    returns an explicit rejection reason. -/
def recheckCertificate
    (expected : ContractBundleIdentity)
    (cert : Certificate) : Except CertificateRejectReason Unit :=
  if cert.claimedManifestDigest != expected.manifestDigest then
    .error .manifestDigestMismatch
  else if cert.claimedSourcesDigest != expected.sourcesDigest then
    .error .sourcesDigestMismatch
  else if !cert.sourceAssumptionsValid then
    .error .sourceAssumptionsMismatch
  else if cert.recomputedStatus != cert.claimedStatus then
    .error .reanalysisMismatch
  else if cert.claimedStatus != .safe then
    .error .notSafe
  else
    .ok ()

/-- Verified verdict published after independent certificate re-derivation:
    `Safe` ONLY when `recheckCertificate` succeeds; every rejection fails
    closed to `Unknown`. -/
def verifiedVerdict
    (expected : ContractBundleIdentity)
    (cert : Certificate) : AnalysisStatus :=
  match recheckCertificate expected cert with
  | .ok () => .safe
  | .error _ => .unknown

/-! ## 4. Fail-closed rejection theorems (negative controls) -/

/-- A tampered or mismatched manifest digest is rejected fail-closed and
    never certifies `Safe`. -/
theorem recheck_rejects_manifest_digest_mismatch
    (expected : ContractBundleIdentity) (cert : Certificate)
    (hne : cert.claimedManifestDigest ≠ expected.manifestDigest) :
    recheckCertificate expected cert = .error .manifestDigestMismatch ∧
    verifiedVerdict expected cert = .unknown := by
  have hb : (cert.claimedManifestDigest != expected.manifestDigest) = true := by
    simp [bne_iff_ne, hne]
  simp [recheckCertificate, verifiedVerdict, hb]

/-- A certificate bound to manifest `[a, b]` fails recheck against the
    reordered manifest `[b, a]` when `a ≠ b` and the digest function is
    injective, yielding `Unknown` (never `Safe`). -/
theorem recheck_rejects_reordered_manifest_digest
    (h : ManifestHashFn) (hinj : Function.Injective h)
    {a b : ContractModule} (hne : a ≠ b)
    (cert : Certificate)
    (hbound : cert.claimedManifestDigest = manifestDigest h [a, b]) :
    recheckCertificate (bundleIdentityOf h [b, a]) cert = .error .manifestDigestMismatch ∧
    verifiedVerdict (bundleIdentityOf h [b, a]) cert = .unknown := by
  apply recheck_rejects_manifest_digest_mismatch
  rw [hbound]
  exact manifestDigest_swap_differs h hinj hne

/-- A mismatched contract-sources digest (modified, omitted, or added module)
    is rejected fail-closed and never certifies `Safe`. -/
theorem recheck_rejects_sources_digest_mismatch
    (expected : ContractBundleIdentity) (cert : Certificate)
    (hmanifest : cert.claimedManifestDigest = expected.manifestDigest)
    (hne : cert.claimedSourcesDigest ≠ expected.sourcesDigest) :
    recheckCertificate expected cert = .error .sourcesDigestMismatch ∧
    verifiedVerdict expected cert = .unknown := by
  have hmb : (cert.claimedManifestDigest != expected.manifestDigest) = false := by
    simp [hmanifest]
  have hsb : (cert.claimedSourcesDigest != expected.sourcesDigest) = true := by
    simp [bne_iff_ne, hne]
  simp [recheckCertificate, verifiedVerdict, hmb, hsb]

/-- When `check_source_assumptions` fails (tampered contract table vs declared
    sources), recheck rejects fail-closed and never certifies `Safe`. -/
theorem recheck_rejects_invalid_source_assumptions
    (expected : ContractBundleIdentity) (cert : Certificate)
    (hmanifest : cert.claimedManifestDigest = expected.manifestDigest)
    (hsources : cert.claimedSourcesDigest = expected.sourcesDigest)
    (hinvalid : cert.sourceAssumptionsValid = false) :
    recheckCertificate expected cert = .error .sourceAssumptionsMismatch ∧
    verifiedVerdict expected cert = .unknown := by
  simp [recheckCertificate, verifiedVerdict, hmanifest, hsources, hinvalid]

/-- When independent reanalysis under the contracts does not reproduce the
    claimed status, recheck rejects fail-closed and never certifies `Safe`. -/
theorem recheck_rejects_reanalysis_mismatch
    (expected : ContractBundleIdentity) (cert : Certificate)
    (hmanifest : cert.claimedManifestDigest = expected.manifestDigest)
    (hsources : cert.claimedSourcesDigest = expected.sourcesDigest)
    (hvalid : cert.sourceAssumptionsValid = true)
    (hne : cert.recomputedStatus ≠ cert.claimedStatus) :
    recheckCertificate expected cert = .error .reanalysisMismatch ∧
    verifiedVerdict expected cert = .unknown := by
  have hrb : (cert.recomputedStatus != cert.claimedStatus) = true := by
    simp [bne_iff_ne, hne]
  simp [recheckCertificate, verifiedVerdict, hmanifest, hsources, hvalid, hrb]

/-- A certificate whose claimed status is not `Safe` (e.g. `Unknown` or
    `Unsafe` from mismatched contract selection) is never certified `Safe`. -/
theorem recheck_rejects_non_safe
    (expected : ContractBundleIdentity) (cert : Certificate)
    (hne : cert.claimedStatus ≠ .safe) :
    verifiedVerdict expected cert ≠ .safe := by
  unfold verifiedVerdict recheckCertificate
  by_cases h1 : (cert.claimedManifestDigest != expected.manifestDigest) = true
  · simp [h1]
  · by_cases h2 : (cert.claimedSourcesDigest != expected.sourcesDigest) = true
    · simp [h1, h2]
    · by_cases h3 : (!cert.sourceAssumptionsValid) = true
      · simp [h1, h2, h3]
      · by_cases h4 : (cert.recomputedStatus != cert.claimedStatus) = true
        · simp [h1, h2, h3, h4]
        · have h5 : (cert.claimedStatus != .safe) = true := by
            simp [bne_iff_ne, hne]
          simp [h1, h2, h3, h4, h5]

/-- Any bundle identity change (`expected₁ ≠ expected₂`) prevents a single
    certificate from certifying `Safe` under both identities. -/
theorem verifiedVerdict_unique_bundle_identity
    {e₁ e₂ : ContractBundleIdentity} (hne : e₁ ≠ e₂)
    (cert : Certificate)
    (hsafe₁ : verifiedVerdict e₁ cert = .safe) :
    verifiedVerdict e₂ cert = .unknown := by
  have hok₁ : recheckCertificate e₁ cert = .ok () := by
    unfold verifiedVerdict at hsafe₁
    cases h : recheckCertificate e₁ cert with
    | ok u => cases u; rfl
    | error err => simp [h] at hsafe₁
  have hfields :
      cert.claimedManifestDigest = e₁.manifestDigest ∧
      cert.claimedSourcesDigest = e₁.sourcesDigest := by
    unfold recheckCertificate at hok₁
    by_cases h1 : (cert.claimedManifestDigest != e₁.manifestDigest) = true
    · simp [h1] at hok₁
    · by_cases h2 : (cert.claimedSourcesDigest != e₁.sourcesDigest) = true
      · simp [h1, h2] at hok₁
      · simp [bne_iff_ne] at h1 h2
        exact ⟨h1, h2⟩
  by_cases hm : e₁.manifestDigest ≠ e₂.manifestDigest
  · exact (recheck_rejects_manifest_digest_mismatch e₂ cert (by rw [hfields.1]; exact hm)).2
  · have hmeq : e₁.manifestDigest = e₂.manifestDigest := Classical.not_not.mp hm
    have hs : e₁.sourcesDigest ≠ e₂.sourcesDigest := by
      intro hseq
      apply hne
      cases e₁; cases e₂
      simp_all
    exact (recheck_rejects_sources_digest_mismatch e₂ cert
      (by rw [hfields.1, hmeq]) (by rw [hfields.2]; exact hs)).2

/-! ## 5. Exact characterization and positive controls -/

/-- Exact necessary and sufficient condition for `recheckCertificate` to pass. -/
theorem recheckCertificate_ok_iff
    (expected : ContractBundleIdentity) (cert : Certificate) :
    recheckCertificate expected cert = .ok () ↔
      cert.claimedManifestDigest = expected.manifestDigest ∧
      cert.claimedSourcesDigest = expected.sourcesDigest ∧
      cert.sourceAssumptionsValid = true ∧
      cert.recomputedStatus = .safe ∧
      cert.claimedStatus = .safe := by
  constructor
  · intro hok
    unfold recheckCertificate at hok
    by_cases h1 : (cert.claimedManifestDigest != expected.manifestDigest) = true
    · simp [h1] at hok
    · by_cases h2 : (cert.claimedSourcesDigest != expected.sourcesDigest) = true
      · simp [h1, h2] at hok
      · by_cases h3 : (!cert.sourceAssumptionsValid) = true
        · simp [h1, h2, h3] at hok
        · by_cases h4 : (cert.recomputedStatus != cert.claimedStatus) = true
          · simp [h1, h2, h3, h4] at hok
          · by_cases h5 : (cert.claimedStatus != .safe) = true
            · simp [h1, h2, h3, h4, h5] at hok
            · simp [bne_iff_ne] at h1 h2 h3 h4 h5
              exact ⟨h1, h2, h3, h4.trans h5, h5⟩
  · rintro ⟨h1, h2, h3, h4, h5⟩
    simp [recheckCertificate, h1, h2, h3, h4, h5]

/-- Positive control: a certificate produced from manifest `m` with validated
    source assumptions and matching `Safe` reanalysis passes recheck against
    the same manifest order and certifies `Safe`. -/
theorem positive_consistent_manifest_order_safe
    (h : ManifestHashFn) (m : Manifest) :
    let expected := bundleIdentityOf h m
    let cert : Certificate :=
      { claimedManifestDigest := manifestDigest h m
        claimedSourcesDigest := sourcesDigest h m
        sourceAssumptionsValid := true
        claimedStatus := .safe
        recomputedStatus := .safe }
    recheckCertificate expected cert = .ok () ∧
    verifiedVerdict expected cert = .safe := by
  simp [bundleIdentityOf, recheckCertificate, verifiedVerdict]

/-- No-promotion invariant: composing a rejected recheck (`Unknown`) with any
    other verdict in the four-value lattice never produces `Safe`. -/
theorem rejected_recheck_composition_never_safe
    (expected : ContractBundleIdentity) (cert : Certificate) (other : AnalysisStatus)
    (hrej : ∃ err, recheckCertificate expected cert = .error err) :
    joinStatus (verifiedVerdict expected cert) other ≠ .safe := by
  rcases hrej with ⟨err, herr⟩
  simp [verifiedVerdict, herr, joinStatus_unknown_left_never_safe]

end QCore.ContractManifestOrderDigest

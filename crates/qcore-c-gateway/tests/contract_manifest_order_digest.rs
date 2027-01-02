// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card `W44-CONTRACT-MANIFEST-ORDER-DIGEST`:
//! conformance tests for order-sensitive contract manifest digests,
//! canonicalized `source_assumptions` environments, and fail-closed
//! certificate re-derivation on tampered or mismatched contract bundles.
//!
//! Positive controls:
//! 1. Consistent contract bundle order reproduces the exact same manifest
//!    digest (`sha256_hex`) and certifies `Safe` with a recheckable
//!    `LegacySafetyCertificate`.
//! 2. Reordering two disjoint `.qv` modules in a schema-1 manifest changes
//!    the order-sensitive manifest digest while loading the exact same
//!    canonical `ResourceContracts` environment (`BTreeMap` `source_assumptions`),
//!    both certifying `Safe` and passing `check_legacy_safety_certificate`.
//!
//! Negative fail-closed controls:
//! 3. Duplicate module entries, empty module lists, and path traversal in a
//!    manifest are rejected fail-closed by `load_resource_contract_manifest_text`.
//! 4. Tampering a certificate's `source_assumptions` (modifying, omitting, or
//!    substituting contract text) without matching contract tables fails
//!    `check_legacy_safety_certificate` via `check_source_assumptions`.
//! 5. Replacing a certificate's contract bundle with an incomplete or
//!    wrong-effect bundle fails `check_legacy_safety_certificate` during
//!    independent reanalysis.
//! 6. Mismatched contract selection (omitting `release.qv` or using a
//!    borrow-only contract for `r_free`) never certifies `Safe`.
//! 7. Tampering `inventory_sha256` or supplying a mismatched
//!    `LegacyCertificateExpectedContext` fails `check_legacy_safety_certificate`
//!    and `check_legacy_safety_certificate_for`.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyCertificateExpectedContext, LegacySafetyCertificate,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
    check_legacy_safety_certificate_for,
};
use qcore_contract::contract_loader::{
    check_source_assumptions, load_resource_contract_manifest_text, load_resource_contract_sources,
};
use qcore_schemas::sha256_hex;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const C_FIXTURE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *r_alloc(size_t n);
void r_free(void *p);

int run_roundtrip(size_t n) {
    void *p = r_alloc(n);
    if (!p) {
        return -1;
    }
    r_free(p);
    return 0;
}
";

const ALLOC_CONTRACT_QV: &str = "\
module contract;

extern fn r_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

const RELEASE_CONTRACT_QV: &str = "\
module contract;

extern fn r_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const WRONG_EFFECT_RELEASE_QV: &str = "\
module contract;

extern fn r_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

struct TempManifestDir {
    dir: PathBuf,
}

impl TempManifestDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "qcore_w44_manifest_order_digest_{label}_{}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp manifest directory");
        Self { dir }
    }

    fn write_file(&self, name: &str, content: &str) {
        let path = self.dir.join(name);
        fs::write(&path, content).expect("write temp contract file");
    }

    fn manifest_path(&self) -> PathBuf {
        self.dir.join("manifest.json")
    }
}

impl Drop for TempManifestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn schema1_manifest_json(modules: &[&str]) -> String {
    serde_json::json!({
        "schema_version": 1,
        "modules": modules,
    })
    .to_string()
}

fn sources_digest(contracts: &ResourceContracts) -> String {
    let serialized = serde_json::to_string(contracts.source_assumptions())
        .expect("source_assumptions serialize");
    sha256_hex(serialized.as_bytes())
}

fn analyze_fixture(contracts: &ResourceContracts) -> UnrestrictedLegacyResult {
    let unit = C11TranslationUnit {
        source: C_FIXTURE,
        ..Default::default()
    };
    verdict_lock::analyze_recorded_c11(
        &unit,
        "run_roundtrip",
        contracts,
        "contracts: the case's own set",
    )
    .expect("analyze_unrestricted_c11 should succeed")
}

fn require_safe_certificate(result: UnrestrictedLegacyResult) -> LegacySafetyCertificate {
    match result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        UnrestrictedLegacyResult::Unsafe(summary) => {
            panic!("expected Safe certificate, got Unsafe: {summary:?}")
        }
        UnrestrictedLegacyResult::Unknown { reason, .. } => {
            panic!("expected Safe certificate, got Unknown: {reason}")
        }
    }
}

fn write_standard_bundle(tmp: &TempManifestDir) -> PathBuf {
    tmp.write_file("alloc.qv", ALLOC_CONTRACT_QV);
    tmp.write_file("release.qv", RELEASE_CONTRACT_QV);
    tmp.manifest_path()
}

#[test]
fn positive_consistent_manifest_order_reproduces_digest_and_rechecks_safe() {
    let tmp = TempManifestDir::new("positive_consistent");
    let manifest_path = write_standard_bundle(&tmp);

    let manifest_a = schema1_manifest_json(&["alloc.qv", "release.qv"]);
    let manifest_b = schema1_manifest_json(&["alloc.qv", "release.qv"]);

    let digest_a = sha256_hex(manifest_a.as_bytes());
    let digest_b = sha256_hex(manifest_b.as_bytes());
    assert_eq!(
        digest_a, digest_b,
        "identical manifest module order must reproduce the exact same digest"
    );

    let contracts = load_resource_contract_manifest_text(&manifest_path, &manifest_a)
        .expect("schema-1 manifest with .qv modules loads");
    check_source_assumptions(&contracts).expect("loaded contracts satisfy source assumptions");

    let cert = require_safe_certificate(analyze_fixture(&contracts));
    check_legacy_safety_certificate(&cert).expect("certificate rechecks cleanly");

    let expected = LegacyCertificateExpectedContext {
        inventory_sha256: cert.target_scope.inventory_sha256.clone(),
        input_identity: cert.target_scope.input_identity.clone(),
    };
    check_legacy_safety_certificate_for(&cert, &expected)
        .expect("certificate matches expected context");
}

#[test]
fn manifest_digest_is_order_sensitive_while_loaded_environment_is_canonical() {
    let tmp = TempManifestDir::new("order_sensitivity");
    let manifest_path = write_standard_bundle(&tmp);

    let manifest_ab = schema1_manifest_json(&["alloc.qv", "release.qv"]);
    let manifest_ba = schema1_manifest_json(&["release.qv", "alloc.qv"]);

    let digest_ab = sha256_hex(manifest_ab.as_bytes());
    let digest_ba = sha256_hex(manifest_ba.as_bytes());
    assert_ne!(
        digest_ab, digest_ba,
        "reordering distinct manifest modules must change the order-sensitive manifest digest"
    );

    let contracts_ab = load_resource_contract_manifest_text(&manifest_path, &manifest_ab)
        .expect("ab manifest loads");
    let contracts_ba = load_resource_contract_manifest_text(&manifest_path, &manifest_ba)
        .expect("ba manifest loads");

    assert_eq!(
        contracts_ab, contracts_ba,
        "canonicalized ResourceContracts must not depend on manifest module order"
    );
    assert_eq!(
        sources_digest(&contracts_ab),
        sources_digest(&contracts_ba),
        "canonical BTreeMap source_assumptions digest must match across module reorderings"
    );

    let cert_ab = require_safe_certificate(analyze_fixture(&contracts_ab));
    let cert_ba = require_safe_certificate(analyze_fixture(&contracts_ba));
    check_legacy_safety_certificate(&cert_ab).expect("ab certificate rechecks");
    check_legacy_safety_certificate(&cert_ba).expect("ba certificate rechecks");
}

#[test]
fn negative_duplicate_empty_and_traversal_manifests_are_rejected_fail_closed() {
    let tmp = TempManifestDir::new("malformed_manifests");
    let manifest_path = write_standard_bundle(&tmp);

    let duplicate = schema1_manifest_json(&["alloc.qv", "alloc.qv"]);
    assert!(
        load_resource_contract_manifest_text(&manifest_path, &duplicate).is_err(),
        "duplicate module entry in manifest must be rejected fail-closed"
    );

    let empty = schema1_manifest_json(&[]);
    assert!(
        load_resource_contract_manifest_text(&manifest_path, &empty).is_err(),
        "empty module list in manifest must be rejected fail-closed"
    );

    let traversal = schema1_manifest_json(&["../alloc.qv"]);
    assert!(
        load_resource_contract_manifest_text(&manifest_path, &traversal).is_err(),
        "parent-directory traversal in manifest must be rejected fail-closed"
    );
}

#[test]
fn negative_tampered_source_assumptions_fail_certificate_recheck() {
    let tmp = TempManifestDir::new("tampered_assumptions");
    let manifest_path = write_standard_bundle(&tmp);
    let manifest_text = schema1_manifest_json(&["alloc.qv", "release.qv"]);
    let contracts = load_resource_contract_manifest_text(&manifest_path, &manifest_text)
        .expect("manifest loads");

    let cert = require_safe_certificate(analyze_fixture(&contracts));
    check_legacy_safety_certificate(&cert).expect("untampered certificate rechecks");

    // 1. Tamper `source_assumptions` by replacing `release.qv` text with wrong-effect text
    //    without updating the loaded contract tables.
    let mut tampered_text = cert.clone();
    let mut modified_sources = tampered_text.contracts.source_assumptions().clone();
    let release_key = modified_sources
        .keys()
        .find(|k| Path::new(k.as_str()).file_name().and_then(|n| n.to_str()) == Some("release.qv"))
        .expect("release.qv key present")
        .clone();
    modified_sources.insert(release_key.clone(), WRONG_EFFECT_RELEASE_QV.to_owned());
    tampered_text
        .contracts
        .set_source_assumptions(modified_sources);

    assert!(
        check_source_assumptions(&tampered_text.contracts).is_err(),
        "check_source_assumptions must reject modified contract text"
    );
    assert!(
        check_legacy_safety_certificate(&tampered_text).is_err(),
        "certificate recheck must fail closed when source_assumptions are tampered"
    );

    // 2. Tamper `source_assumptions` by omitting `release.qv`.
    let mut tampered_omitted = cert;
    let mut omitted_sources = tampered_omitted.contracts.source_assumptions().clone();
    omitted_sources.remove(&release_key);
    tampered_omitted
        .contracts
        .set_source_assumptions(omitted_sources);

    assert!(
        check_legacy_safety_certificate(&tampered_omitted).is_err(),
        "certificate recheck must fail closed when a contract module is omitted"
    );
}

#[test]
fn negative_mismatched_contract_bundle_fails_recheck_and_never_certifies_safe() {
    let tmp = TempManifestDir::new("mismatched_bundle");
    let manifest_path = write_standard_bundle(&tmp);
    tmp.write_file("wrong_release.qv", WRONG_EFFECT_RELEASE_QV);

    let full_manifest = schema1_manifest_json(&["alloc.qv", "release.qv"]);
    let full_contracts = load_resource_contract_manifest_text(&manifest_path, &full_manifest)
        .expect("full manifest loads");
    let cert = require_safe_certificate(analyze_fixture(&full_contracts));

    // Incomplete contract selection: `release.qv` omitted.
    let incomplete_manifest = schema1_manifest_json(&["alloc.qv"]);
    let incomplete_contracts =
        load_resource_contract_manifest_text(&manifest_path, &incomplete_manifest)
            .expect("incomplete manifest loads");
    assert!(
        !matches!(
            analyze_fixture(&incomplete_contracts),
            UnrestrictedLegacyResult::Safe(_)
        ),
        "incomplete contract selection missing r_free must never certify Safe"
    );

    // Rechecking the valid certificate against the incomplete contract bundle fails closed.
    let mut cert_with_incomplete = cert.clone();
    cert_with_incomplete.contracts = incomplete_contracts;
    assert!(
        check_legacy_safety_certificate(&cert_with_incomplete).is_err(),
        "rechecking certificate against incomplete contract bundle must fail closed"
    );

    // Wrong-effect contract selection: `r_free` only borrows instead of releasing.
    let wrong_manifest = schema1_manifest_json(&["alloc.qv", "wrong_release.qv"]);
    let wrong_contracts = load_resource_contract_manifest_text(&manifest_path, &wrong_manifest)
        .expect("wrong-effect manifest loads");
    assert!(
        !matches!(
            analyze_fixture(&wrong_contracts),
            UnrestrictedLegacyResult::Safe(_)
        ),
        "mismatched borrow-only r_free contract must never certify Safe"
    );

    // Rechecking the valid certificate against the wrong-effect contract bundle fails closed.
    let mut cert_with_wrong = cert;
    cert_with_wrong.contracts = wrong_contracts;
    assert!(
        check_legacy_safety_certificate(&cert_with_wrong).is_err(),
        "rechecking certificate against wrong-effect contract bundle must fail closed"
    );
}

#[test]
fn negative_tampered_certificate_digest_and_expected_context_fail_closed() {
    let sources = BTreeMap::from([
        ("alloc.qv".to_owned(), ALLOC_CONTRACT_QV.to_owned()),
        ("release.qv".to_owned(), RELEASE_CONTRACT_QV.to_owned()),
    ]);
    let contracts = load_resource_contract_sources(&sources).expect("sources load");
    let cert = require_safe_certificate(analyze_fixture(&contracts));

    // Tamper `inventory_sha256` inside the certificate itself.
    let mut tampered_digest = cert.clone();
    tampered_digest.target_scope.inventory_sha256 = "0".repeat(64);
    assert!(
        check_legacy_safety_certificate(&tampered_digest).is_err(),
        "tampered certificate inventory_sha256 must fail closed"
    );

    // Supply a mismatched expected context to `check_legacy_safety_certificate_for`.
    let mismatched_expected = LegacyCertificateExpectedContext {
        inventory_sha256: "f".repeat(64),
        input_identity: cert.target_scope.input_identity.clone(),
    };
    assert!(
        check_legacy_safety_certificate_for(&cert, &mismatched_expected).is_err(),
        "mismatched expected inventory_sha256 must fail closed"
    );
}

/// Every case above, replayed and pinned by
/// `locks/contract_manifest_order_digest.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "contract_manifest_order_digest",
        "run_roundtrip",
        "contract_manifest_order_digest",
        &verdict_lock::canonical_contracts_sha256(&[
            ("alloc.qv", ALLOC_CONTRACT_QV),
            ("release.qv", RELEASE_CONTRACT_QV),
            ("wrong_release.qv", WRONG_EFFECT_RELEASE_QV),
        ]),
        &[
            (
                "positive_consistent_manifest_order_reproduces_digest_and_rechecks_safe",
                positive_consistent_manifest_order_reproduces_digest_and_rechecks_safe as fn(),
            ),
            (
                "manifest_digest_is_order_sensitive_while_loaded_environment_is_canonical",
                manifest_digest_is_order_sensitive_while_loaded_environment_is_canonical as fn(),
            ),
            (
                "negative_duplicate_empty_and_traversal_manifests_are_rejected_fail_closed",
                negative_duplicate_empty_and_traversal_manifests_are_rejected_fail_closed as fn(),
            ),
            (
                "negative_tampered_source_assumptions_fail_certificate_recheck",
                negative_tampered_source_assumptions_fail_certificate_recheck as fn(),
            ),
            (
                "negative_mismatched_contract_bundle_fails_recheck_and_never_certifies_safe",
                negative_mismatched_contract_bundle_fails_recheck_and_never_certifies_safe
                    as fn(),
            ),
            (
                "negative_tampered_certificate_digest_and_expected_context_fail_closed",
                negative_tampered_certificate_digest_and_expected_context_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/contract_manifest_order_digest.verdicts.lock"
    ));
}

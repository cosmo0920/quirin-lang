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

//! Card **W44-NO-BUILD-HEADER-PROVENANCE** — LLP64-safe conformance suite
//! verifying that header provenance is bound fail-closed through
//! `preprocessed_source` (and `line_marked_source` under
//! `MainSourceDefinitions`) in `LegacySafetyCertificate`,
//! `check_legacy_safety_certificate`, and `check_legacy_safety_certificate_for`:
//!
//! 1. An unchanged included header rechecks `Ok` under both
//!    `check_legacy_safety_certificate` and
//!    `check_legacy_safety_certificate_for`.
//! 2. Mutating an included header on disk (while keeping the `.c` source
//!    untouched) changes `preprocessed_source` and `preprocessed_source_sha256`
//!    and invalidates the prior certificate fail-closed (`Err`).
//! 3. Even a header mutation that shifts only line markers under
//!    `MainSourceDefinitions` (leaving plain `preprocessed_source` unchanged)
//!    changes `scope_evidence_sha256` and invalidates the prior certificate
//!    fail-closed (`Err`).
//! 4. Tampering with `certificate.preprocessed_source`,
//!    `certificate.target_scope.input_identity.preprocessed_source_sha256`, or
//!    `certificate.target_scope.request.include_paths` fails closed (`Err`) in
//!    `check_legacy_safety_certificate`.
//! 5. A mutated header that turns a safe unit into a resource leak is detected
//!    as `Unsafe` on reanalysis and never reuses the stale `Safe` certificate.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted headers).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyFunctionScope, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate, check_legacy_safety_certificate_for,
    legacy_certificate_expected_context,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w44_no_build_header_provenance.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w44_no_build_header_provenance test: {reason}");
            false
        }
    }
}

struct TempIncludeDir {
    path: PathBuf,
}

impl TempIncludeDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "qcore-w44-header-prov-{label}-{}-{nonce}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temporary include directory");
        Self { path }
    }

    fn write_header(&self, name: &str, contents: &str) -> PathBuf {
        let file = self.path.join(name);
        fs::write(&file, contents).expect("write temporary header");
        file
    }

    fn as_arg(&self) -> String {
        self.path.display().to_string()
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempIncludeDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// LLP64-safe declarations: `__SIZE_TYPE__` keeps `my_size_t` identical to
// Clang's target model on both LP64 Linux and LLP64 Windows MSVC; no plain
// `long` at contract positions, no `typedef enum`, no hosted headers.
const UNIT_SOURCE: &str = "\
#include \"w44_prov_cfg.h\"\n\
typedef __SIZE_TYPE__ my_size_t;\n\
void *x_alloc(my_size_t n);\n\
void x_free(void *p);\n\
int run_unit(void) {\n\
    void *p = x_alloc(W44_ALLOC_BYTES);\n\
    if (p != (void *)0) {\n\
        W44_RELEASE_STMT(p);\n\
    }\n\
    return W44_STATUS_CODE;\n\
}\n";

#[test]
fn unchanged_header_rechecks_ok_and_mutated_header_fails_closed() {
    if !clang_available() {
        return;
    }
    let dir = TempIncludeDir::new("mutated");
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 0\n\
         typedef int w44_hdr_marker_t;\n",
    );
    let unit = C11TranslationUnit {
        source: UNIT_SOURCE,
        include_paths: vec![dir.as_arg()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };

    let expected_v1 = legacy_certificate_expected_context(&unit).expect("v1 expected context");
    let cert = match analyze_unrestricted_c11(&unit, "run_unit", &contracts())
        .expect("v1 analysis succeeds")
    {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe certificate for v1 header, got {other:?}"),
    };

    // Unchanged header rechecks Ok under both structural and context-bound checks.
    check_legacy_safety_certificate(&cert).expect("unchanged certificate rechecks Ok");
    check_legacy_safety_certificate_for(&cert, &expected_v1)
        .expect("unchanged header context rechecks Ok");

    // Mutate the header on disk while leaving the `.c` source text untouched.
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 32\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 1\n",
    );

    let expected_v2 = legacy_certificate_expected_context(&unit).expect("v2 expected context");
    assert_eq!(
        expected_v1.input_identity.raw_source_sha256,
        expected_v2.input_identity.raw_source_sha256,
        "raw .c source digest is unchanged when only the header changes"
    );
    assert_ne!(
        expected_v1.input_identity.preprocessed_source_sha256,
        expected_v2.input_identity.preprocessed_source_sha256,
        "mutating the header must change preprocessed_source_sha256"
    );
    assert!(
        check_legacy_safety_certificate_for(&cert, &expected_v2).is_err(),
        "stale v1 certificate must fail closed against mutated-header v2 context"
    );
}

#[test]
fn line_marked_only_header_mutation_fails_closed_under_main_source_scope() {
    if !clang_available() {
        return;
    }
    let dir = TempIncludeDir::new("line-marked");
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 0\n\
         typedef int w44_hdr_marker_t;\n",
    );
    let unit = C11TranslationUnit {
        source: UNIT_SOURCE,
        include_paths: vec![dir.as_arg()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };

    let expected_v1 = legacy_certificate_expected_context(&unit).expect("v1 expected context");
    let cert = match analyze_unrestricted_c11(&unit, "run_unit", &contracts())
        .expect("v1 analysis succeeds")
    {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe certificate for v1 header, got {other:?}"),
    };
    check_legacy_safety_certificate_for(&cert, &expected_v1).expect("v1 context matches");

    // Add extra blank lines / comments before the header declaration so the
    // preprocessed C token stream of `run_unit` is identical, while the
    // line-marked header provenance shifts.
    dir.write_header(
        "w44_prov_cfg.h",
        "\n\n/* stale header comment shift */\n\n\
         #define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 0\n\
         typedef int w44_hdr_marker_t;\n",
    );
    let expected_v2 = legacy_certificate_expected_context(&unit).expect("v2 expected context");
    assert_ne!(
        expected_v1.input_identity.scope_evidence_sha256,
        expected_v2.input_identity.scope_evidence_sha256,
        "line-marked scope evidence digest must reflect header line shifts"
    );
    assert!(
        check_legacy_safety_certificate_for(&cert, &expected_v2).is_err(),
        "stale certificate must fail closed when header line-marked provenance changes"
    );
}

#[test]
fn tampered_preprocessed_source_or_identity_fails_closed() {
    if !clang_available() {
        return;
    }
    let dir = TempIncludeDir::new("tamper");
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 0\n\
         typedef int w44_hdr_marker_t;\n",
    );
    let unit = C11TranslationUnit {
        source: UNIT_SOURCE,
        include_paths: vec![dir.as_arg()],
        function_scope: LegacyFunctionScope::PreprocessedTranslationUnit,
        ..C11TranslationUnit::default()
    };

    let cert = match analyze_unrestricted_c11(&unit, "run_unit", &contracts())
        .expect("analysis succeeds")
    {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe certificate, got {other:?}"),
    };
    check_legacy_safety_certificate(&cert).expect("untampered certificate rechecks Ok");

    // 1. Tamper with `preprocessed_source` directly (simulating a stale/swapped
    //    header expansion).
    let mut tampered_source = cert.clone();
    tampered_source.preprocessed_source = tampered_source
        .preprocessed_source
        .replacen("16", "64", 1);
    assert_ne!(
        tampered_source.preprocessed_source, cert.preprocessed_source,
        "test must actually mutate preprocessed_source"
    );
    assert!(
        check_legacy_safety_certificate(&tampered_source).is_err(),
        "tampered preprocessed_source must fail closed"
    );

    // 2. Tamper with `preprocessed_source_sha256` in `target_scope.input_identity`.
    let mut tampered_digest = cert.clone();
    tampered_digest
        .target_scope
        .input_identity
        .preprocessed_source_sha256 = "0".repeat(64);
    assert!(
        check_legacy_safety_certificate(&tampered_digest).is_err(),
        "tampered preprocessed_source_sha256 must fail closed"
    );

    // 3. Tamper with `include_paths` in `target_scope.request` (affecting
    //    `analysis_request_sha256`).
    let mut tampered_includes = cert.clone();
    tampered_includes
        .target_scope
        .request
        .include_paths
        .push(dir.path().join("shadow").display().to_string());
    assert!(
        check_legacy_safety_certificate(&tampered_includes).is_err(),
        "tampered include_paths must fail closed via analysis_request_sha256"
    );
}

#[test]
fn mutated_header_introducing_leak_is_unsafe_and_rejects_stale_certificate() {
    if !clang_available() {
        return;
    }
    let dir = TempIncludeDir::new("leak");
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) x_free(p)\n\
         #define W44_STATUS_CODE 0\n\
         typedef int w44_hdr_marker_t;\n",
    );
    let unit = C11TranslationUnit {
        source: UNIT_SOURCE,
        include_paths: vec![dir.as_arg()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };

    let cert = match analyze_unrestricted_c11(&unit, "run_unit", &contracts())
        .expect("safe analysis succeeds")
    {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe certificate before header mutation, got {other:?}"),
    };

    // Mutate the header so the release macro becomes a no-op, introducing a leak.
    dir.write_header(
        "w44_prov_cfg.h",
        "#define W44_ALLOC_BYTES 16\n\
         #define W44_RELEASE_STMT(p) ((void)(p))\n\
         #define W44_STATUS_CODE 0\n",
    );

    let leaked_context =
        legacy_certificate_expected_context(&unit).expect("leaked expected context");
    assert!(
        check_legacy_safety_certificate_for(&cert, &leaked_context).is_err(),
        "stale Safe certificate must never validate against a header that drops release"
    );

    let result = analyze_unrestricted_c11(&unit, "run_unit", &contracts())
        .expect("reanalysis succeeds");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "reanalysis with leaking header must report Unsafe, got {result:?}"
    );
}

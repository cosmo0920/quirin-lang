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

//! Card OUT-PARAMETER-ENUM-RESULT-CLASSES — rule 11r(4) exit-specific
//! out-parameter reading admits only plain `int` results with plain integer
//! literal returns.
//!
//! Negative fail-closed controls verify that local `static` helpers returning
//! an `enum` status, `unsigned int` status, enumerator identifiers, or
//! non-literal local variable status values publish no exit-specific summary
//! and keep both the helper and its caller fail-closed (`Unknown`, never
//! `Safe` and never `Unsafe`).
//!
//! Positive controls verify that a local `static` helper returning plain `int`
//! with integer literal `0`/`-1` status values certifies a discharging caller
//! `Safe` (with a rechecked safety certificate) and diagnoses a leaking caller
//! as `Unsafe`.
//!
//! All C fixtures use `__SIZE_TYPE__` and plain `enum tag { ... };` (never
//! `size_t`, `unsigned long`, `long`, or `typedef enum`) for LLP64 safety.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, plain `enum` tag (no `typedef enum`).
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
enum x_status { X_OK = 0, X_ERR = -1 };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_parameter_enum_result_classes.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-parameter enum test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn summary_of(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected a program summary, got: {other:?}"),
    }
}

fn assert_refused_fail_closed(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "{label}: expected overall Unknown verdict, got {result:?}\n{body}"
    );
    let summary = summary_of(&result);
    let helper = summary
        .functions
        .get("r")
        .unwrap_or_else(|| panic!("{label}: missing helper `r` in summary"));
    assert_eq!(
        helper.status,
        AnalysisStatus::Unknown,
        "{label}: helper `r` must stay Unknown (diagnostics: {:?})\n{body}",
        helper.diagnostics
    );
    assert!(
        helper.diagnostics.iter().any(|diag| matches!(
            &diag.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("store through `*buf` without an out-parameter contract")
        )),
        "{label}: helper `r` must retain the refused `*buf` out-slot store diagnostic, got {:?}\n{body}",
        helper.diagnostics
    );
    let caller = summary
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("{label}: missing caller `w` in summary"));
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "{label}: caller `w` must stay fail-closed Unknown (never Safe, never Unsafe), got {:?} (diagnostics: {:?})\n{body}",
        caller.status,
        caller.diagnostics
    );
    assert!(
        !caller.diagnostics.is_empty(),
        "{label}: caller `w` must carry at least one unresolved diagnostic\n{body}"
    );
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn enum_tagged_return_with_enumerators_stays_refused() {
    assert_refused_fail_closed(
        "static enum helper returning enumerator constants X_OK / X_ERR",
        "static enum x_status r(char **buf) {\n\
             char *d = x_alloc(4);\n\
             if (!d) { return X_ERR; }\n\
             *buf = d;\n\
             return X_OK;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != X_OK) { return -1; }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn enum_tagged_return_with_integer_literals_stays_refused() {
    assert_refused_fail_closed(
        "static enum helper returning plain integer literals 0 / -1",
        "static enum x_status r(char **buf) {\n\
             char *d = x_alloc(4);\n\
             if (!d) { return -1; }\n\
             *buf = d;\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) { return -1; }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn int_return_with_enumerator_identifiers_stays_refused() {
    assert_refused_fail_closed(
        "static int helper returning enumerator identifiers X_OK / X_ERR",
        "static int r(char **buf) {\n\
             char *d = x_alloc(4);\n\
             if (!d) { return X_ERR; }\n\
             *buf = d;\n\
             return X_OK;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) { return -1; }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn unsigned_int_return_type_stays_refused() {
    assert_refused_fail_closed(
        "static unsigned int helper returning integer literals 0 / 1",
        "static unsigned int r(char **buf) {\n\
             char *d = x_alloc(4);\n\
             if (!d) { return 1; }\n\
             *buf = d;\n\
             return 0;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) { return -1; }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

#[test]
fn int_return_with_non_literal_variable_status_stays_refused() {
    assert_refused_fail_closed(
        "static int helper returning a local variable status `rc`",
        "static int r(char **buf) {\n\
             int rc = -1;\n\
             char *d = x_alloc(4);\n\
             if (!d) { return rc; }\n\
             *buf = d;\n\
             rc = 0;\n\
             return rc;\n\
         }\n\
         int w(void) {\n\
             char *b;\n\
             if (r(&b) != 0) { return -1; }\n\
             x_free(b);\n\
             return 0;\n\
         }",
    );
}

// -- Positive controls --------------------------------------------------------

#[test]
fn int_return_with_integer_literals_certifies_caller_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
        static int r(char **buf) {\n\
            char *d = x_alloc(4);\n\
            if (!d) { return -1; }\n\
            *buf = d;\n\
            return 0;\n\
        }\n\
        int w(void) {\n\
            char *b;\n\
            if (r(&b) != 0) { return -1; }\n\
            x_free(b);\n\
            return 0;\n\
        }";
    let result = analyze(body);
    let certificate = match &result {
        UnrestrictedLegacyResult::Safe(cert) => cert,
        other => panic!("expected Safe verdict for int + literal-return helper, got {other:?}"),
    };
    check_legacy_safety_certificate(certificate)
        .expect("Safe result must carry a certificate that rechecks");
    for name in ["r", "w"] {
        let func = certificate
            .summary
            .functions
            .get(name)
            .unwrap_or_else(|| panic!("missing function `{name}`"));
        assert_eq!(func.status, AnalysisStatus::Safe, "`{name}` must be Safe");
        assert!(
            func.diagnostics.is_empty(),
            "`{name}` must have no diagnostics, got {:?}",
            func.diagnostics
        );
    }
}

#[test]
fn int_return_with_integer_literals_detects_caller_leak() {
    if !clang_available() {
        return;
    }
    let body = "\
        static int r(char **buf) {\n\
            char *d = x_alloc(4);\n\
            if (!d) { return -1; }\n\
            *buf = d;\n\
            return 0;\n\
        }\n\
        int w(void) {\n\
            char *b;\n\
            if (r(&b) != 0) { return -1; }\n\
            return 0;\n\
        }";
    let result = analyze(body);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "expected Unsafe verdict when caller leaks delivered out-parameter, got {result:?}"
    );
    let summary = summary_of(&result);
    let helper = summary.functions.get("r").expect("missing helper `r`");
    assert_eq!(helper.status, AnalysisStatus::Safe);
    assert!(helper.diagnostics.is_empty());
    let caller = summary.functions.get("w").expect("missing caller `w`");
    assert_eq!(caller.status, AnalysisStatus::Unsafe);
    assert!(
        caller
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic in caller `w`, got {:?}",
        caller.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/out_parameter_enum_result_classes.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_parameter_enum_result_classes",
        "w",
        "out_parameter_enum_result_classes",
        &verdict_lock::canonical_contracts_sha256(&[(
            "out_parameter_enum_result_classes.qv",
            CONTRACTS,
        )]),
        &[
            (
                "enum_tagged_return_with_enumerators_stays_refused",
                enum_tagged_return_with_enumerators_stays_refused as fn(),
            ),
            (
                "enum_tagged_return_with_integer_literals_stays_refused",
                enum_tagged_return_with_integer_literals_stays_refused as fn(),
            ),
            (
                "int_return_with_enumerator_identifiers_stays_refused",
                int_return_with_enumerator_identifiers_stays_refused as fn(),
            ),
            (
                "unsigned_int_return_type_stays_refused",
                unsigned_int_return_type_stays_refused as fn(),
            ),
            (
                "int_return_with_non_literal_variable_status_stays_refused",
                int_return_with_non_literal_variable_status_stays_refused as fn(),
            ),
            (
                "int_return_with_integer_literals_certifies_caller_safe",
                int_return_with_integer_literals_certifies_caller_safe as fn(),
            ),
            (
                "int_return_with_integer_literals_detects_caller_leak",
                int_return_with_integer_literals_detects_caller_leak as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_parameter_enum_result_classes.verdicts.lock"
    ));
}

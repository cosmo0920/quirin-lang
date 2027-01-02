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

//! Card `W44-CALLEE-CROSS-UNIT-SUMMARY`:
//! Cross-unit callee summary import requires a unique, verified link-resolution
//! premise and an admissible pinned `Safe` external home summary; any missing,
//! ambiguous, non-`Safe`, `static`/`inline`, or unverified cross-unit callee
//! must fail closed (`Unknown` or certificate refusal), never `Safe`.
//!
//! - Positive controls:
//!   1. Unique pinned `Safe` external home summaries (`cross_inspect`,
//!      `cross_release`) exported via `export_cross_unit_homes` and scoped via
//!      `cross_unit_for_caller` certify the caller `Safe` and pass
//!      `check_legacy_safety_certificate`.
//!   2. Explicit `.qv` resource contracts for the same callees certify `Safe`
//!      without any cross-unit home evidence.
//! - Negative fail-closed controls:
//!   3. Missing cross-unit summary (no import, no `.qv` contract) stays
//!      `AnalysisStatus::Unknown` with an uncontracted-call diagnostic.
//!   4. Non-`Safe` (`Unknown`) home body is not exported and keeps the caller
//!      `AnalysisStatus::Unknown`.
//!   5. `static` and external `inline` home definitions are not exported and
//!      keep the caller `AnalysisStatus::Unknown`.
//!   6. Unverified/missing/mismatched link-resolution digest, missing home
//!      evidence, duplicate/ambiguous home evidence, and tampered pinned home
//!      source/environment/identity are refused.
//!   7. Dropping a home whose rule-40 link standing is refused via
//!      `cross_unit_retain_held` strips its import and keeps the caller
//!      `AnalysisStatus::Unknown`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, `.qv` contract extension). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CrossUnitExport, LegacyDiagnosticKind, LegacyFunctionScope,
    ResourceContracts, UnrestrictedLegacyResult, analyze_prepared_translation_unit_with_cross_unit,
    check_legacy_safety_certificate, cross_unit_for_caller, cross_unit_retain_held,
    export_cross_unit_homes, prepare_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
";

const BASE_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

const DECLARED_CALLEES_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn cross_inspect(p: ptr<mut, u8>, n: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn cross_release(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

const CALLER_SOURCE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
extern int cross_inspect(void *p, size_t n);
extern void cross_release(void *p, size_t n);

int caller_entry(size_t n) {
    void *p = q_alloc(n);
    int rc = cross_inspect(p, n);
    cross_release(p, n);
    return rc;
}
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w44_callee_cross_unit_summary test: {reason}");
            false
        }
    }
}

fn load_qv_contracts(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([(
        "w44_callee_cross_unit_summary.qv".to_owned(),
        text.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic .qv contracts load")
}

fn base_contracts() -> ResourceContracts {
    load_qv_contracts(BASE_CONTRACTS_QV)
}

fn attach_exports(
    base: &ResourceContracts,
    exports: &[CrossUnitExport],
    link_digest: &str,
) -> (
    ResourceContracts,
    Vec<qcore_c_gateway::legacy_c::CrossUnitHomeEvidence>,
) {
    let mut env = base.clone();
    let mut imports = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut obligations = BTreeMap::new();
    let mut homes = Vec::new();
    for export in exports {
        let name = export.home.function.clone();
        imports.insert(name.clone(), export.contract.clone());
        identities.insert(name.clone(), export.home.import_identity());
        obligations.insert(name, export.obligations.clone());
        homes.push(export.home.clone());
    }
    env.set_inferred_imports(imports);
    env.set_cross_unit_import_identities(identities);
    env.set_cross_unit_import_obligations(obligations);
    env.set_link_resolution_sha256(Some(link_digest.to_owned()));
    (env, homes)
}

fn assert_row_unknown(result: &UnrestrictedLegacyResult, function: &str, context: &str) {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let row = summary
                .functions
                .get(function)
                .unwrap_or_else(|| panic!("{context}: missing function row `{function}`"));
            assert_eq!(
                row.status,
                AnalysisStatus::Unknown,
                "{context}: expected `{function}` Unknown, got {:?}",
                row.status
            );
            assert!(
                row.diagnostics.iter().any(|diag| {
                    matches!(
                        &diag.kind,
                        LegacyDiagnosticKind::Unsupported { description }
                            if description.contains("uncontracted")
                    )
                }),
                "{context}: expected uncontracted-call diagnostic for `{function}`, got {:?}",
                row.diagnostics
            );
        }
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {}
        other => panic!("{context}: expected Unknown (fail-closed), got {other:?}"),
    }
}

#[test]
fn admitted_cross_unit_summary_certifies_safe_with_recheck() {
    if !clang_available() {
        return;
    }
    let home_source = format!(
        "{BASE_C_DECLS}\
int cross_inspect(void *p, size_t n) {{
    (void)p;
    return n > 0 ? 1 : 0;
}}
void cross_release(void *p, size_t n) {{
    (void)n;
    q_free(p);
}}
"
    );
    let home = prepare_translation_unit(&C11TranslationUnit {
        source: &home_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: CALLER_SOURCE,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let base = base_contracts();
    let digest = "a".repeat(64);
    let requested = BTreeSet::from(["cross_inspect".to_owned(), "cross_release".to_owned()]);
    let exports = export_cross_unit_homes(&home, &base, &requested, &digest).expect("home export");
    assert_eq!(exports.len(), 2, "both Safe external homes must export");

    let (run_env, run_homes) = attach_exports(&base, &exports, &digest);
    let scoped = cross_unit_for_caller(
        caller.preprocessed_source().expect("caller preprocessed"),
        &run_env,
        &run_homes,
    );
    assert_eq!(scoped.homes.len(), 2);
    assert!(scoped.withheld.is_none());

    let result = analyze_prepared_translation_unit_with_cross_unit(
        &caller,
        "caller_entry",
        &scoped.environment,
        &scoped.homes,
    )
    .expect("admitted cross-unit analysis");
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("expected Safe with admitted cross-unit summaries, got {result:?}");
    };
    assert_eq!(certificate.cross_unit_homes.len(), 2);
    check_legacy_safety_certificate(&certificate).expect("certificate recheck replays both halves");
}

#[test]
fn explicit_qv_declaration_takes_precedence_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: CALLER_SOURCE,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let declared = load_qv_contracts(DECLARED_CALLEES_QV);
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &declared, &[])
            .expect("declared .qv analysis");
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("expected Safe under explicit .qv contracts, got {result:?}");
    };
    assert!(certificate.cross_unit_homes.is_empty());
    check_legacy_safety_certificate(&certificate).expect("declared certificate rechecks");
}

#[test]
fn missing_cross_unit_summary_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: CALLER_SOURCE,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let base = base_contracts();
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &base, &[])
            .expect("missing-summary analysis");
    assert_row_unknown(&result, "caller_entry", "missing cross-unit summary");
}

#[test]
fn unknown_home_body_not_exported_and_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let home_source = format!(
        "{BASE_C_DECLS}\
extern void unmodeled_sink(void *p);
void cross_release(void *p, size_t n) {{
    (void)n;
    unmodeled_sink(p);
    q_free(p);
}}
"
    );
    let home = prepare_translation_unit(&C11TranslationUnit {
        source: &home_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let base = base_contracts();
    let digest = "a".repeat(64);
    let exports = export_cross_unit_homes(
        &home,
        &base,
        &BTreeSet::from(["cross_release".to_owned()]),
        &digest,
    )
    .expect("export call succeeds with empty list");
    assert!(
        exports.is_empty(),
        "Unknown home body must never export a cross-unit summary"
    );

    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: CALLER_SOURCE,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &base, &[])
            .expect("caller analysis without exported home");
    assert_row_unknown(&result, "caller_entry", "Unknown home body");
}

#[test]
fn static_and_external_inline_homes_not_exported_and_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    let base = base_contracts();
    let digest = "a".repeat(64);
    let requested = BTreeSet::from(["cross_helper".to_owned()]);
    for (label, home_source) in [
        ("static", "static void cross_helper(void *p) { (void)p; }\n"),
        (
            "external_inline",
            "inline void cross_helper(void *p) { (void)p; }\n",
        ),
    ] {
        let home = prepare_translation_unit(&C11TranslationUnit {
            source: home_source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        });
        let exports = export_cross_unit_homes(&home, &base, &requested, &digest)
            .expect("export returns empty for non-exportable linkage");
        assert!(
            exports.is_empty(),
            "{label} home definition must never export a cross-unit summary"
        );
    }

    let caller_source = format!(
        "{BASE_C_DECLS}\
extern void cross_helper(void *p);
void caller_entry(size_t n) {{
    void *p = q_alloc(n);
    cross_helper(p);
    q_free(p);
}}
"
    );
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: &caller_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &base, &[])
            .expect("caller analysis");
    assert_row_unknown(&result, "caller_entry", "static/inline home refused");
}

#[test]
fn unverified_ambiguous_or_tampered_cross_unit_evidence_refused() {
    if !clang_available() {
        return;
    }
    let home_source = format!(
        "{BASE_C_DECLS}\
void cross_release(void *p, size_t n) {{
    (void)n;
    q_free(p);
}}
"
    );
    let caller_source = format!(
        "{BASE_C_DECLS}\
extern void cross_release(void *p, size_t n);
void caller_entry(size_t n) {{
    void *p = q_alloc(n);
    cross_release(p, n);
}}
"
    );
    let home = prepare_translation_unit(&C11TranslationUnit {
        source: &home_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: &caller_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let base = base_contracts();
    let digest = "a".repeat(64);
    let exports = export_cross_unit_homes(
        &home,
        &base,
        &BTreeSet::from(["cross_release".to_owned()]),
        &digest,
    )
    .expect("home export");
    assert_eq!(exports.len(), 1);
    let (env, homes) = attach_exports(&base, &exports, &digest);

    // 1. Missing link-resolution premise digest in caller environment.
    let mut missing_link_env = env.clone();
    missing_link_env.set_link_resolution_sha256(None);
    assert!(
        analyze_prepared_translation_unit_with_cross_unit(
            &caller,
            "caller_entry",
            &missing_link_env,
            &homes,
        )
        .is_err(),
        "missing link-resolution digest must refuse"
    );

    // 2. Mismatched link-resolution digest between caller and home.
    let mut wrong_link_env = env.clone();
    wrong_link_env.set_link_resolution_sha256(Some("b".repeat(64)));
    assert!(
        analyze_prepared_translation_unit_with_cross_unit(
            &caller,
            "caller_entry",
            &wrong_link_env,
            &homes,
        )
        .is_err(),
        "mismatched link-resolution digest must refuse"
    );

    // 3. Imported contract supplied without pinned home evidence.
    assert!(
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &env, &[])
            .is_err(),
        "imported summary without pinned home evidence must refuse"
    );

    // 4. Duplicate / ambiguous home evidence for the same symbol.
    let duplicate_homes = vec![homes[0].clone(), homes[0].clone()];
    assert!(
        analyze_prepared_translation_unit_with_cross_unit(
            &caller,
            "caller_entry",
            &env,
            &duplicate_homes,
        )
        .is_err(),
        "ambiguous duplicate cross-unit homes must refuse"
    );

    // 5. Admitted certificate recheck refuses tampered home source/environment/identity.
    let UnrestrictedLegacyResult::Safe(mut cert) =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller_entry", &env, &homes)
            .expect("admitted analysis")
    else {
        panic!("expected Safe for admitted single-home caller");
    };
    check_legacy_safety_certificate(&cert).expect("untampered certificate rechecks");

    cert.cross_unit_homes[0].preprocessed_source.push(' ');
    assert!(
        check_legacy_safety_certificate(&cert).is_err(),
        "tampered home preprocessed source must fail certificate recheck"
    );

    cert.cross_unit_homes[0] = homes[0].clone();
    cert.cross_unit_homes[0].environment_sha256 = "c".repeat(64);
    assert!(
        check_legacy_safety_certificate(&cert).is_err(),
        "tampered home environment digest must fail certificate recheck"
    );

    cert.cross_unit_homes[0] = homes[0].clone();
    let mut identities = cert.contracts.cross_unit_import_identities().clone();
    identities
        .get_mut("cross_release")
        .expect("cross_release identity")
        .raw_source_sha256 = "d".repeat(64);
    cert.contracts.set_cross_unit_import_identities(identities);
    assert!(
        check_legacy_safety_certificate(&cert).is_err(),
        "tampered caller-expected home identity must fail certificate recheck"
    );
}

#[test]
fn refused_link_standing_via_retain_held_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let home_source = format!(
        "{BASE_C_DECLS}\
int cross_inspect(void *p, size_t n) {{
    (void)p;
    return n > 0 ? 1 : 0;
}}
void cross_release(void *p, size_t n) {{
    (void)n;
    q_free(p);
}}
"
    );
    let home = prepare_translation_unit(&C11TranslationUnit {
        source: &home_source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let caller = prepare_translation_unit(&C11TranslationUnit {
        source: CALLER_SOURCE,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let base = base_contracts();
    let digest = "a".repeat(64);
    let requested = BTreeSet::from(["cross_inspect".to_owned(), "cross_release".to_owned()]);
    let exports = export_cross_unit_homes(&home, &base, &requested, &digest).expect("home export");
    let (run_env, run_homes) = attach_exports(&base, &exports, &digest);
    let scoped = cross_unit_for_caller(
        caller.preprocessed_source().expect("caller preprocessed"),
        &run_env,
        &run_homes,
    );
    assert_eq!(scoped.homes.len(), 2);

    // Simulate rule-40 link-standing refusal (e.g. unlinked caller, type
    // mismatch, or dynamic relocation) dropping all refused homes.
    let refused = cross_unit_retain_held(scoped, |_| false);
    assert!(refused.homes.is_empty());
    assert!(refused.environment.inferred_imports().is_empty());
    assert!(refused.environment.cross_unit_import_identities().is_empty());

    let result = analyze_prepared_translation_unit_with_cross_unit(
        &caller,
        "caller_entry",
        &refused.environment,
        &refused.homes,
    )
    .expect("refused-standing analysis");
    assert_row_unknown(&result, "caller_entry", "refused rule-40 link standing");
}

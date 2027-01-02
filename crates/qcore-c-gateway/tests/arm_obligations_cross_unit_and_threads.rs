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

//! Card `ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS`:
//! Obligations do not cross a unit export (beyond the checked one-hop premise
//! boundary) or a spawned thread silently.
//!
//! This LLP64-safe integration suite exercises:
//! 1. **`arm_obligations` unit-grain vs declaration-grain attribution**:
//!    `Carried::of`, `Carried::extend`, `FrameCarriage::all`,
//!    `FrameCarriage::row`, and `open_description` preserve every premise and
//!    open obligation monotonically; unit-grain obligations reach every row,
//!    while declaration-grain obligations reach every row whose derivation
//!    reaches that declaration.
//! 2. **Open-obligation and uncontracted fail-closed controls**:
//!    balanced allocation certifies `Safe` with empty `rule_obligations.open`,
//!    uncontracted callees stay `Unknown` (never `Safe`), and leaked
//!    allocations stay `Unsafe` (never `Safe`).
//! 3. **Cross-unit export and import boundary controls**:
//!    a clean one-hop `Safe` home exports and certifies a caller under
//!    `check_legacy_safety_certificate`; a non-`Safe` home is withheld from
//!    export; a tampered `cross_unit_import_obligations` slot is refused at
//!    analysis and certificate verification; and a multi-hop home whose own
//!    environment holds an imported summary or obligation is refused
//!    fail-closed.
//! 4. **Spawned-thread boundary controls (`std::thread::scope`)**:
//!    analysing translation units on spawned worker threads reproduces the
//!    main-thread verdicts (`Safe` for clean balanced code, `Unknown` for
//!    uncontracted calls, `Unsafe` for leaks) with no silent obligation drop
//!    or cross-thread leakage.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `-> unit`, `ptr<mut, u8>`, no plain `long` at contract positions, no
//! `typedef enum`, no `<stddef.h>`). Contracts are synthetic test assumptions.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::arm_obligations::{Carriage, Carried, FrameCarriage, open_description};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CrossUnitExport, LegacyFunctionScope,
    LegacyFunctionSummary, PreparedTranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    analyze_prepared_translation_unit_with_cross_unit, analyze_unrestricted_c11,
    check_legacy_safety_certificate, export_cross_unit_homes, prepare_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_gateway_rule_api::Obligation;
use qcore_schemas::contract::CrossUnitObligation;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` scalars,
// no plain `long` at contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
int q_touch(void *p);
int q_uncontracted(void *p);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_touch(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "arm_obligations_cross_unit_and_threads.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic LLP64 contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS test: {reason}");
            false
        }
    }
}

fn prepared_unit(source: &str) -> PreparedTranslationUnit {
    prepare_translation_unit(&C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    })
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

fn carriage(rule: &str, name: &str) -> Carriage {
    Carriage {
        rule: rule.to_owned(),
        name: name.to_owned(),
    }
}

fn importing_environment(
    base: &ResourceContracts,
    symbol: &str,
    export: &CrossUnitExport,
    obligations: BTreeSet<CrossUnitObligation>,
) -> ResourceContracts {
    let mut env = base.clone();
    env.set_inferred_imports(BTreeMap::from([(
        symbol.to_owned(),
        export.contract.clone(),
    )]));
    env.set_cross_unit_import_identities(BTreeMap::from([(
        symbol.to_owned(),
        export.home.import_identity(),
    )]));
    if !obligations.is_empty() {
        env.set_cross_unit_import_obligations(BTreeMap::from([(symbol.to_owned(), obligations)]));
    }
    env.set_link_resolution_sha256(Some(export.home.link_resolution_sha256.clone()));
    env
}

#[test]
fn frame_carriage_unit_and_declaration_grain_preserve_open_obligations() {
    let unit_carried = Carried::of(
        "35",
        &[
            Obligation::Premise("unit_premise".to_owned()),
            Obligation::Open("unit_open".to_owned()),
        ],
    );
    let decl_open = Carried::of("37", &[Obligation::Open("decl_open".to_owned())]);
    let decl_premise = Carried::of("37", &[Obligation::Premise("asserted_allocation".to_owned())]);

    let frame = FrameCarriage {
        unit: unit_carried.clone(),
        declarations: BTreeMap::from([
            ("callee_open".to_owned(), decl_open.clone()),
            ("callee_premise".to_owned(), decl_premise.clone()),
        ]),
    };

    assert!(!frame.is_empty());

    // Unit-grain obligations reach every row, even one reaching no declarations.
    let unrelated = frame.row(|_| false);
    assert_eq!(unrelated, unit_carried);
    assert!(unrelated.open.contains(&carriage("35", "unit_open")));
    assert!(!unrelated.open.contains(&carriage("37", "decl_open")));

    // A row reaching `callee_open` inherits both unit-grain and `callee_open`'s
    // open obligation, never dropping either.
    let reaching_open = frame.row(|decl| decl == "callee_open");
    assert!(reaching_open.premises.contains(&carriage("35", "unit_premise")));
    assert!(reaching_open.open.contains(&carriage("35", "unit_open")));
    assert!(reaching_open.open.contains(&carriage("37", "decl_open")));
    assert!(
        !reaching_open
            .premises
            .contains(&carriage("37", "asserted_allocation"))
    );

    // A row reaching `callee_premise` inherits unit-grain obligations plus the
    // declaration's premise, and `row` is always a subset of `all()`.
    let reaching_premise = frame.row(|decl| decl == "callee_premise");
    assert!(
        reaching_premise
            .premises
            .contains(&carriage("37", "asserted_allocation"))
    );
    let all = frame.all();
    for subset in [&unrelated, &reaching_open, &reaching_premise] {
        assert!(subset.premises.is_subset(&all.premises));
        assert!(subset.open.is_subset(&all.open));
    }

    // `Carried::extend` is monotonic and never drops an open obligation.
    let mut merged = decl_premise.clone();
    merged.extend(decl_open.clone());
    assert!(merged.premises.contains(&carriage("37", "asserted_allocation")));
    assert!(merged.open.contains(&carriage("37", "decl_open")));

    // `open_description` identifies both the rule and the open key.
    let desc = open_description(&carriage("37", "decl_open"));
    assert!(desc.contains("37"), "missing rule in `{desc}`");
    assert!(desc.contains("decl_open"), "missing key in `{desc}`");
}

#[test]
fn balanced_allocation_certifies_safe_and_uncontracted_or_leak_fails_closed() {
    if !clang_available() {
        return;
    }

    let safe_body = "\
int balanced_unit(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    int rc = q_touch(p);
    q_free(p);
    return rc;
}
";
    let safe_res = analyze_entry(safe_body, "balanced_unit");
    let UnrestrictedLegacyResult::Safe(cert) = &safe_res else {
        panic!("expected Safe for balanced_unit, got {safe_res:?}");
    };
    check_legacy_safety_certificate(cert).expect("certificate checks");
    let safe_row = function_summary(&safe_res, "balanced_unit");
    assert_eq!(safe_row.status, AnalysisStatus::Safe);
    assert!(safe_row.rule_obligations.open.is_empty());

    let unknown_body = "\
int uncontracted_unit(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    int rc = q_uncontracted(p);
    q_free(p);
    return rc;
}
";
    let unknown_res = analyze_entry(unknown_body, "uncontracted_unit");
    assert!(
        matches!(unknown_res, UnrestrictedLegacyResult::Unknown { .. }),
        "uncontracted callee must fail closed to Unknown, got {unknown_res:?}"
    );
    let unknown_row = function_summary(&unknown_res, "uncontracted_unit");
    assert_eq!(unknown_row.status, AnalysisStatus::Unknown);

    let leak_body = "\
int leaked_unit(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    return q_touch(p);
}
";
    let leak_res = analyze_entry(leak_body, "leaked_unit");
    assert!(
        matches!(leak_res, UnrestrictedLegacyResult::Unsafe(_)),
        "leaked allocation must fail closed to Unsafe, got {leak_res:?}"
    );
}

#[test]
fn cross_unit_export_enforces_one_hop_exact_slot_and_non_safe_refusal() {
    if !clang_available() {
        return;
    }

    let base = contracts();
    let link_hash = "a".repeat(64);

    // 1. A clean `Safe` home function exports cleanly across one hop.
    let home_src = format!(
        "{BASE_C_DECLS}\n\
void *home_alloc(size_t n) {{\n\
    return q_alloc(n);\n\
}}\n"
    );
    let home_tu = prepared_unit(&home_src);
    let exports = export_cross_unit_homes(
        &home_tu,
        &base,
        &BTreeSet::from(["home_alloc".to_owned()]),
        &link_hash,
    )
    .expect("clean home exports");
    let [export] = exports.as_slice() else {
        panic!("expected one export for home_alloc, got {exports:?}");
    };
    assert!(export.obligations.is_empty());

    let caller_src = format!(
        "{BASE_C_DECLS}\n\
void *home_alloc(size_t n);\n\
int caller_entry(size_t n) {{\n\
    void *p = home_alloc(n);\n\
    if (p == 0) {{ return -1; }}\n\
    int rc = q_touch(p);\n\
    q_free(p);\n\
    return rc;\n\
}}\n"
    );
    let caller_tu = prepared_unit(&caller_src);
    let caller_env = importing_environment(&base, "home_alloc", export, BTreeSet::new());
    let caller_res = analyze_prepared_translation_unit_with_cross_unit(
        &caller_tu,
        "caller_entry",
        &caller_env,
        std::slice::from_ref(&export.home),
    )
    .expect("one-hop caller analyses");
    let UnrestrictedLegacyResult::Safe(cert) = caller_res else {
        panic!("expected Safe one-hop caller, got {caller_res:?}");
    };
    check_legacy_safety_certificate(&cert).expect("one-hop certificate replays cleanly");

    // 2. Tampering with the cross-unit obligation slot (adding an unmatched
    //    premise) is refused at both analysis and certificate check.
    let bogus_slot = BTreeSet::from([CrossUnitObligation {
        rule: "37".to_owned(),
        name: "forged_premise".to_owned(),
    }]);
    let tampered_env = importing_environment(&base, "home_alloc", export, bogus_slot.clone());
    let tampered_err = analyze_prepared_translation_unit_with_cross_unit(
        &caller_tu,
        "caller_entry",
        &tampered_env,
        std::slice::from_ref(&export.home),
    )
    .expect_err("tampered obligation slot must be refused");
    assert!(
        tampered_err.to_string().contains("obligations differ"),
        "unexpected error for tampered slot: {tampered_err}"
    );

    let mut tampered_cert = cert.clone();
    tampered_cert
        .contracts
        .set_cross_unit_import_obligations(BTreeMap::from([(
            "home_alloc".to_owned(),
            bogus_slot.clone(),
        )]));
    let cert_err = check_legacy_safety_certificate(&tampered_cert)
        .expect_err("certificate with tampered obligation slot must fail closed");
    assert!(
        cert_err.contains("obligations differ"),
        "unexpected cert error for tampered slot: {cert_err}"
    );

    // 3. Multi-hop refusal: a home whose own environment carries an import or
    //    import obligation is refused both at export and at certificate check.
    assert!(
        export_cross_unit_homes(
            &home_tu,
            &caller_env,
            &BTreeSet::from(["home_alloc".to_owned()]),
            &link_hash,
        )
        .is_err(),
        "multi-hop home export must be refused"
    );
    let mut multi_hop_cert = cert.clone();
    multi_hop_cert.cross_unit_homes[0]
        .environment
        .set_cross_unit_import_obligations(BTreeMap::from([(
            "upstream_home".to_owned(),
            bogus_slot,
        )]));
    let multi_hop_err = check_legacy_safety_certificate(&multi_hop_cert)
        .expect_err("multi-hop home in certificate must fail closed");
    assert!(
        multi_hop_err.contains("depends on another imported summary"),
        "unexpected multi-hop error: {multi_hop_err}"
    );

    // 4. Non-`Safe` home is withheld from export (never crosses).
    let unsafe_home_src = format!(
        "{BASE_C_DECLS}\n\
int bad_home(void *p) {{\n\
    return q_uncontracted(p);\n\
}}\n"
    );
    let bad_home_tu = prepared_unit(&unsafe_home_src);
    let bad_exports = export_cross_unit_homes(
        &bad_home_tu,
        &base,
        &BTreeSet::from(["bad_home".to_owned()]),
        &link_hash,
    )
    .expect("export call completes");
    assert!(
        bad_exports.is_empty(),
        "non-Safe home must not be exported, got {bad_exports:?}"
    );
}

#[test]
fn spawned_threads_preserve_fail_closed_verdicts_without_obligation_leakage() {
    if !clang_available() {
        return;
    }

    let safe_body = "\
int worker_safe(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    int rc = q_touch(p);
    q_free(p);
    return rc;
}
";
    let unknown_body = "\
int worker_unknown(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    int rc = q_uncontracted(p);
    q_free(p);
    return rc;
}
";
    let leak_body = "\
int worker_leak(size_t n) {
    void *p = q_alloc(n);
    if (p == 0) {
        return -1;
    }
    return q_touch(p);
}
";

    let (safe_status, safe_open_empty, unknown_status, leak_status) =
        std::thread::scope(|scope| {
            let t_safe = scope.spawn(|| {
                let res = analyze_entry(safe_body, "worker_safe");
                let UnrestrictedLegacyResult::Safe(cert) = &res else {
                    panic!("expected Safe on worker thread, got {res:?}");
                };
                check_legacy_safety_certificate(cert).expect("worker cert checks");
                let row = function_summary(&res, "worker_safe");
                (row.status, row.rule_obligations.open.is_empty())
            });
            let t_unknown = scope.spawn(|| {
                let res = analyze_entry(unknown_body, "worker_unknown");
                function_summary(&res, "worker_unknown").status
            });
            let t_leak = scope.spawn(|| {
                let res = analyze_entry(leak_body, "worker_leak");
                function_summary(&res, "worker_leak").status
            });
            let (s_status, s_open_empty) = t_safe.join().expect("safe worker joined");
            let u_status = t_unknown.join().expect("unknown worker joined");
            let l_status = t_leak.join().expect("leak worker joined");
            (s_status, s_open_empty, u_status, l_status)
        });

    assert_eq!(safe_status, AnalysisStatus::Safe);
    assert!(safe_open_empty);
    assert_eq!(unknown_status, AnalysisStatus::Unknown);
    assert_eq!(leak_status, AnalysisStatus::Unsafe);
}

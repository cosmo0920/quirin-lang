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

//! Card `LIBC-READING-PREMISES-TYPED-DISCHARGE` (Batch 89, Run 2 Cycle 20/20):
//! verifies fail-closed enforcement for libc reading premises
//! (`__errno_location` and `strerror`, named premise `nested_call_admission`):
//!
//! * **Explicit premise recording on contracted readings:** `__errno_location`
//!   (in `ScalarCondition`, `ScalarReturn`, and `NestedArgument` positions) and
//!   `strerror` (in `NestedArgument` position) carry explicit
//!   `nested_call_admission` premises (3 atoms for `__errno_location`, 5 atoms
//!   for `strerror`), remain explicitly recorded in row dependencies and
//!   `reading_site_evidence` captures, and never silently discharge universal
//!   atoms (`universal_disposition == "open"`).
//! * **Nine-coordinate `Context` & graph binding controls:**
//!   `reading_site_evidence::bind` and `qcore_contract::hypothesis::compose`
//!   refuse mismatched `Context` coordinates, unbound `(route, declaration)`
//!   pairs (such as `strerror` on `ScalarCondition` or `ScalarReturn`), and
//!   forged/incomplete graphs. A `Refuted` atom stays `Refuted` (evidence-only,
//!   never a reachable C violation).
//! * **Fail-closed `Unknown` when uncontracted, mismatched, local, or unbound:**
//!   omitting `errno.qv`, declaring `__errno_location` with a non-scalar pointer
//!   return (`void *` or `struct box *`), defining `__errno_location` locally
//!   in the translation unit, or reading `strerror` in a scalar condition or
//!   scalar return position all refuse fail-closed `Unknown`.
//! * **Custody leak detection preserved:** leaking an owned allocation along a
//!   branch guarded by `*__errno_location() == 11` is reported `Unsafe`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` / `ptr<const, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::contract_dependencies::{self, Recording, UnitRecord};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionScope, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::reading_site_evidence::{
    self, PREMISE, Route, validate_observation_environment,
};
use qcore_contract::contract_loader::{declared_premises, load_resource_contract_sources};
use qcore_contract::hypothesis::{compose, digest, erasure, replay};
use qcore_schemas::hypothesis::{Context, Disposition, Evidence, Instance, Warrant};

const LIBC_ERRNO_CONTRACT: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/errno.qv");

// LLP64-safe helper declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const HELPER_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *alloc_buf(size_t n);
void free_buf(void *p);
void report_code(int code);
void report_msg(const char *msg);
";

const LIBC_DECLARATIONS: &str = "\
int *__errno_location(void);
char *strerror(int errnum);
";

const HELPER_CONTRACTS: &str = r#"module contract;

extern fn alloc_buf(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn free_buf(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn report_code(code: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(code);
    ensures normal resource_return_none();
};

extern fn report_msg(msg: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};
"#;

fn contracts_with_libc() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "helpers.qv".to_owned(),
            HELPER_CONTRACTS.to_owned(),
        ),
        (
            "libc/errno.qv".to_owned(),
            LIBC_ERRNO_CONTRACT.to_owned(),
        ),
    ]))
    .expect("helper + libc/errno.qv contract modules load")
}

fn contracts_without_libc() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "helpers.qv".to_owned(),
        HELPER_CONTRACTS.to_owned(),
    )]))
    .expect("helper-only contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent LIBC-READING-PREMISES-TYPED-DISCHARGE test: {reason}"
            );
            false
        }
    }
}

fn analyze_recorded(
    declarations: &str,
    body: &str,
    entry: &str,
    contracts: &ResourceContracts,
) -> (LegacyFunctionSummary, LegacyProgramSummary, UnitRecord) {
    let source = format!("{HELPER_DECLARATIONS}{declarations}{body}\n");
    let recording = Recording::start();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let record = recording.finish();
    let program = match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    };
    let function = program.functions[entry].clone();
    (function, program, record)
}

fn sample_context(entry: &str, primary_source_sha256: &str) -> Context {
    Context {
        artifact: format!("test-unit#{entry}"),
        property: "resource-custody.v1".to_owned(),
        semantic_profile: "c11-resource-custody.v1".to_owned(),
        scope: "main-source-definitions".to_owned(),
        bounds: "bounded-local-site".to_owned(),
        assumptions: "libc-reading-premise".to_owned(),
        source_identity: primary_source_sha256.to_owned(),
        build_identity: "llp64-safe-test-build".to_owned(),
        evidence_version: "v1".to_owned(),
    }
}

#[test]
fn libc_contracts_explicitly_record_nested_call_admission_premises() {
    let loaded = contracts_with_libc();
    let premises = declared_premises(&loaded).expect("declared premises rederive");
    for decl in ["__errno_location", "strerror"] {
        let list = premises
            .get(decl)
            .unwrap_or_else(|| panic!("expected explicit premise on `{decl}`"));
        assert!(
            list.iter().any(|p| p.name == PREMISE),
            "`{decl}` must explicitly record `{PREMISE}`: {list:?}"
        );
    }

    let graphs = replay(loaded.source_assumptions()).expect("hypothesis graphs replay");
    for (decl, expected_atoms) in [("__errno_location", 3usize), ("strerror", 5usize)] {
        let graph = graphs
            .get(decl)
            .unwrap_or_else(|| panic!("expected hypothesis graph for `{decl}`"));
        assert_eq!(graph.atoms.len(), expected_atoms);
        assert_eq!(graph.premises[PREMISE].children.len(), expected_atoms);
        let erased = erasure(graph).expect("erasure succeeds");
        assert_eq!(erased.len(), 1);
        assert_eq!(erased[0].name, PREMISE);
    }
}

#[test]
fn errno_location_routes_certify_and_record_explicit_open_reading_evidence() {
    if !clang_available() {
        return;
    }
    let loaded = contracts_with_libc();
    let graphs = replay(loaded.source_assumptions()).expect("hypothesis graphs replay");
    let errno_graph = &graphs["__errno_location"];

    let cases = [
        (
            "errno_cond_ok",
            Route::ScalarCondition,
            r#"
int errno_cond_ok(size_t n) {
    void *p = alloc_buf(n);
    if (!p) {
        if (*__errno_location() == 11) {
            return -1;
        }
        return -2;
    }
    free_buf(p);
    return 0;
}
"#,
        ),
        (
            "errno_return_ok",
            Route::ScalarReturn,
            r#"
int errno_return_ok(size_t n) {
    void *p = alloc_buf(n);
    if (!p) {
        return *__errno_location();
    }
    free_buf(p);
    return 0;
}
"#,
        ),
        (
            "errno_nested_ok",
            Route::NestedArgument,
            r#"
int errno_nested_ok(size_t n) {
    void *p = alloc_buf(n);
    if (!p) {
        report_code(*__errno_location());
        return -1;
    }
    free_buf(p);
    return 0;
}
"#,
        ),
    ];

    for (entry, expected_route, body) in cases {
        let (summary, program, record) =
            analyze_recorded(LIBC_DECLARATIONS, body, entry, &loaded);
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "`{entry}` should certify Safe with contracted __errno_location: {:?}",
            summary.diagnostics
        );
        let deps = contract_dependencies::row_dependencies(&record, &program, &loaded);
        assert!(
            deps[entry].declarations.contains("__errno_location"),
            "`{entry}` row dependencies must explicitly record `__errno_location`: {:?}",
            deps[entry].declarations
        );
        let obs = record
            .reading_sites
            .iter()
            .find(|o| {
                o.function == entry
                    && o.declaration == "__errno_location"
                    && o.route == expected_route
            })
            .unwrap_or_else(|| {
                panic!(
                    "expected `{expected_route:?}` observation for `{entry}`: {:?}",
                    record.reading_sites
                )
            });
        validate_observation_environment(obs, &record.reading_environments)
            .expect("captured reading environment validates");

        let ctx = sample_context(entry, &obs.primary_source_sha256);
        let receipt = reading_site_evidence::bind(obs, &ctx, errno_graph)
            .expect("bound observation produces evidence-only receipt");
        assert_eq!(receipt.universal_disposition, "open");
        assert_eq!(receipt.claim, "accepted-local-checker-fragment");
        assert_eq!(receipt.coverage, "selected-observations-only");
        assert_eq!(receipt.proposition_ids.len(), 3);
        assert_eq!(
            receipt.proposition_ids["checked_reading_route"],
            "libc.__errno_location.nested_call_admission.checked_reading_route.v1"
        );
        assert_eq!(
            receipt.proposition_ids["scalar_declaration"],
            "libc.__errno_location.nested_call_admission.scalar_declaration.v1"
        );
        assert_eq!(
            receipt.proposition_ids["untracked_effects"],
            "libc.__errno_location.nested_call_admission.untracked_effects.v1"
        );

        // Stale or incomplete nine-coordinate Context must be refused fail-closed.
        let mut wrong_source = ctx.clone();
        wrong_source.source_identity = "0".repeat(64);
        assert!(reading_site_evidence::bind(obs, &wrong_source, errno_graph).is_err());

        let mut empty_build = ctx.clone();
        empty_build.build_identity.clear();
        assert!(reading_site_evidence::bind(obs, &empty_build, errno_graph).is_err());

        let mut wrong_property = ctx.clone();
        wrong_property.property = "other-property.v1".to_owned();
        assert!(reading_site_evidence::bind(obs, &wrong_property, errno_graph).is_err());
    }
}

#[test]
fn strerror_nested_argument_records_premise_and_refuses_unbound_routes() {
    if !clang_available() {
        return;
    }
    let loaded = contracts_with_libc();
    let graphs = replay(loaded.source_assumptions()).expect("hypothesis graphs replay");
    let strerror_graph = &graphs["strerror"];

    let body = r#"
int strerror_nested_ok(size_t n, int err) {
    void *p = alloc_buf(n);
    if (!p) {
        report_msg(strerror(err));
        return -1;
    }
    free_buf(p);
    return 0;
}
"#;
    let (summary, program, record) =
        analyze_recorded(LIBC_DECLARATIONS, body, "strerror_nested_ok", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "`strerror_nested_ok` should certify Safe with contracted strerror: {:?}",
        summary.diagnostics
    );
    let deps = contract_dependencies::row_dependencies(&record, &program, &loaded);
    assert!(
        deps["strerror_nested_ok"].declarations.contains("strerror"),
        "row dependencies must explicitly record `strerror`: {:?}",
        deps["strerror_nested_ok"].declarations
    );
    let obs = record
        .reading_sites
        .iter()
        .find(|o| {
            o.function == "strerror_nested_ok"
                && o.declaration == "strerror"
                && o.route == Route::NestedArgument
        })
        .unwrap_or_else(|| {
            panic!(
                "expected NestedArgument observation for `strerror`: {:?}",
                record.reading_sites
            )
        });
    validate_observation_environment(obs, &record.reading_environments)
        .expect("captured strerror environment validates");

    let ctx = sample_context("strerror_nested_ok", &obs.primary_source_sha256);
    let receipt = reading_site_evidence::bind(obs, &ctx, strerror_graph)
        .expect("bound strerror observation produces evidence-only receipt");
    assert_eq!(receipt.universal_disposition, "open");
    assert_eq!(receipt.proposition_ids.len(), 5);

    // Unbound `(route, declaration)` pairs for `strerror` must be refused by `bind`.
    for unbound_route in [Route::ScalarCondition, Route::ScalarReturn] {
        let mut forged = obs.clone();
        forged.route = unbound_route;
        assert!(
            reading_site_evidence::bind(&forged, &ctx, strerror_graph).is_err(),
            "unbound route for `strerror` must be refused fail-closed"
        );
    }

    // Forged graph missing an atom must be refused by `bind`.
    let mut forged_graph = strerror_graph.clone();
    forged_graph.atoms.remove("parameters_borrowed");
    assert!(reading_site_evidence::bind(obs, &ctx, &forged_graph).is_err());

    // Hypothesis composition: context mismatch fails closed; refuted atom stays Refuted.
    let evidence: Vec<Evidence> = strerror_graph
        .atoms
        .values()
        .map(|atom| Evidence {
            atom: atom.id.clone(),
            atom_sha256: qcore_schemas::sha256_hex(
                &serde_json::to_vec(atom).expect("atom serializes"),
            ),
            context: ctx.clone(),
            disposition: Disposition::Supported,
            warrant: Warrant::ProviderProposed,
            reference: "synthetic control".to_owned(),
        })
        .collect();
    let mut instance = Instance {
        graph_sha256: digest(strerror_graph).expect("graph digests"),
        graph: strerror_graph.clone(),
        context: ctx.clone(),
        evidence,
    };
    assert_eq!(
        compose(&instance, &ctx, strerror_graph, PREMISE).expect("matching context composes"),
        Disposition::Supported
    );
    instance.evidence[0].disposition = Disposition::Refuted;
    assert_eq!(
        compose(&instance, &ctx, strerror_graph, PREMISE).expect("refutation composes"),
        Disposition::Refuted
    );
    let mut mismatched_ctx = ctx.clone();
    mismatched_ctx.build_identity = "different-build".to_owned();
    assert!(compose(&instance, &mismatched_ctx, strerror_graph, PREMISE).is_err());
}

#[test]
fn uncontracted_errno_location_and_strerror_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let without_libc = contracts_without_libc();

    let cases = [
        (
            "uncontracted_errno_cond",
            r#"
int uncontracted_errno_cond(void) {
    if (*__errno_location() == 11) {
        return 1;
    }
    return 0;
}
"#,
        ),
        (
            "uncontracted_errno_return",
            r#"
int uncontracted_errno_return(void) {
    return *__errno_location();
}
"#,
        ),
        (
            "uncontracted_strerror_nested",
            r#"
int uncontracted_strerror_nested(int err) {
    report_msg(strerror(err));
    return 0;
}
"#,
        ),
    ];

    for (entry, body) in cases {
        let (summary, _program, record) =
            analyze_recorded(LIBC_DECLARATIONS, body, entry, &without_libc);
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "uncontracted `{entry}` must fail closed Unknown: {:?}",
            summary.diagnostics
        );
        assert!(
            record.reading_sites.is_empty(),
            "uncontracted `{entry}` must not publish reading-site observations: {:?}",
            record.reading_sites
        );
    }
}

#[test]
fn mismatched_declaration_local_body_and_unbound_strerror_routes_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts_with_libc();

    // 1. Non-scalar pointer return declaration (`struct box *__errno_location(void)`).
    let non_scalar_decl = "struct box { int v; };\nstruct box *__errno_location(void);\n";
    let (summary, _, _) = analyze_recorded(
        non_scalar_decl,
        r#"
int bad_errno_non_scalar(void) {
    if (__errno_location()->v == 11) {
        return 1;
    }
    return 0;
}
"#,
        "bad_errno_non_scalar",
        &loaded,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "non-scalar `__errno_location` declaration must fail closed Unknown: {:?}",
        summary.diagnostics
    );

    // 2. Local definition of `__errno_location` in the same TU (not external).
    let local_body_decl = "static int local_errno_slot;\nint *__errno_location(void) { return &local_errno_slot; }\n";
    let (summary, _, _) = analyze_recorded(
        local_body_decl,
        r#"
int local_errno_cond(void) {
    if (*__errno_location() == 11) {
        return 1;
    }
    return 0;
}
"#,
        "local_errno_cond",
        &loaded,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "local `__errno_location` body must fail closed Unknown: {:?}",
        summary.diagnostics
    );

    // 3. `strerror` in unbound ScalarCondition / ScalarReturn positions.
    for (entry, body) in [
        (
            "strerror_scalar_cond_unbound",
            r#"
int strerror_scalar_cond_unbound(void) {
    if (*strerror(1) == 0) {
        return 1;
    }
    return 0;
}
"#,
        ),
        (
            "strerror_scalar_return_unbound",
            r#"
int strerror_scalar_return_unbound(void) {
    return *strerror(1);
}
"#,
        ),
    ] {
        let (summary, _, record) = analyze_recorded(LIBC_DECLARATIONS, body, entry, &loaded);
        assert_eq!(
            summary.status,
            AnalysisStatus::Unknown,
            "unbound `{entry}` must fail closed Unknown: {:?}",
            summary.diagnostics
        );
        assert!(
            record.reading_sites.is_empty(),
            "unbound `{entry}` must not publish reading-site observations: {:?}",
            record.reading_sites
        );
    }
}

#[test]
fn custody_leak_under_errno_condition_is_still_reported_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts_with_libc();
    let body = r#"
int errno_cond_leak(size_t n) {
    void *p = alloc_buf(n);
    if (!p) {
        return -1;
    }
    if (*__errno_location() == 11) {
        return -2;
    }
    free_buf(p);
    return 0;
}
"#;
    let (summary, _, _) = analyze_recorded(LIBC_DECLARATIONS, body, "errno_cond_leak", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaking `p` along an `*__errno_location() == 11` branch must be reported Unsafe: {:?}",
        summary.diagnostics
    );
}

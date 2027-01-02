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

//! Card `GATEWAY-CONSERVATIVE-UNATTACHED` (Batch 89, Run 2 Cycle 20/20):
//! end-to-end conformance test exercising the conservative-checker invariants
//! formalized in `proof/QCore/GatewayConservativeSoundness.lean` across the
//! four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`):
//!
//! * **Balanced certified (`Safe`) + independent certificate recheck:** clean
//!   acquire, null-guarded borrow, and release certify `Safe` and pass
//!   `check_legacy_safety_certificate`.
//! * **Review-pending hold (`Pending`):** a callee whose contract carries
//!   `requires resource_review_pending(...)` stays fail-closed `Pending` and
//!   never promotes to `Safe`.
//! * **Missing contract (`Unknown`):** passing an owned handle to a callee
//!   without a declared resource contract stays fail-closed `Unknown` and
//!   never promotes to `Safe`.
//! * **Custody refutations (`Unsafe`):** leak, double-release, and
//!   use-after-release each yield `Unsafe` with the matching diagnostic kind.
//! * **Unit composition & non-promotion:** multi-function translation units
//!   fold function verdicts via the lattice join `Safe < Pending < Unknown <
//!   Unsafe`, so `Pending`, `Unknown`, and `Unsafe` never fold back to `Safe`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! no hosted headers, `-> unit`, `ptr<mut, u8>` / `ptr<const, u8>`, and
//! `resource_released(p, nonnull)` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::verdict::Verdict;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct gc_box {
    int count;
};
void *gc_alloc(size_t n);
void gc_release(void *p);
void gc_release_pending(void *p, int flags);
int gc_observe(const void *p);
void gc_uncontracted(void *p);
struct gc_box *gc_box_alloc(size_t n);
void gc_box_release(struct gc_box *b);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn gc_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn gc_release(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn gc_release_pending(p: ptr<mut, u8>, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_review_pending("is release unconditional on every path?");
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};

extern fn gc_observe(p: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn gc_box_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn gc_box_release(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
};
"#;

const FN_SAFE: &str = r#"
int balanced_safe(size_t n) {
    void *p = gc_alloc(n);
    if (!p) {
        return 0;
    }
    int observed = gc_observe(p);
    gc_release(p);
    return observed;
}
"#;

const FN_PENDING: &str = r#"
void held_pending(size_t n) {
    void *p = gc_alloc(n);
    if (!p) {
        return;
    }
    gc_release_pending(p, 0);
}
"#;

const FN_UNKNOWN_MISSING_CONTRACT: &str = r#"
void missing_contract_unknown(size_t n) {
    void *p = gc_alloc(n);
    if (!p) {
        return;
    }
    gc_uncontracted(p);
    gc_release(p);
}
"#;

const FN_UNSAFE_LEAK: &str = r#"
int leak_unsafe(size_t n) {
    void *p = gc_alloc(n);
    if (!p) {
        return 0;
    }
    return gc_observe(p);
}
"#;

const FN_UNSAFE_DOUBLE_RELEASE: &str = r#"
void double_release_unsafe(size_t n) {
    void *p = gc_alloc(n);
    if (!p) {
        return;
    }
    gc_release(p);
    gc_release(p);
}
"#;

const FN_UNSAFE_USE_AFTER_RELEASE: &str = r#"
int use_after_release_unsafe(size_t n) {
    struct gc_box *b = gc_box_alloc(n);
    if (!b) {
        return 0;
    }
    gc_box_release(b);
    return b->count;
}
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "gateway_conservative_unattached.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("conservative-checker test contract module loads")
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
                "skipping Clang-dependent GATEWAY-CONSERVATIVE-UNATTACHED test: {reason}"
            );
            false
        }
    }
}

fn analyze_unit(bodies: &[&str], entry: &str, loaded: &ResourceContracts) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_DECLARATIONS}\n{}\n", bodies.join("\n"));
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        loaded,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn extract_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected program summary in result, got {other:?}"),
    }
}

#[test]
fn balanced_certified_function_is_safe_and_rechecks() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let result = analyze_unit(&[FN_SAFE], "balanced_safe", &loaded);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate must independently recheck");
            assert_eq!(certificate.summary.status, AnalysisStatus::Safe);
            assert_eq!(certificate.summary.status.verdict(), Verdict::Safe);
            assert_eq!(
                certificate.summary.functions["balanced_safe"].status,
                AnalysisStatus::Safe
            );
        }
        other => panic!("balanced certified function must be Safe, got {other:?}"),
    }
}

#[test]
fn review_pending_contract_stays_pending_and_never_promotes_to_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let result = analyze_unit(&[FN_PENDING], "held_pending", &loaded);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "review-pending contract must never certify Safe: {result:?}"
    );
    let summary = extract_summary(&result);
    assert_eq!(summary.status, AnalysisStatus::Pending);
    assert_eq!(summary.status.verdict(), Verdict::Pending);
    assert_eq!(
        summary.functions["held_pending"].status,
        AnalysisStatus::Pending
    );
}

#[test]
fn missing_contract_stays_unknown_and_never_promotes_to_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let result = analyze_unit(
        &[FN_UNKNOWN_MISSING_CONTRACT],
        "missing_contract_unknown",
        &loaded,
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "missing callee contract must fail closed to Unknown: {result:?}"
    );
    let summary = extract_summary(&result);
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    assert_eq!(summary.status.verdict(), Verdict::Unknown);
    assert_eq!(
        summary.functions["missing_contract_unknown"].status,
        AnalysisStatus::Unknown
    );
}

#[test]
fn custody_refutations_leak_double_release_use_after_release_are_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();

    // 1. Leak
    let leak_res = analyze_unit(&[FN_UNSAFE_LEAK], "leak_unsafe", &loaded);
    match &leak_res {
        UnrestrictedLegacyResult::Unsafe(summary) => {
            assert_eq!(summary.status, AnalysisStatus::Unsafe);
            assert_eq!(summary.status.verdict(), Verdict::Unsafe);
            let func = &summary.functions["leak_unsafe"];
            assert_eq!(func.status, AnalysisStatus::Unsafe);
            assert!(
                func.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
                "expected Leak diagnostic, got {:?}",
                func.diagnostics
            );
        }
        other => panic!("leak must be Unsafe, got {other:?}"),
    }

    // 2. Double release
    let double_res = analyze_unit(&[FN_UNSAFE_DOUBLE_RELEASE], "double_release_unsafe", &loaded);
    match &double_res {
        UnrestrictedLegacyResult::Unsafe(summary) => {
            assert_eq!(summary.status, AnalysisStatus::Unsafe);
            assert_eq!(summary.status.verdict(), Verdict::Unsafe);
            let func = &summary.functions["double_release_unsafe"];
            assert_eq!(func.status, AnalysisStatus::Unsafe);
            assert!(
                func.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
                "expected DoubleRelease diagnostic, got {:?}",
                func.diagnostics
            );
        }
        other => panic!("double release must be Unsafe, got {other:?}"),
    }

    // 3. Use after release
    let uar_res = analyze_unit(
        &[FN_UNSAFE_USE_AFTER_RELEASE],
        "use_after_release_unsafe",
        &loaded,
    );
    match &uar_res {
        UnrestrictedLegacyResult::Unsafe(summary) => {
            assert_eq!(summary.status, AnalysisStatus::Unsafe);
            assert_eq!(summary.status.verdict(), Verdict::Unsafe);
            let func = &summary.functions["use_after_release_unsafe"];
            assert_eq!(func.status, AnalysisStatus::Unsafe);
            assert!(
                func.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
                "expected UseAfterRelease diagnostic, got {:?}",
                func.diagnostics
            );
        }
        other => panic!("use-after-release must be Unsafe, got {other:?}"),
    }
}

#[test]
fn unit_composition_follows_four_value_lattice_and_never_promotes_non_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let cases: &[(&[&str], &str, AnalysisStatus)] = &[
        (&[FN_SAFE, FN_PENDING], "balanced_safe", AnalysisStatus::Pending),
        (
            &[FN_SAFE, FN_PENDING, FN_UNKNOWN_MISSING_CONTRACT],
            "balanced_safe",
            AnalysisStatus::Unknown,
        ),
        (
            &[FN_SAFE, FN_UNKNOWN_MISSING_CONTRACT, FN_UNSAFE_LEAK],
            "balanced_safe",
            AnalysisStatus::Unsafe,
        ),
        (
            &[
                FN_PENDING,
                FN_UNKNOWN_MISSING_CONTRACT,
                FN_UNSAFE_DOUBLE_RELEASE,
            ],
            "held_pending",
            AnalysisStatus::Unsafe,
        ),
    ];

    for &(bodies, entry, expected) in cases {
        let result = analyze_unit(bodies, entry, &loaded);
        assert!(
            !matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "unit containing non-Safe function must never certify Safe (expected {expected:?})"
        );
        let summary = extract_summary(&result);
        assert_eq!(summary.status, expected, "entry={entry}");
        assert_eq!(
            summary.status.verdict(),
            Verdict::fold(summary.functions.values().map(|f| f.status.verdict())),
            "unit verdict must equal lattice fold of function verdicts (entry={entry})"
        );
    }
}

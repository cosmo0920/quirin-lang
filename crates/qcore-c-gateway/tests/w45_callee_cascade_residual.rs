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

//! Card `W45-CALLEE-CASCADE-RESIDUAL`: fail-closed callee-summary cascade
//! (`derive_custody_summaries`) and rule-12k uncontracted-callee attribution.
//!
//! - Positive controls:
//!   1. Multi-hop validated callee cascades (3-hop borrowed chain + release
//!      wrapper, and 2-hop allocation wrapper chain) discharge callers to `Safe`
//!      with a certificate that rechecks under `check_legacy_safety_certificate`.
//!   2. Contrast with rule 12k: an indirect-access argument to a contracted
//!      `Borrowed` callee certifies `Safe`.
//! - Negative / fail-closed controls:
//!   3. Direct and multi-hop calls to an uncontracted external leaf block the
//!      caller to `Unknown` (never `Safe`), with no optimistic fallback.
//!   4. Non-`static` external `inline` callees publish no derived summary and
//!      leave callers `Unknown` (never `Safe`).
//!   5. Validated borrowed helper cascades preserve ownership tracking: a
//!      leaked buffer still reports `Unsafe` (`Leak`).
//!   6. Rule 12k re-attributes indirect-access gate refusals of uncontracted
//!      callees (both statement form and whole-call return form) to
//!      `call to uncontracted function`, preserving `Unknown` (never `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, `.qv` contract extension). Contracts are
//! synthetic trusted test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct w_item { int count; };
struct w_box { int flag; struct w_item *item; };
struct w_box *c_alloc(size_t n);
void c_free(struct w_box *p);
void c_touch(struct w_box *p);
void c_touch_int(int v);
int ext_uncontracted_int(int v);
void ext_uncontracted_ptr(struct w_box *p);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn c_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn c_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn c_touch(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn c_touch_int(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w45_callee_cascade_residual.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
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
            eprintln!("skipping Clang-dependent W45 callee-cascade test: {reason}");
            false
        }
    }
}

fn analyze(source_body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{source_body}\n");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .expect("analysis of well-formed C11 fixture succeeds")
}

fn program_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary, got {other:?}"),
    }
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    program_summary(result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}` in summary"))
        .clone()
}

fn assert_safe(source_body: &str, entry: &str) {
    let result = analyze(source_body, entry);
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for `{entry}`, got {other:?}"),
    }
}

#[test]
fn multi_hop_validated_callee_cascade_certifies_safe() {
    if !clang_available() {
        return;
    }

    // 3-hop borrowed cascade + 1-hop release wrapper over declared leaves.
    let borrow_and_release_cascade = "\
static void hop1(struct w_box *p) {
    c_touch(p);
}
static void hop2(struct w_box *p) {
    hop1(p);
}
static void release_hop(struct w_box *p) {
    c_free(p);
}
void top(size_t n) {
    struct w_box *p = c_alloc(n);
    if (!p) {
        return;
    }
    hop2(p);
    release_hop(p);
}
";
    assert_safe(borrow_and_release_cascade, "top");

    // 2-hop allocation wrapper cascade over a declared allocator leaf.
    let alloc_cascade = "\
static struct w_box *alloc_hop1(size_t n) {
    return c_alloc(n);
}
static struct w_box *alloc_hop2(size_t n) {
    return alloc_hop1(n);
}
static void release_hop(struct w_box *p) {
    c_free(p);
}
void top_alloc(size_t n) {
    struct w_box *p = alloc_hop2(n);
    if (!p) {
        return;
    }
    c_touch(p);
    release_hop(p);
}
";
    assert_safe(alloc_cascade, "top_alloc");
}

#[test]
fn uncontracted_leaf_blocks_direct_and_multi_hop_callers_to_unknown() {
    if !clang_available() {
        return;
    }

    // Direct call to an uncontracted external callee fails closed to Unknown.
    let direct = "\
void top_direct(struct w_box *p) {
    ext_uncontracted_ptr(p);
}
";
    let direct_result = analyze(direct, "top_direct");
    assert!(
        matches!(direct_result, UnrestrictedLegacyResult::Unknown { .. }),
        "direct uncontracted call must fail closed to Unknown, got {direct_result:?}"
    );
    let direct_fn = function_summary(&direct_result, "top_direct");
    assert_eq!(direct_fn.status, AnalysisStatus::Unknown);
    assert!(
        direct_fn.diagnostics.iter().any(|d| {
            matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("call to uncontracted function `ext_uncontracted_ptr`")
            )
        }),
        "expected uncontracted-callee diagnostic, got {:?}",
        direct_fn.diagnostics
    );

    // Multi-hop cascade over an uncontracted leaf: mid_blocked cannot publish a
    // summary, so top_blocked must remain Unknown (never Safe).
    let multi_hop = "\
static void mid_blocked(struct w_box *p) {
    ext_uncontracted_ptr(p);
}
void top_blocked(struct w_box *p) {
    mid_blocked(p);
}
";
    let multi_result = analyze(multi_hop, "top_blocked");
    assert!(
        matches!(multi_result, UnrestrictedLegacyResult::Unknown { .. }),
        "multi-hop uncontracted cascade must fail closed to Unknown, got {multi_result:?}"
    );
    let top_fn = function_summary(&multi_result, "top_blocked");
    assert_eq!(top_fn.status, AnalysisStatus::Unknown);
    assert!(
        top_fn.diagnostics.iter().any(|d| {
            matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("call to uncontracted function `mid_blocked`")
            )
        }),
        "expected blocked-helper diagnostic on top_blocked, got {:?}",
        top_fn.diagnostics
    );
}

#[test]
fn external_inline_callee_publishes_no_summary_and_blocks_caller() {
    if !clang_available() {
        return;
    }

    // C99/C11 non-`static` `inline` definition (external linkage) must never
    // publish a derived summary, so its caller stays Unknown.
    let source = "\
inline void inline_touch(struct w_box *p) {
    c_touch(p);
}
void top_inline(struct w_box *p) {
    inline_touch(p);
}
";
    let result = analyze(source, "top_inline");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "caller of non-static inline callee must fail closed to Unknown, got {result:?}"
    );
    let top_fn = function_summary(&result, "top_inline");
    assert_eq!(top_fn.status, AnalysisStatus::Unknown);
    assert!(
        top_fn.diagnostics.iter().any(|d| {
            matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("call to uncontracted function `inline_touch`")
            )
        }),
        "expected uncontracted diagnostic for external inline callee, got {:?}",
        top_fn.diagnostics
    );
}

#[test]
fn validated_cascade_preserves_leak_detection() {
    if !clang_available() {
        return;
    }

    let source = "\
static void hop1(struct w_box *p) {
    c_touch(p);
}
static void hop2(struct w_box *p) {
    hop1(p);
}
void leaky_top(size_t n) {
    struct w_box *p = c_alloc(n);
    if (!p) {
        return;
    }
    hop2(p);
}
";
    let result = analyze(source, "leaky_top");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unsafe(_)),
        "leaked buffer after validated borrowed cascade must be Unsafe, got {result:?}"
    );
    let top_fn = function_summary(&result, "leaky_top");
    assert_eq!(top_fn.status, AnalysisStatus::Unsafe);
    assert!(
        top_fn
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got {:?}",
        top_fn.diagnostics
    );
}

#[test]
fn rule_12k_statement_and_return_attribution_preserves_unknown() {
    if !clang_available() {
        return;
    }

    // Statement form: indirect-access call to uncontracted callee is
    // re-attributed by rule 12k to `call to uncontracted function` while
    // remaining Unknown.
    let stmt_form = "\
void stmt_12k(struct w_box *b) {
    ext_uncontracted_int(b->flag);
}
";
    let stmt_result = analyze(stmt_form, "stmt_12k");
    assert!(
        matches!(stmt_result, UnrestrictedLegacyResult::Unknown { .. }),
        "rule 12k statement re-attribution must preserve Unknown, got {stmt_result:?}"
    );
    let stmt_fn = function_summary(&stmt_result, "stmt_12k");
    assert_eq!(stmt_fn.status, AnalysisStatus::Unknown);
    assert!(
        stmt_fn.diagnostics.iter().any(|d| {
            matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("call to uncontracted function `ext_uncontracted_int`")
            )
        }),
        "expected rule 12k uncontracted-callee attribution, got {:?}",
        stmt_fn.diagnostics
    );

    // Whole-call return form: `return ext_uncontracted_int(b->flag);`
    // is re-attributed by rule 12k while remaining Unknown.
    let ret_form = "\
int ret_12k(struct w_box *b) {
    return ext_uncontracted_int(b->flag);
}
";
    let ret_result = analyze(ret_form, "ret_12k");
    assert!(
        matches!(ret_result, UnrestrictedLegacyResult::Unknown { .. }),
        "rule 12k whole-call return re-attribution must preserve Unknown, got {ret_result:?}"
    );
    let ret_fn = function_summary(&ret_result, "ret_12k");
    assert_eq!(ret_fn.status, AnalysisStatus::Unknown);
    assert!(
        ret_fn.diagnostics.iter().any(|d| {
            matches!(
                &d.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("call to uncontracted function `ext_uncontracted_int`")
            )
        }),
        "expected rule 12k return uncontracted-callee attribution, got {:?}",
        ret_fn.diagnostics
    );

    // Positive contrast: the same indirect-access call targeting a contracted
    // Borrowed callee certifies Safe.
    let contracted_contrast = "\
void contracted_ok(struct w_box *b) {
    c_touch_int(b->flag);
}
";
    assert_safe(contracted_contrast, "contracted_ok");
}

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

//! Card **W45-REVIEW-HELD-CALL-SITE-COUNT**: the gateway's review-hold rewrite
//! (`review_hold::hold_call_sites`) counts every rewritten call site of a
//! pending-review callee per unit and publishes it on
//! `LegacyProgramSummary::review_held_call_sites` beside the recorded held-call
//! refusals.
//!
//! Because path analysis stops at its first refused statement, a second call to
//! the same pending callee later on that path records no refusal of its own.
//! Recording the exact per-unit rewrite count lets callers and `qcore-audit`'s
//! `pending_human_review` section publish both the recorded-refusal lower bound
//! (`held_call_sites`) and the exact rewritten call-site count
//! (`rewritten_call_sites`).
//!
//! LLP64-safe: synthetic C declarations use `__SIZE_TYPE__` (never plain `long`
//! at contract positions), `unsigned char *` for `ptr<mut, u8>`, and no
//! `typedef enum`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_legacy_c_translation_unit,
    analyze_unrestricted_c11, held_call,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const BARE_CONTRACTS: &str = "module contract;

extern fn k_open(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn k_touch(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_return_none();
};
";

// LLP64-safe prelude: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
const PRELUDE: &str = "unsigned char *k_open(__SIZE_TYPE__ n);\n\
                       void k_close(unsigned char *h, int n);\n\
                       void k_touch(unsigned char *h);\n";

fn load(text: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "k.qv".to_owned(),
        text.to_owned(),
    )]))
    .expect("fixture contract module loads")
}

fn close_clause_deferred() -> ResourceContracts {
    let text = BARE_CONTRACTS.replace(
        "ensures normal resource_released(h, nonnull);",
        "ensures normal resource_review_pending(resource_released(h, nonnull), \"frees h?\", \"owner\");",
    );
    load(&text)
}

fn close_contract_deferred() -> ResourceContracts {
    let text = BARE_CONTRACTS.replace(
        "    ensures normal resource_released(h, nonnull);",
        "    requires resource_review_pending(\"whole contract under review\", \"owner\");\n    \
         ensures normal resource_released(h, nonnull);",
    );
    load(&text)
}

fn both_deferred() -> ResourceContracts {
    let text = BARE_CONTRACTS
        .replace(
            "ensures normal resource_released(h, nonnull);",
            "ensures normal resource_review_pending(resource_released(h, nonnull), \"frees h?\", \"owner\");",
        )
        .replace(
            "ensures normal resource_borrowed(h);",
            "ensures normal resource_review_pending(resource_borrowed(h), \"borrows h?\", \"owner\");",
        );
    load(&text)
}

fn analyse(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(&format!("{PRELUDE}{body}"), entry, contracts)
        .expect("fixture analyzes")
}

fn recorded_held_refusals(summary: &LegacyProgramSummary, callee: &str) -> usize {
    summary
        .functions
        .values()
        .flat_map(|f| f.diagnostics.iter())
        .filter(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => held_call(description) == Some(callee),
            _ => false,
        })
        .count()
}

#[test]
fn positive_control_unmarked_contracts_record_zero_rewritten_sites_and_safe() {
    let contracts = load(BARE_CONTRACTS);
    let body = "void w(void) { unsigned char *h; h = k_open(8); if (!h) { return; } k_close(h, 0); }";
    let summary = analyse(body, "w", &contracts);
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(summary.review_held_call_sites.is_empty());
    assert_eq!(recorded_held_refusals(&summary, "k_close"), 0);
}

#[test]
fn repeated_call_on_same_path_pins_rewritten_count_above_recorded_refusals() {
    let contracts = close_clause_deferred();
    // `w` calls `k_close` twice on the same path (2 rewritten sites, 1 recorded
    // refusal because path analysis stops at the first refused statement);
    // `v` calls `k_close` once (1 rewritten site, 1 recorded refusal).
    // Total: 3 rewritten call sites, 2 recorded refusals (2 < 3).
    let body = "void w(void) { unsigned char *h; h = k_open(8); if (!h) { return; } \
                k_close(h, 0); k_close(h, 1); }\n\
                void v(void) { unsigned char *h; h = k_open(8); if (!h) { return; } \
                k_close(h, 0); }";
    let summary = analyse(body, "w", &contracts);
    assert_eq!(recorded_held_refusals(&summary, "k_close"), 2);
    assert_eq!(
        summary.review_held_call_sites.get("k_close").copied(),
        Some(3)
    );
    // Review-standing settlement raises `w` from `Pending` to `Unknown`
    // because accepting `k_close` as written leaves a double-release candidate,
    // while `v` stays `Pending` (never `Safe`, never `Unsafe`).
    assert_eq!(summary.functions["w"].status, AnalysisStatus::Unknown);
    assert_eq!(summary.functions["v"].status, AnalysisStatus::Pending);
}

#[test]
fn contract_level_and_clause_level_deferral_count_identically_including_parenthesised_calls() {
    let body = "void w(void) { unsigned char *h; h = k_open(8); if (!h) { return; } \
                k_close(h, 0); (k_close)(h, 1); }";
    let clause = analyse(body, "w", &close_clause_deferred());
    let whole = analyse(body, "w", &close_contract_deferred());
    assert_eq!(clause.review_held_call_sites, whole.review_held_call_sites);
    assert_eq!(clause.review_held_call_sites.get("k_close").copied(), Some(2));
    assert_eq!(recorded_held_refusals(&clause, "k_close"), 1);
    assert_eq!(recorded_held_refusals(&whole, "k_close"), 1);
}

#[test]
fn multiple_pending_callees_are_counted_independently_per_callee() {
    let contracts = both_deferred();
    // `w` calls `k_touch` twice then `k_close` twice on the same path:
    // path stops at the first `k_touch`, so only 1 refusal for `k_touch` and 0
    // for `k_close` are recorded, while the hold rewrite rewrites 2 + 2 sites.
    let body = "void w(void) { unsigned char *h; h = k_open(8); if (!h) { return; } \
                k_touch(h); k_touch(h); k_close(h, 0); k_close(h, 1); }";
    let summary = analyse(body, "w", &contracts);
    assert_eq!(summary.review_held_call_sites.get("k_touch").copied(), Some(2));
    assert_eq!(summary.review_held_call_sites.get("k_close").copied(), Some(2));
    assert_eq!(recorded_held_refusals(&summary, "k_touch"), 1);
    assert_eq!(recorded_held_refusals(&summary, "k_close"), 0);
    assert_ne!(summary.functions["w"].status, AnalysisStatus::Safe);
    assert_ne!(summary.functions["w"].status, AnalysisStatus::Unsafe);
}

#[test]
fn negative_control_declaration_only_and_escaped_reserved_prefix_are_not_counted() {
    let contracts = close_clause_deferred();
    // Prototype of `k_close` is in PRELUDE, and `w` calls a literal
    // `qcore_review_pending__k_close` (escaped by `reserved_spelling` before
    // `review_hold::hold_call_sites` runs): neither is a call site of `k_close`.
    let body = "void qcore_review_pending__k_close(unsigned char *h, int n);\n\
                void w(void) { unsigned char *h; h = k_open(8); if (!h) { return; } \
                qcore_review_pending__k_close(h, 0); }";
    let summary = analyse(body, "w", &contracts);
    assert!(
        summary.review_held_call_sites.is_empty(),
        "unexpected counts: {:?}",
        summary.review_held_call_sites
    );
    assert_eq!(recorded_held_refusals(&summary, "k_close"), 0);
    assert_eq!(summary.functions["w"].status, AnalysisStatus::Unknown);
}

#[test]
fn clang_unrestricted_route_preserves_rewritten_call_site_count_on_repeated_call() {
    if qcore_c_gateway::clang_command().is_err() {
        eprintln!("skipping Clang-dependent W45-REVIEW-HELD-CALL-SITE-COUNT test");
        return;
    }
    let contracts = close_clause_deferred();
    let source = format!(
        "{PRELUDE}\
         void w(void) {{ unsigned char *h; h = k_open(8); if (!h) {{ return; }} \
         k_close(h, 0); k_close(h, 1); }}\n\
         void v(void) {{ unsigned char *h; h = k_open(8); if (!h) {{ return; }} \
         k_close(h, 0); }}\n"
    );
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts,
    )
    .expect("Clang analysis succeeds");
    let UnrestrictedLegacyResult::Unknown {
        partial: Some(summary),
        ..
    } = result
    else {
        panic!("expected Unknown with partial summary, got {result:?}");
    };
    assert_eq!(recorded_held_refusals(&summary, "k_close"), 2);
    assert_eq!(
        summary.review_held_call_sites.get("k_close").copied(),
        Some(3)
    );
}

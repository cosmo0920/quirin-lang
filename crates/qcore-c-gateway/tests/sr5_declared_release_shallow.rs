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

//! Card **W45-SR5-DECLARED-RELEASE-DOES-NOT-CASCADE**: conformance suite for
//! rule 5k (`legacy_member_release.rs`, `member_effect`) distinguishing a
//! bodiless declared shallow release (governed by premise `P-B08-SHALLOW`)
//! from an in-unit destructor body (whose cascade is inspected and caught even
//! through conditional branches, aliases, helper calls, or an accompanying
//! shallow declaration).
//!
//! LLP64-safe: uses `int` and `void *` (never plain `long` or `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const BASE_CONTRACTS: &str = r#"module contract;
extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
extern fn ext_shallow_free(n: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(n, nullable);
    ensures normal resource_return_none();
};
"#;

const LOCAL_DESTROY_DECLARED_CONTRACT: &str = r#"module contract;
extern fn local_destroy(n: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(n, nullable);
    ensures normal resource_return_none();
};
"#;

const LOCAL_REC_DECLARED_CONTRACT: &str = r#"module contract;
extern fn local_rec(n: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(n, nullable);
    ensures normal resource_return_none();
};
"#;

fn load_contracts(extra: &[(&str, &str)]) -> ResourceContracts {
    let mut sources = BTreeMap::from([("base.qcore".to_owned(), BASE_CONTRACTS.to_owned())]);
    for (name, text) in extra {
        sources.insert((*name).to_owned(), (*text).to_owned());
    }
    load_resource_contract_sources(&sources).expect("fixture contracts load")
}

/// Analyse `source` and report `subject`'s row to the verdict lock.
fn analyse(source: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let summary =
        analyze_legacy_c_translation_unit(source, "subject", contracts).expect("fixture analyses");
    let declared: Vec<&str> = ["local_destroy", "local_rec"]
        .into_iter()
        .filter(|name| contracts.functions().contains_key(*name))
        .collect();
    let row = &summary.functions["subject"];
    verdict_lock::record_running_case(
        &format!("// added contracts: {declared:?}\n{source}"),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    summary
}

fn status(summary: &LegacyProgramSummary, function: &str) -> AnalysisStatus {
    summary.functions[function].status
}

fn descriptions(summary: &LegacyProgramSummary, function: &str) -> Vec<String> {
    summary.functions[function]
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn has_callee_double_release(summary: &LegacyProgramSummary, callee: &str, place: &str) -> bool {
    let texts = descriptions(summary, "subject");
    status(summary, "subject") == AnalysisStatus::Unsafe
        && texts.iter().any(|text| text.starts_with("DoubleRelease"))
        && texts.iter().any(|text| {
            text.starts_with(&format!("release of `{place}` before `{callee}("))
                && text.ends_with("(member-released-again-by-callee)")
        })
}

/// Bodiless declared `resource_released(n, nullable)` is governed by
/// `P-B08-SHALLOW` (releases `n`, not `n->buf`): `x_free(n->buf);
/// ext_shallow_free(n);` is `Safe`.
#[test]
fn bodiless_shallow_declared_release_is_safe_under_p_b08_shallow() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
void ext_shallow_free(struct node *n);
void subject(struct node *n) {
    x_free(n->buf);
    ext_shallow_free(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_eq!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined cascading destructor called after `x_free(n->buf);` is
/// caught as a double release (`Unsafe`, never `Safe`).
#[test]
fn local_cascading_destructor_is_caught_as_double_release() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_destroy(struct node *n) {
    x_free(n->buf);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_destroy(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(status(&summary, "subject"), AnalysisStatus::Safe);
    assert!(
        has_callee_double_release(&summary, "local_destroy", "n->buf"),
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Even when `local_destroy` is ALSO declared `resource_released(n, nullable)`
/// in contracts, its in-unit body is inspected and the double release is caught.
#[test]
fn declared_contract_does_not_hide_local_cascading_destructor() {
    let contracts = load_contracts(&[("local_destroy.qcore", LOCAL_DESTROY_DECLARED_CONTRACT)]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_destroy(struct node *n) {
    x_free(n->buf);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_destroy(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(status(&summary, "subject"), AnalysisStatus::Safe);
    assert!(
        has_callee_double_release(&summary, "local_destroy", "n->buf"),
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined conditional cascading destructor (`if (n->buf) x_free(n->buf);
/// x_free(n);`) called after `x_free(n->buf);` is caught and never `Safe`.
#[test]
fn local_conditional_cascading_destructor_is_caught() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_cond_destroy(struct node *n) {
    if (n->buf)
        x_free(n->buf);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_cond_destroy(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(status(&summary, "subject"), AnalysisStatus::Safe);
    assert!(
        has_callee_double_release(&summary, "local_cond_destroy", "n->buf"),
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined non-cascading shallow destructor (`void local_shallow(struct
/// node *n) { x_free(n); }`) called after `x_free(n->buf);` is `Safe`.
#[test]
fn local_non_cascading_shallow_destructor_is_safe() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_shallow(struct node *n) {
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_shallow(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_eq!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined destructor that releases only a disjoint member (`n->side`)
/// stays `Safe` after `x_free(n->buf);`.
#[test]
fn local_destructor_of_disjoint_member_is_safe() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_side_destroy(struct node *n) {
    if (n->side)
        x_free(n->side);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_side_destroy(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_eq!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined cascading destructor via an in-unit helper call is caught
/// and never `Safe`.
#[test]
fn local_cascading_destructor_through_helper_call_is_caught() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void helper_free_buf(struct node *n) {
    x_free(n->buf);
}
static void local_via_helper(struct node *n) {
    helper_free_buf(n);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_via_helper(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined cascading destructor that aliases `n->buf` through a local
/// pointer is withheld (`Unknown`, never `Safe`).
#[test]
fn local_cascading_destructor_through_member_alias_is_refused() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_alias_member(struct node *n) {
    void *b = n->buf;
    x_free(b);
    x_free(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_alias_member(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Locally defined cascading destructor that aliases the base formal `n` is
/// uncharacterised (`Unknown`) and withheld (never `Safe`).
#[test]
fn local_cascading_destructor_through_base_alias_is_refused() {
    let contracts = load_contracts(&[]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_alias_base(struct node *n) {
    struct node *m = n;
    x_free(m->buf);
    x_free(m);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_alias_base(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_ne!(
        status(&summary, "subject"),
        AnalysisStatus::Safe,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// A recursive local destructor cycle is uncharacterised (`Unknown`) and
/// withheld even if declared `resource_released(n, nullable)`.
#[test]
fn recursive_local_destructor_is_refused_fail_closed() {
    let contracts = load_contracts(&[("local_rec.qcore", LOCAL_REC_DECLARED_CONTRACT)]);
    let source = r#"
struct inner { int n; };
struct node { struct inner *buf; struct inner *side; };
void x_free(void *p);
static void local_rec(struct node *n) {
    local_rec(n);
}
void subject(struct node *n) {
    x_free(n->buf);
    local_rec(n);
}
"#;
    let summary = analyse(source, &contracts);
    assert_eq!(
        status(&summary, "subject"),
        AnalysisStatus::Unknown,
        "{:?}",
        descriptions(&summary, "subject")
    );
}

/// Every case above, replayed and pinned by
/// `locks/sr5_declared_release_shallow.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "sr5_declared_release_shallow",
        "subject",
        "sr5_declared_release_shallow",
        &verdict_lock::canonical_contracts_sha256(&[
            ("base.qcore", BASE_CONTRACTS),
            ("local_destroy.qcore", LOCAL_DESTROY_DECLARED_CONTRACT),
            ("local_rec.qcore", LOCAL_REC_DECLARED_CONTRACT),
        ]),
        &[
            (
                "bodiless_shallow_declared_release_is_safe_under_p_b08_shallow",
                bodiless_shallow_declared_release_is_safe_under_p_b08_shallow as fn(),
            ),
            (
                "local_cascading_destructor_is_caught_as_double_release",
                local_cascading_destructor_is_caught_as_double_release as fn(),
            ),
            (
                "declared_contract_does_not_hide_local_cascading_destructor",
                declared_contract_does_not_hide_local_cascading_destructor as fn(),
            ),
            (
                "local_conditional_cascading_destructor_is_caught",
                local_conditional_cascading_destructor_is_caught as fn(),
            ),
            (
                "local_non_cascading_shallow_destructor_is_safe",
                local_non_cascading_shallow_destructor_is_safe as fn(),
            ),
            (
                "local_destructor_of_disjoint_member_is_safe",
                local_destructor_of_disjoint_member_is_safe as fn(),
            ),
            (
                "local_cascading_destructor_through_helper_call_is_caught",
                local_cascading_destructor_through_helper_call_is_caught as fn(),
            ),
            (
                "local_cascading_destructor_through_member_alias_is_refused",
                local_cascading_destructor_through_member_alias_is_refused as fn(),
            ),
            (
                "local_cascading_destructor_through_base_alias_is_refused",
                local_cascading_destructor_through_base_alias_is_refused as fn(),
            ),
            (
                "recursive_local_destructor_is_refused_fail_closed",
                recursive_local_destructor_is_refused_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/sr5_declared_release_shallow.verdicts.lock"
    ));
}

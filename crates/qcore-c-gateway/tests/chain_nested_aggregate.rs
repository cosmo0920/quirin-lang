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

//! Card W44-CHAIN-NESTED-AGGREGATE — `.` steps through embedded `struct`
//! sub-objects in lexical member chains (`a->b.c`, `s.a.b`, `a->b.c->d`,
//! `if (a->b.c > 0)`), preserving pointer-dereference obligations before and
//! after the `.` step and keeping unions, incomplete/ambiguous structs, and
//! `volatile` members fail-closed.
//!
//! Fixtures use `int` and `long long` only (no plain `long`/`unsigned long`)
//! for LLP64 Windows compatibility.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn na_make(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn na_drop(b: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(b, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
struct na_leaf { int val; long long total; }; \
typedef struct na_leaf na_leaf_t; \
typedef struct na_mid_s { na_leaf_t leaf; struct na_leaf *leaf_ptr; int count; } na_mid_t; \
struct na_box { na_mid_t mid; int flag; }; \
struct na_box *na_make(int n); \
void na_drop(struct na_box *b);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_nested_aggregate.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent chain-nested-aggregate test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn outcome(extra_decls: &str, body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{extra_decls}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

#[test]
fn nested_aggregate_chain_shapes_certify() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "a->b.c store",
            "void w(struct na_box *a) { a->mid.count = 1; }",
        ),
        (
            "a->b.c.d store",
            "void w(struct na_box *a) { a->mid.leaf.val = 2; }",
        ),
        (
            "s.a.b store",
            "void w(struct na_box s) { s.mid.count = 1; }",
        ),
        (
            "s.a.b.c store",
            "void w(struct na_box s) { s.mid.leaf.val = 3; }",
        ),
        (
            "a->b.c->d store",
            "void w(struct na_box *a) { a->mid.leaf_ptr->val = 4; }",
        ),
        (
            "if (a->b.c > 0)",
            "int w(struct na_box *a) { if (a->mid.count > 0) { return 1; } return 0; }",
        ),
        (
            "tracked live root through a->b.c",
            "void w(int n) { struct na_box *a = na_make(n); if (!a) { return; } \
             a->mid.count = 1; if (a->mid.leaf.val > 0) { a->flag = 1; } na_drop(a); }",
        ),
    ] {
        let (status, keys) = outcome("", body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "{label}: unexpected outcome"
        );
    }
}

#[test]
fn nested_aggregate_released_root_accuses_uaf_and_fail_closed_controls() {
    if !clang_available() {
        return;
    }

    // Tracked root released before `a->mid.count = 1` must accuse use-after-release.
    let (status, keys) = outcome(
        "",
        "void w(int n) { struct na_box *a = na_make(n); if (!a) { return; } \
         na_drop(a); a->mid.count = 1; }",
    );
    assert_eq!(status, "Unsafe");
    assert!(
        keys.iter().any(|k| k == "use_after_release"),
        "expected use_after_release in {keys:?}"
    );

    // Tracked root with unlinked pointer after `.` (`a->mid.leaf_ptr->val = 1`)
    // must fail closed (`Unknown`).
    let (status, keys) = outcome(
        "",
        "void w(int n) { struct na_box *a = na_make(n); if (!a) { return; } \
         a->mid.leaf_ptr->val = 1; na_drop(a); }",
    );
    assert_eq!(
        status, "Unknown",
        "unlinked pointer after dot must refuse: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "unknown_alias:a->mid.leaf_ptr"),
        "expected unknown_alias:a->mid.leaf_ptr in {keys:?}"
    );

    // Volatile embedded struct member must fail closed (`Unknown`).
    let (status, keys) = outcome(
        "struct na_vol { volatile struct na_leaf leaf; };",
        "void w(struct na_vol *v) { v->leaf.val = 1; }",
    );
    assert_eq!(
        status, "Unknown",
        "volatile embedded struct must refuse: {keys:?}"
    );

    // Pointer store into an embedded union arm must fail closed (`Unknown`).
    let (status, keys) = outcome(
        "union na_u { int x; void *p; }; struct na_with_u { union na_u u; };",
        "void w(struct na_with_u *a, void *q) { a->u.p = q; }",
    );
    assert_eq!(
        status, "Unknown",
        "pointer store into embedded union arm must refuse: {keys:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_nested_aggregate.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_nested_aggregate",
        "w",
        "chain_nested_aggregate",
        &verdict_lock::canonical_contracts_sha256(&[("chain_nested_aggregate.qcore", CONTRACTS)]),
        &[
            (
                "nested_aggregate_chain_shapes_certify",
                nested_aggregate_chain_shapes_certify as fn(),
            ),
            (
                "nested_aggregate_released_root_accuses_uaf_and_fail_closed_controls",
                nested_aggregate_released_root_accuses_uaf_and_fail_closed_controls as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_nested_aggregate.verdicts.lock"));
}

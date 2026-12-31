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

//! Card W44-CHAIN-SUBSCRIPT — pure scalar-only `[index]` subscripts in lexical
//! member chains (`a[i].f`, `a[0].f = 1`, `a->b[i]`, `a->b[i].c`, `a->b[i]->c`,
//! `if (a->b[i].c > 0)`), preserving base/link dereference obligations (no
//! bounds claim) while staying fail-closed on non-scalar/mutating/call indices,
//! unions, incomplete/ambiguous structs, `volatile`, and released/unlinked
//! bases.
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
extern fn cs_make(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn cs_drop(b: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(b, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn cs_make_elem(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn cs_drop_elem(e: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(e, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
struct cs_elem { int f; long long total; }; \
typedef struct cs_elem cs_elem_t; \
struct cs_box { \
    cs_elem_t items[4]; \
    struct cs_elem *ptr; \
    struct cs_elem *ptrs[4]; \
    int nums[4]; \
    int flag; \
}; \
struct cs_box *cs_make(int n); \
void cs_drop(struct cs_box *b); \
struct cs_elem *cs_make_elem(int n); \
void cs_drop_elem(struct cs_elem *e); \
int cs_idx(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain_subscript.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent chain-subscript test: {reason}");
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
fn subscript_chain_shapes_certify() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "a[i].f store on pointer root",
            "void w(struct cs_elem *a, int i) { a[i].f = 1; }",
        ),
        (
            "a[0].f = 1 on typedef pointer root",
            "void w(cs_elem_t *a) { a[0].f = 1; }",
        ),
        (
            "a[i].f store on formal array root",
            "void w(struct cs_elem a[4], int i) { a[i].f = 1; }",
        ),
        (
            "a[0].f = 1 on local array root",
            "void w(void) { struct cs_elem a[4]; a[0].f = 1; }",
        ),
        (
            "a->b[i].c on embedded struct array",
            "void w(struct cs_box *a, int i) { a->items[i].f = 2; }",
        ),
        (
            "a->b[i].c on pointer member",
            "void w(struct cs_box *a, int i) { a->ptr[i].f = 3; }",
        ),
        (
            "a->b[i]->c on pointer-array member",
            "void w(struct cs_box *a, int i) { a->ptrs[i]->f = 4; }",
        ),
        (
            "a->b[i] on scalar array member",
            "void w(struct cs_box *a, int i) { a->nums[i] = 5; }",
        ),
        (
            "if (a->b[i].c > 0)",
            "int w(struct cs_box *a, int i) { if (a->items[i].f > 0) { return 1; } return 0; }",
        ),
        (
            "if (a[i].f > 0)",
            "int w(struct cs_elem *a, int i) { if (a[i].f > 0) { return 1; } return 0; }",
        ),
        (
            "tracked live root through a[0].flag and a->items[i].f and a->nums[i]",
            "void w(int n, int i) { struct cs_box *a = cs_make(n); if (!a) { return; } \
             a[0].flag = 1; a->items[i].f = 2; a->nums[i] = 3; \
             if (a->items[i].f > 0) { a->flag = 2; } cs_drop(a); }",
        ),
        (
            "tracked live root with linked live child a->ptr[0].f",
            "void w(int n) { struct cs_elem *e = cs_make_elem(n); if (!e) { return; } \
             struct cs_box *a = cs_make(n); if (!a) { cs_drop_elem(e); return; } \
             a->ptr = e; a->ptr[0].f = 7; \
             cs_drop_elem(e); a->ptr = 0; cs_drop(a); }",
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
fn subscript_released_root_accuses_uaf_and_fail_closed_controls() {
    if !clang_available() {
        return;
    }

    // Released root before `a[0].flag = 1` must accuse use-after-release.
    let (status, keys) = outcome(
        "",
        "void w(int n) { struct cs_box *a = cs_make(n); if (!a) { return; } \
         cs_drop(a); a[0].flag = 1; }",
    );
    assert_eq!(status, "Unsafe");
    assert!(
        keys.iter().any(|k| k == "use_after_release"),
        "expected use_after_release in {keys:?}"
    );

    // Released root before `a->items[i].f = 1` must accuse use-after-release.
    let (status, keys) = outcome(
        "",
        "void w(int n, int i) { struct cs_box *a = cs_make(n); if (!a) { return; } \
         cs_drop(a); a->items[i].f = 1; }",
    );
    assert_eq!(status, "Unsafe");
    assert!(
        keys.iter().any(|k| k == "use_after_release"),
        "expected use_after_release in {keys:?}"
    );

    // Tracked root with unlinked pointer member `a->ptr[0].f = 1` must fail closed.
    let (status, keys) = outcome(
        "",
        "void w(int n) { struct cs_box *a = cs_make(n); if (!a) { return; } \
         a->ptr[0].f = 1; cs_drop(a); }",
    );
    assert_eq!(
        status, "Unknown",
        "unlinked pointer member before subscript must refuse: {keys:?}"
    );

    // Tracked root with released child `a->ptr[0].f = 1` must fail closed.
    let (status, keys) = outcome(
        "",
        "void w(int n) { struct cs_elem *e = cs_make_elem(n); if (!e) { return; } \
         struct cs_box *a = cs_make(n); if (!a) { cs_drop_elem(e); return; } \
         a->ptr = e; cs_drop_elem(e); a->ptr[0].f = 1; cs_drop(a); }",
    );
    assert_eq!(
        status, "Unknown",
        "released child before subscript must refuse: {keys:?}"
    );

    // Mutating index `a[i++].f = 1` must fail closed.
    let (status, keys) = outcome("", "void w(struct cs_elem *a, int i) { a[i++].f = 1; }");
    assert_eq!(
        status, "Unknown",
        "mutating index a[i++].f must refuse: {keys:?}"
    );

    // Call index `a[cs_idx()].f = 1` must fail closed.
    let (status, keys) = outcome("", "void w(struct cs_elem *a) { a[cs_idx()].f = 1; }");
    assert_eq!(
        status, "Unknown",
        "call index a[cs_idx()].f must refuse: {keys:?}"
    );

    // Pointer store into a union array arm must fail closed (`Unknown`).
    let (status, keys) = outcome(
        "union cs_u { int x; void *p; }; struct cs_with_u { union cs_u u[2]; };",
        "void w(struct cs_with_u *a, int i, void *q) { a->u[i].p = q; }",
    );
    assert_eq!(
        status, "Unknown",
        "pointer store into union array arm must refuse: {keys:?}"
    );

    // Volatile struct array member must fail closed.
    let (status, keys) = outcome(
        "struct cs_vol { volatile struct cs_elem items[2]; };",
        "void w(struct cs_vol *a, int i) { a->items[i].f = 1; }",
    );
    assert_eq!(
        status, "Unknown",
        "volatile struct array member must refuse: {keys:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/chain_subscript.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "chain_subscript",
        "w",
        "chain_subscript",
        &verdict_lock::canonical_contracts_sha256(&[("chain_subscript.qcore", CONTRACTS)]),
        &[
            (
                "subscript_chain_shapes_certify",
                subscript_chain_shapes_certify as fn(),
            ),
            (
                "subscript_released_root_accuses_uaf_and_fail_closed_controls",
                subscript_released_root_accuses_uaf_and_fail_closed_controls as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/chain_subscript.verdicts.lock"));
}

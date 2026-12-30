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

//! Card **CB-3** (gateway rule 74aa): a body that stores a pointer it never
//! binds into a member of an aggregate it tracks publishes no derived
//! summary.
//!
//! At the base `31a4bc13c`, `adopt` below (Fluent Bit's `object_from_variant`
//! shape, `plugins/processor_fts/fts_logs.c`) published `Borrowed(v)` with an
//! `Owned(nullable)` result, so `copy_object`'s shape (`adopt_01`) was a
//! provisional leak of the value the returned object owns, and a caller that
//! released the value after a successful call and then destroyed the object
//! (`adopt_02`) was `Safe`. Every caller now sees an uncontracted callee.
//!
//! The fixtures use the generic `um_*` surface of
//! `fixtures/contracts/untracked_member_store.qv`; `Safe` here is `Safe` over
//! those synthetic trusted test assumptions.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = include_str!("fixtures/contracts/untracked_member_store.qv");

const DECLARATIONS: &str = "\
struct um_value { int type; };
struct um_object { int type; struct um_value *value; void *data; };
struct um_value *um_copy(struct um_value *value, int depth);
struct um_object *um_object_create(void);
void um_value_destroy(struct um_value *value);
void um_object_destroy(struct um_object *object);
";

/// `object_from_variant`'s shape: the formal is stored into a member of the
/// body's own result.
const ADOPT: &str = "\
static struct um_object *adopt(struct um_value *v)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->type = 3;
    obj->value = v;
    return obj;
}
";

/// The same store into a `void *` member (card ALIAS-AGGREGATE's class).
const ADOPT_OPAQUE: &str = "\
static struct um_object *adopt_opaque(struct um_value *v)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->data = v;
    return obj;
}
";

/// Controls: a scalar member store, and the null constant into the member.
const SCALAR: &str = "\
static struct um_object *scalar(int t)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->type = t;
    return obj;
}
";

const CLEARED: &str = "\
static struct um_object *cleared(void)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->value = 0;
    return obj;
}
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "untracked_member_store.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent untracked-member-store test: {reason}");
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w` and its sorted de-duplicated diagnostic keys.
fn outcome(source: &str) -> (&'static str, Vec<String>) {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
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
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

/// `(id, helper, body of w)`.
const CASES: &[(&str, &str, &str)] = &[
    (
        "helper_01_adopting_body_row_unchanged",
        "",
        "struct um_object *w(struct um_value *v) { struct um_object *obj; \
         obj = um_object_create(); if (!obj) { return 0; } obj->type = 3; \
         obj->value = v; return obj; }",
    ),
    (
        "adopt_01_caller_hands_an_owned_value",
        ADOPT,
        "static struct um_object *w(struct um_object *source)\n{\n    struct um_value *v;\n\
         \x20   struct um_object *obj;\n    v = um_copy(source->value, 0);\n    if (!v) {\n\
         \x20       return 0;\n    }\n    obj = adopt(v);\n    if (!obj) {\n\
         \x20       um_value_destroy(v);\n    }\n    return obj;\n}",
    ),
    (
        "adopt_02_caller_releases_the_value_after_adoption",
        ADOPT,
        "void w(struct um_value *s) { struct um_value *v; struct um_object *o; \
         v = um_copy(s, 0); if (!v) { return; } o = adopt(v); \
         if (!o) { um_value_destroy(v); return; } um_value_destroy(v); \
         um_object_destroy(o); }",
    ),
    (
        "adopt_03_caller_forwards_a_borrowed_formal",
        ADOPT,
        "struct um_object *w(struct um_value *v) { return adopt(v); }",
    ),
    (
        "adopt_04_opaque_member",
        ADOPT_OPAQUE,
        "struct um_object *w(struct um_object *source) { struct um_value *v; \
         struct um_object *obj; v = um_copy(source->value, 0); if (!v) { return 0; } \
         obj = adopt_opaque(v); if (!obj) { um_value_destroy(v); } return obj; }",
    ),
    (
        "adopt_05_external_caller_hands_an_owned_value",
        ADOPT,
        "struct um_object *w(struct um_object *source) { struct um_value *v; \
         struct um_object *obj; v = um_copy(source->value, 0); if (!v) { return 0; } \
         obj = adopt(v); if (!obj) { um_value_destroy(v); } return obj; }",
    ),
    (
        "control_01_inline_linked_store",
        "",
        "struct um_object *w(struct um_object *source) { struct um_value *v; \
         struct um_object *obj; v = um_copy(source->value, 0); if (!v) { return 0; } \
         obj = um_object_create(); if (!obj) { um_value_destroy(v); return 0; } \
         obj->type = 3; obj->value = v; return obj; }",
    ),
    (
        "control_02_scalar_member_helper",
        SCALAR,
        "void w(void) { struct um_object *o; o = scalar(1); um_object_destroy(o); }",
    ),
    (
        "control_03_null_member_helper",
        CLEARED,
        "void w(void) { struct um_object *o; o = cleared(); um_object_destroy(o); }",
    ),
    (
        "control_04_unrelated_leak_stays_unsafe",
        ADOPT,
        "int w(struct um_value *s) { struct um_value *v; v = um_copy(s, 0); \
         if (!v) { return -1; } return 0; }",
    ),
    (
        "control_05_leak_on_a_path_before_the_call",
        ADOPT,
        "struct um_object *w(struct um_value *s, int flag) { struct um_value *v; \
         struct um_object *obj; v = um_copy(s, 0); if (!v) { return 0; } \
         if (flag) { return 0; } obj = adopt(v); if (!obj) { um_value_destroy(v); } \
         return obj; }",
    ),
    // Re-pinned by da68f6e89 (rule 124, P-B08-SHALLOW amended for a plain
    // non-raw destructor): `um_object_destroy` states nothing about `value`,
    // so the live linked value is withdrawn (`Unknown`), no longer a leak.
    (
        "control_06_inline_owner_destroyed_keeps_the_shallow_release",
        "",
        "void w(struct um_value *s) { struct um_value *v; struct um_object *obj; \
         v = um_copy(s, 0); if (!v) { return; } obj = um_object_create(); \
         if (!obj) { um_value_destroy(v); return; } obj->value = v; \
         um_object_destroy(obj); }",
    ),
];

fn source(helper: &str, body: &str) -> String {
    format!("{DECLARATIONS}\n{helper}\n{body}\n")
}

#[test]
fn rule_74aa_pins() {
    if !clang_available() {
        return;
    }
    let expected: &[(&str, &str, &[&str])] = &[
        ("helper_01_adopting_body_row_unchanged", "Safe", &[]),
        (
            "adopt_01_caller_hands_an_owned_value",
            "Unknown",
            &["unsupported:possibly-null resource `obj` returned under a non-null result mode"],
        ),
        (
            "adopt_02_caller_releases_the_value_after_adoption",
            "Unknown",
            &[
                "unsupported:release of `o` through `um_object_destroy` with linked fields; sub-field custody is unmodeled",
            ],
        ),
        (
            "adopt_03_caller_forwards_a_borrowed_formal",
            "Unknown",
            &["unsupported:call to uncontracted function `adopt`"],
        ),
        (
            "adopt_05_external_caller_hands_an_owned_value",
            "Unknown",
            &["unsupported:possibly-null resource `obj` returned under a non-null result mode"],
        ),
        (
            "adopt_04_opaque_member",
            "Unknown",
            &["unsupported:possibly-null resource `obj` returned under a non-null result mode"],
        ),
        ("control_01_inline_linked_store", "Safe", &[]),
        ("control_02_scalar_member_helper", "Safe", &[]),
        ("control_03_null_member_helper", "Safe", &[]),
        (
            "control_04_unrelated_leak_stays_unsafe",
            "Unsafe",
            &["leak"],
        ),
    ];
    let mut failures = Vec::new();
    for &(id, status, keys) in expected {
        let &(_, helper, body) = CASES
            .iter()
            .find(|case| case.0 == id)
            .expect("a pinned case");
        let (measured, measured_keys) = outcome(&source(helper, body));
        let measured_keys = measured_keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, measured_keys.as_slice()) != (status, keys) {
            failures.push(format!(
                "{id}: measured {measured} {measured_keys:?}, expected {status} {keys:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("untracked_member_store.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("untracked_member_store");
    for &(id, helper, body) in CASES {
        let full_source = source(helper, body);
        let (verdict, diagnostics) = outcome(&full_source);
        session.record(
            id,
            "w",
            "untracked_member_store",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/untracked_member_store.verdicts.lock"));
}

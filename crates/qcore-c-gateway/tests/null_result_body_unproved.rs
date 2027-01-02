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

//! Card `NULL-RESULT-BODY-UNPROVED`:
//! fail-closed conformance controls for `returns_non_null` body inference vs.
//! declared non-null result assumptions (gateway rule 14u).
//!
//! Negative fail-closed controls:
//! 1. A local helper returning `&static` on one branch and `0` (`NULL`) on
//!    another has `returns_non_null == false`, `returns_null_on_a_path == true`,
//!    and an unguarded caller dereference stays non-`Safe`.
//! 2. A local helper returning an unproved formal pointer (the
//!    `rd_kafka_topic_keep` shape) has `returns_non_null == false`,
//!    `returns_null_on_a_path == false`, and an unguarded caller dereference
//!    stays non-`Safe`.
//! 3. A local helper returning an uncontracted external pointer has
//!    `returns_non_null == false`, `returns_null_on_a_path == false`, and an
//!    unguarded caller dereference stays non-`Safe`.
//! 4. A declared `ensures normal nonnull_result();` on a helper whose body
//!    returns an unproved formal does not fabricate body validation
//!    (`returns_non_null == false`, `returns_null_on_a_path == false`), keeping
//!    the declaration a `declared-assumption` while recording the caller's
//!    `result:` dependency.
//!
//! Positive controls:
//! 5. A local helper returning `&static` on all exits infers
//!    `returns_non_null == true` and an unguarded caller dereference certifies
//!    `Safe`.
//! 6. A local helper returning a non-null allocator (`nd_xalloc`) on all exits
//!    infers `returns_non_null == true` and an unguarded caller dereference
//!    certifies `Safe`.
//! 7. A caller with explicit `if (!p)` guards certifies `Safe` even when the
//!    called helpers have `returns_non_null == false`.
//!
//! Lean parity: `QCore.NullResultBodyUnproved`
//! (`proof/AuditNullResultBodyUnproved.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{DefinitionSummary, NullFunctionRow, NullUnitReport};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

/// Runs the null consumer, and reports each analysed function to the lock replay.
fn analyze_null_c11(
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
) -> Result<qcore_c_gateway::null_deref::NullUnitReport, String> {
    let report = qcore_c_gateway::null_deref::analyze_null_c11(unit, functions, resource, bounds)?;
    for row in &report.functions {
        verdict_lock::record_running_case(
            &format!(
                "// function: {}\n// contracts: {resource:?} {bounds:?}\n{}",
                row.function, unit.source
            ),
            row.verdict,
            row.checks
                .iter()
                .map(|check| check.outcome.to_string())
                .collect(),
        );
    }
    Ok(report)
}

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
struct S { int val; };
void *nd_xalloc(__SIZE_TYPE__ n);
void opaque_touch(struct S *s);
struct S *ext_lookup(int k);
";

const RESOURCE_QV: &str = "module contract;
extern fn nd_xalloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};
";

const DECLARED_RESULT_QV: &str = "module contract;
extern fn keep_declared(s: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result();
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "null_result_body_unproved_resource.qv".to_owned(),
        RESOURCE_QV.to_owned(),
    )]))
    .expect("the fixture resource contracts load")
}

fn bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "null_result_body_unproved_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("the fixture bounds contracts load"),
        None => BoundsContracts::default(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn analyze(source: &str, functions: &[&str], clauses: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let names = functions
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(&unit, &names, &resource(), &bounds(clauses))
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn row_of<'a>(report: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    report
        .functions
        .iter()
        .find(|row| row.function == name)
        .unwrap_or_else(|| panic!("missing row for `{name}`"))
}

fn export_of<'a>(report: &'a NullUnitReport, name: &str) -> &'a DefinitionSummary {
    report
        .definitions
        .iter()
        .find(|def| def.function == name)
        .unwrap_or_else(|| panic!("missing definition export for `{name}`"))
}

#[test]
fn helper_returning_null_on_one_branch_never_infers_non_null_and_keeps_caller_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *maybe_get(int flag) {
    static struct S inst = { 1 };
    if (flag) {
        return &inst;
    }
    return 0;
}
int subject(int flag) {
    struct S *p = maybe_get(flag);
    return p->val;
}";
    let report = analyze(source, &["maybe_get", "subject"], None);
    let helper = row_of(&report, "maybe_get");
    let export = export_of(&report, "maybe_get");
    let caller = row_of(&report, "subject");

    assert!(!helper.returns_non_null, "{helper:#?}");
    assert!(!export.returns_non_null, "{export:#?}");
    assert!(export.returns_null_on_a_path, "{export:#?}");
    assert_ne!(caller.verdict, "Safe", "{caller:#?}");
    assert_eq!(caller.verdict, "Unknown", "{caller:#?}");
}

#[test]
fn helper_returning_unproved_formal_never_infers_non_null_and_keeps_caller_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *keep_unproved(struct S *s) {
    opaque_touch(s);
    return s;
}
int subject(struct S *s) {
    struct S *p = keep_unproved(s);
    return p->val;
}";
    let report = analyze(source, &["keep_unproved", "subject"], None);
    let helper = row_of(&report, "keep_unproved");
    let export = export_of(&report, "keep_unproved");
    let caller = row_of(&report, "subject");

    assert!(!helper.returns_non_null, "{helper:#?}");
    assert!(!export.returns_non_null, "{export:#?}");
    assert!(!export.returns_null_on_a_path, "{export:#?}");
    assert_ne!(caller.verdict, "Safe", "{caller:#?}");
    assert_eq!(caller.verdict, "Unknown", "{caller:#?}");
}

#[test]
fn helper_returning_external_pointer_never_infers_non_null_and_keeps_caller_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *wrap_external(int k) {
    return ext_lookup(k);
}
int subject(int k) {
    struct S *p = wrap_external(k);
    return p->val;
}";
    let report = analyze(source, &["wrap_external", "subject"], None);
    let helper = row_of(&report, "wrap_external");
    let export = export_of(&report, "wrap_external");
    let caller = row_of(&report, "subject");

    assert!(!helper.returns_non_null, "{helper:#?}");
    assert!(!export.returns_non_null, "{export:#?}");
    assert!(!export.returns_null_on_a_path, "{export:#?}");
    assert_ne!(caller.verdict, "Safe", "{caller:#?}");
    assert_eq!(caller.verdict, "Unknown", "{caller:#?}");
}

#[test]
fn declared_nonnull_result_does_not_fabricate_body_validation_for_unproved_formal() {
    if !clang_available() {
        return;
    }
    let source = "\
struct S *keep_declared(struct S *s) {
    opaque_touch(s);
    return s;
}
int subject(struct S *s) {
    struct S *p = keep_declared(s);
    return p->val;
}";
    let report = analyze(
        source,
        &["keep_declared", "subject"],
        Some(DECLARED_RESULT_QV),
    );
    let helper = row_of(&report, "keep_declared");
    let export = export_of(&report, "keep_declared");
    let caller = row_of(&report, "subject");

    // The body walk still does not prove the return non-null; the declaration
    // remains a declared assumption rather than a body-validated summary.
    assert!(!helper.returns_non_null, "{helper:#?}");
    assert!(!export.returns_non_null, "{export:#?}");
    assert!(!export.returns_null_on_a_path, "{export:#?}");
    assert!(
        caller
            .contract_dependencies
            .iter()
            .any(|dep| dep == "result:keep_declared"),
        "{caller:#?}"
    );
}

#[test]
fn helper_returning_address_on_all_exits_infers_non_null_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *always_addr(int flag) {
    static struct S a = { 1 };
    static struct S b = { 2 };
    if (flag) {
        return &a;
    }
    return &b;
}
int subject(int flag) {
    struct S *p = always_addr(flag);
    return p->val;
}";
    let report = analyze(source, &["always_addr", "subject"], None);
    let helper = row_of(&report, "always_addr");
    let export = export_of(&report, "always_addr");
    let caller = row_of(&report, "subject");

    assert!(helper.returns_non_null, "{helper:#?}");
    assert!(export.returns_non_null, "{export:#?}");
    assert!(!export.returns_null_on_a_path, "{export:#?}");
    assert_eq!(caller.verdict, "Safe", "{caller:#?}");
}

#[test]
fn helper_returning_nonnull_allocator_on_all_exits_infers_non_null_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *always_alloc(void) {
    return (struct S *)nd_xalloc(sizeof(struct S));
}
int subject(void) {
    struct S *p = always_alloc();
    return p->val;
}";
    let report = analyze(source, &["always_alloc", "subject"], None);
    let helper = row_of(&report, "always_alloc");
    let export = export_of(&report, "always_alloc");
    let caller = row_of(&report, "subject");

    assert!(helper.returns_non_null, "{helper:#?}");
    assert!(export.returns_non_null, "{export:#?}");
    assert!(!export.returns_null_on_a_path, "{export:#?}");
    assert_eq!(caller.verdict, "Safe", "{caller:#?}");
}

#[test]
fn caller_with_explicit_null_guard_certifies_safe_even_when_helper_is_unproved() {
    if !clang_available() {
        return;
    }
    let source = "\
static struct S *maybe_get(int flag) {
    static struct S inst = { 1 };
    if (flag) {
        return &inst;
    }
    return 0;
}
static struct S *keep_unproved(struct S *s) {
    opaque_touch(s);
    return s;
}
int subject(int flag, struct S *s) {
    struct S *p = maybe_get(flag);
    if (!p) {
        return 0;
    }
    struct S *q = keep_unproved(s);
    if (!q) {
        return p->val;
    }
    return p->val + q->val;
}";
    let report = analyze(source, &["maybe_get", "keep_unproved", "subject"], None);
    let maybe_helper = row_of(&report, "maybe_get");
    let keep_helper = row_of(&report, "keep_unproved");
    let caller = row_of(&report, "subject");

    assert!(!maybe_helper.returns_non_null, "{maybe_helper:#?}");
    assert!(!keep_helper.returns_non_null, "{keep_helper:#?}");
    assert_eq!(caller.verdict, "Safe", "{caller:#?}");
}

/// Every case above, replayed and pinned by
/// `locks/null_result_body_unproved.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_result_body_unproved",
        "per-case",
        "null_result_body_unproved",
        &verdict_lock::canonical_contracts_sha256(&[(
            "null_result_body_unproved_resource.qv",
            RESOURCE_QV,
        )]),
        &[
            (
                "helper_returning_null_on_one_branch_never_infers_non_null_and_keeps_caller_non_safe",
                helper_returning_null_on_one_branch_never_infers_non_null_and_keeps_caller_non_safe
                    as fn(),
            ),
            (
                "helper_returning_unproved_formal_never_infers_non_null_and_keeps_caller_non_safe",
                helper_returning_unproved_formal_never_infers_non_null_and_keeps_caller_non_safe
                    as fn(),
            ),
            (
                "helper_returning_external_pointer_never_infers_non_null_and_keeps_caller_non_safe",
                helper_returning_external_pointer_never_infers_non_null_and_keeps_caller_non_safe
                    as fn(),
            ),
            (
                "declared_nonnull_result_does_not_fabricate_body_validation_for_unproved_formal",
                declared_nonnull_result_does_not_fabricate_body_validation_for_unproved_formal
                    as fn(),
            ),
            (
                "helper_returning_address_on_all_exits_infers_non_null_and_certifies_safe",
                helper_returning_address_on_all_exits_infers_non_null_and_certifies_safe as fn(),
            ),
            (
                "helper_returning_nonnull_allocator_on_all_exits_infers_non_null_and_certifies_safe",
                helper_returning_nonnull_allocator_on_all_exits_infers_non_null_and_certifies_safe
                    as fn(),
            ),
            (
                "caller_with_explicit_null_guard_certifies_safe_even_when_helper_is_unproved",
                caller_with_explicit_null_guard_certifies_safe_even_when_helper_is_unproved
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_result_body_unproved.verdicts.lock"
    ));
}

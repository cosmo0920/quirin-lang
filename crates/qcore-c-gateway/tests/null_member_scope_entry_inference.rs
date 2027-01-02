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

//! Card **NULL-MEMBER-SCOPE-ENTRY-INFERENCE** (Batch 77): in-unit entry
//! precondition inference for `P->FIELD` of a declared stable member
//! (`nonnull_member(TAG, FIELD) where quant #scope [[stable]]`).
//!
//! Positive controls verify that a function whose every terminating path
//! dereferences `P->FIELD` before any NULL test, store, base reassignment, or
//! intervening call infers `nonnull_member_scope(TAG, FIELD, P)`, persists the
//! non-null fact across calls under stability, and propagates the obligation
//! to in-unit callers.
//!
//! Negative controls verify fail-closed refusal when stability is absent, when
//! any branch tests, stores, calls, reassigns the base pointer, or exits
//! before dereferencing `P->FIELD`, and that an already-declared scope entry
//! is not duplicated as inferred.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions), no `typedef enum`, and `.qv` contract sources.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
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

// LLP64-safe declarations: `__SIZE_TYPE__` spells `size_t` identically on LP64
// and LLP64 targets.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int a; struct S *next; };
void nd_use(void *p);
struct S *nd_make(int k);
void *memset(void *s, int c, size_t n);
";

const STABLE_QV: &str = "\
module contract;
extern fn nd_make(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next) where quant #scope [[stable]];
};
";

const STABLE_AND_DECLARED_SCOPE_QV: &str = "\
module contract;
extern fn nd_make(k: i32) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next) where quant #scope [[stable]];
};
extern fn scoped(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    requires nonnull_member(S, next, s) where quant #scope [[scope]];
};
";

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

fn load_bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "null_member_scope_entry_inference.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("fixture .qv bounds contracts load"),
        None => BoundsContracts::default(),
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
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(
        &unit,
        &names,
        &ResourceContracts::default(),
        &load_bounds(clauses),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn row<'a>(unit: &'a NullUnitReport, name: &str) -> &'a NullFunctionRow {
    unit.row(name)
        .unwrap_or_else(|| panic!("missing null row `{name}`"))
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn deref_before_call_infers_stable_member_scope_and_checks_in_unit_callers() {
    if !clang_available() {
        return;
    }
    let source = "\
int reader(struct S *s) {
    int v = s->next->a;
    nd_use(s);
    return v + s->next->a;
}
int caller_ok(struct S *s) {
    if (!s || !s->next) return 0;
    nd_use(s);
    return reader(s);
}
int caller_bad(struct S *s) {
    if (!s) return 0;
    return reader(s);
}
";
    let unit = analyze(
        source,
        &["reader", "caller_ok", "caller_bad"],
        Some(STABLE_QV),
    );

    let reader = row(&unit, "reader");
    assert_eq!(reader.verdict, "Safe", "{reader:#?}");
    assert!(
        reader
            .scope
            .contains("inferred nonnull_member_scope(S, next, s)"),
        "{}",
        reader.scope
    );
    assert!(
        reader
            .inferred_preconditions
            .contains(&"nonnull_member_scope(S, next, s)".to_owned()),
        "{:?}",
        reader.inferred_preconditions
    );
    assert!(
        reader
            .contract_dependencies
            .contains(&"stable:S.next".to_owned()),
        "{:?}",
        reader.contract_dependencies
    );

    let ok = row(&unit, "caller_ok");
    assert_eq!(ok.verdict, "Safe", "{ok:#?}");
    assert!(
        ok.checks.iter().any(|c| c.kind == "call-precondition"
            && c.subject
                .starts_with("s->next at `reader` nonnull_member_scope(S, next, s)")
            && matches!(c.outcome, "proved" | "moved")),
        "{ok:#?}"
    );

    let bad = row(&unit, "caller_bad");
    assert_eq!(bad.verdict, "Unknown", "{bad:#?}");
    assert!(
        bad.checks.iter().any(|c| c.kind == "call-precondition"
            && c.subject
                .starts_with("s->next at `reader` nonnull_member_scope(S, next, s)")
            && c.outcome == "candidate"),
        "{bad:#?}"
    );
}

#[test]
fn copy_deref_before_call_infers_stable_member_scope() {
    if !clang_available() {
        return;
    }
    let source = "\
int copy_reader(struct S *s) {
    struct S *n = s->next;
    int v = n->a;
    nd_use(s);
    return v + s->next->a;
}
";
    let unit = analyze(source, &["copy_reader"], Some(STABLE_QV));
    let r = row(&unit, "copy_reader");
    assert_eq!(r.verdict, "Safe", "{r:#?}");
    assert!(
        r.inferred_preconditions
            .contains(&"nonnull_member_scope(S, next, s)".to_owned()),
        "{:?}",
        r.inferred_preconditions
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn refuses_inference_without_stable_member_declaration() {
    if !clang_available() {
        return;
    }
    let source = "\
int reader(struct S *s) {
    int v = s->next->a;
    nd_use(s);
    return v + s->next->a;
}
";
    let unit = analyze(source, &["reader"], None);
    let r = row(&unit, "reader");
    assert_eq!(r.verdict, "Unknown", "{r:#?}");
    assert!(
        !r.inferred_preconditions
            .iter()
            .any(|p| p.contains("nonnull_member_scope")),
        "{:?}",
        r.inferred_preconditions
    );
}

#[test]
fn refuses_inference_when_branch_tests_stores_calls_reassigns_or_exits_first() {
    if !clang_available() {
        return;
    }
    let source = "\
int tested_first(struct S *s, int flag) {
    if (flag && !s->next) return 0;
    return s->next->a;
}
int stored_first(struct S *s, int flag) {
    if (flag) {
        s->next = s;
    }
    return s->next->a;
}
int called_first(struct S *s) {
    nd_use(s);
    return s->next->a;
}
int early_exit(struct S *s) {
    if (!s) return 0;
    return s->next->a;
}
int reassigned_base(struct S *s, struct S *t) {
    s = t;
    return s->next->a;
}
";
    let fns = [
        "tested_first",
        "stored_first",
        "called_first",
        "early_exit",
        "reassigned_base",
    ];
    let unit = analyze(source, &fns, Some(STABLE_QV));
    for name in fns {
        let r = row(&unit, name);
        assert_eq!(r.verdict, "Unknown", "{name}: {r:#?}");
        assert!(
            !r.inferred_preconditions
                .iter()
                .any(|p| p.contains("nonnull_member_scope")),
            "{name} must not infer scope entry: {:?}",
            r.inferred_preconditions
        );
    }
}

#[test]
fn declared_scope_entry_is_not_duplicated_as_inferred() {
    if !clang_available() {
        return;
    }
    let source = "\
int scoped(struct S *s) {
    int v = s->next->a;
    nd_use(s);
    return v + s->next->a;
}
";
    let unit = analyze(source, &["scoped"], Some(STABLE_AND_DECLARED_SCOPE_QV));
    let r = row(&unit, "scoped");
    assert_eq!(r.verdict, "Safe", "{r:#?}");
    assert!(
        r.scope
            .contains("declared nonnull_member_scope(S, next, s)"),
        "{}",
        r.scope
    );
    assert!(
        !r.scope
            .contains("inferred nonnull_member_scope(S, next, s)"),
        "{}",
        r.scope
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_member_scope_entry_inference.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_member_scope_entry_inference",
        "per-case",
        "null_member_scope_entry_inference",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "deref_before_call_infers_stable_member_scope_and_checks_in_unit_callers",
                deref_before_call_infers_stable_member_scope_and_checks_in_unit_callers as fn(),
            ),
            (
                "copy_deref_before_call_infers_stable_member_scope",
                copy_deref_before_call_infers_stable_member_scope as fn(),
            ),
            (
                "refuses_inference_without_stable_member_declaration",
                refuses_inference_without_stable_member_declaration as fn(),
            ),
            (
                "refuses_inference_when_branch_tests_stores_calls_reassigns_or_exits_first",
                refuses_inference_when_branch_tests_stores_calls_reassigns_or_exits_first as fn(),
            ),
            (
                "declared_scope_entry_is_not_duplicated_as_inferred",
                declared_scope_entry_is_not_duplicated_as_inferred as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_member_scope_entry_inference.verdicts.lock"
    ));
}

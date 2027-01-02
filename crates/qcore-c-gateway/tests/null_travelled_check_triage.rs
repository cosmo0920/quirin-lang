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

//! Card NULL-TRAVELLED-CHECK-TRIAGE (gateway rules 14r, 14v, 15q-15t):
//! path-search triage of strong-source candidates on travelled cross-unit
//! caller checks (infeasible -> Safe, validated witness -> Unsafe,
//! unresolved -> Unknown fail-closed).
//!
//! LLP64-safe: uses `__SIZE_TYPE__` at contract positions, no plain `long`,
//! no `typedef enum`, and `.qv` contract sources.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{
    NullUnitReport, TravelledCallee, analyze_null_c11, analyze_null_c11_with_travelled,
    confirmed_travelled_callees,
};
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

// LLP64-safe: `__SIZE_TYPE__` spells `size_t` identically on LP64 and LLP64.
const SHARED_DECLS: &str = "\
struct S { int a; struct S *next; };
void *nd_alloc(__SIZE_TYPE__ n);
";

const RESOURCE_QV: &str = "module contract;
extern fn nd_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "null_travelled_check_triage.qv".to_owned(),
        RESOURCE_QV.to_owned(),
    )]))
    .expect("fixture resource contract loads")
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

fn analyze(source: &str, functions: &[&str]) -> NullUnitReport {
    let text = format!("{SHARED_DECLS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = functions.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>();
    analyze_null_c11(&unit, &functions, &resource(), &BoundsContracts::default())
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn analyze_with_travelled(
    source: &str,
    functions: &[&str],
    travelled: &BTreeMap<String, TravelledCallee>,
) -> NullUnitReport {
    let text = format!("{SHARED_DECLS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = functions.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>();
    analyze_null_c11_with_travelled(
        &unit,
        &functions,
        &resource(),
        &BoundsContracts::default(),
        travelled,
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn confirmed_callee_unit() -> (NullUnitReport, BTreeMap<String, TravelledCallee>) {
    let unit_a = analyze("int callee(struct S *p) { return p->a; }", &["callee"]);
    let travelled = confirmed_travelled_callees(
        [("lib", "callee.c", unit_a.definitions.as_slice())],
        &BTreeSet::new(),
    );
    assert!(
        travelled.contains_key("callee"),
        "sole external callee must be confirmed: {travelled:#?}"
    );
    (unit_a, travelled)
}

#[test]
fn infeasible_strong_source_travelled_check_discharges_to_safe() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let caller_src = "\
int callee(struct S *p);
int caller_infeasible_null(int flag) {
    struct S s = { 1, 0 };
    struct S *p = 0;
    if (flag) {
        p = &s;
    }
    if (flag) {
        return callee(p);
    }
    return 0;
}
int caller_infeasible_alloc(int flag) {
    struct S *p = 0;
    if (flag) {
        p = nd_alloc(sizeof *p);
        if (!p) {
            return -1;
        }
    }
    if (flag) {
        return callee(p);
    }
    return 0;
}
";
    let report = analyze_with_travelled(
        caller_src,
        &["caller_infeasible_null", "caller_infeasible_alloc"],
        &travelled,
    );

    for name in ["caller_infeasible_null", "caller_infeasible_alloc"] {
        let row = report.row(name).expect("caller row");
        assert_eq!(row.verdict, "Safe", "{name}: {row:#?}");
        assert!(
            row.triage.iter().any(|t| t.status == "infeasible"),
            "{name} must record infeasible triage on travelled check: {row:#?}"
        );
        assert!(
            row.checks.iter().any(|c| {
                c.kind == "call-precondition"
                    && c.outcome == "proved"
                    && c.proofs.iter().any(|p| p == "path-search:infeasible")
            }),
            "{name} travelled check must be proved by path-search:infeasible: {row:#?}"
        );
        assert!(
            row.contract_dependencies
                .iter()
                .any(|d| d == "cross-unit-inferred:callee"),
            "{name} must retain cross-unit-inferred:callee dependency: {row:#?}"
        );
    }
}

#[test]
fn validated_witness_strong_source_travelled_check_produces_unsafe() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let caller_src = "\
int callee(struct S *p);
int caller_witness_null(int flag) {
    struct S s = { 1, 0 };
    struct S *p = &s;
    if (flag) {
        p = 0;
    }
    return callee(p);
}
int caller_witness_alloc(void) {
    struct S *p = nd_alloc(sizeof *p);
    return callee(p);
}
";
    let report = analyze_with_travelled(
        caller_src,
        &["caller_witness_null", "caller_witness_alloc"],
        &travelled,
    );

    let null_row = report
        .row("caller_witness_null")
        .expect("caller_witness_null row");
    assert_eq!(null_row.verdict, "Unsafe", "{null_row:#?}");
    assert!(
        null_row.triage.iter().any(|t| {
            t.status == "finding"
                && t.class == Some("null-on-normal-path")
                && t.witness.is_some()
        }),
        "null-literal travelled check must validate a normal-path witness: {null_row:#?}"
    );
    assert!(
        null_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "finding"),
        "null-literal travelled check must be marked finding: {null_row:#?}"
    );

    let alloc_row = report
        .row("caller_witness_alloc")
        .expect("caller_witness_alloc row");
    assert_eq!(alloc_row.verdict, "Unsafe", "{alloc_row:#?}");
    assert!(
        alloc_row.triage.iter().any(|t| {
            t.status == "finding"
                && t.class == Some("null-on-allocation-failure")
                && t.witness.is_some()
        }),
        "allocation travelled check must validate an allocation-failure witness: {alloc_row:#?}"
    );
    assert!(
        alloc_row
            .checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "finding"),
        "allocation travelled check must be marked finding: {alloc_row:#?}"
    );
}

#[test]
fn unresolved_strong_source_travelled_check_fails_closed_to_unknown() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let caller_src = "\
int callee(struct S *p);
int ext_pred(int x);
int caller_unresolved(int x) {
    struct S s = { 1, 0 };
    struct S *p = 0;
    int c = ext_pred(x);
    if (c) {
        p = &s;
    }
    if (ext_pred(x)) {
        return callee(p);
    }
    return 0;
}
";
    let report = analyze_with_travelled(caller_src, &["caller_unresolved"], &travelled);
    let row = report
        .row("caller_unresolved")
        .expect("caller_unresolved row");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.triage
            .iter()
            .any(|t| t.status == "unresolved" && t.witness.is_none()),
        "inexact-reach travelled check must fail closed as unresolved: {row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "candidate"),
        "unresolved travelled check must remain a candidate: {row:#?}"
    );
}

#[test]
fn weak_source_and_transitive_travelled_checks_preserve_three_way_triage() {
    if !clang_available() {
        return;
    }
    let (unit_a, travelled_a) = confirmed_callee_unit();
    let unit_b = analyze_with_travelled(
        "int callee(struct S *p); int mid(struct S *q) { return callee(q); }",
        &["mid"],
        &travelled_a,
    );
    let travelled_ab = confirmed_travelled_callees(
        [
            ("lib", "callee.c", unit_a.definitions.as_slice()),
            ("lib", "mid.c", unit_b.definitions.as_slice()),
        ],
        &BTreeSet::new(),
    );
    assert!(travelled_ab.contains_key("mid"), "{travelled_ab:#?}");

    let unit_c = analyze_with_travelled(
        "\
int mid(struct S *q);
int ext_pred(int x);
int weak_formal_only(struct S *r, int flag) {
    if (flag) {
        return mid(r);
    }
    return 0;
}
int transitive_infeasible(int flag) {
    struct S s = { 1, 0 };
    struct S *p = 0;
    if (flag) {
        p = &s;
    }
    if (flag) {
        return mid(p);
    }
    return 0;
}
int transitive_witness(void) {
    struct S *p = nd_alloc(sizeof *p);
    return mid(p);
}
int transitive_unresolved(int x) {
    struct S s = { 1, 0 };
    struct S *p = 0;
    if (ext_pred(x)) {
        p = &s;
    }
    if (ext_pred(x)) {
        return mid(p);
    }
    return 0;
}
",
        &[
            "weak_formal_only",
            "transitive_infeasible",
            "transitive_witness",
            "transitive_unresolved",
        ],
        &travelled_ab,
    );

    let weak = unit_c
        .row("weak_formal_only")
        .expect("weak_formal_only row");
    assert_eq!(weak.verdict, "Unknown", "{weak:#?}");
    assert!(
        weak.triage.is_empty(),
        "weak-source formal candidate must not be path-searched: {weak:#?}"
    );

    let inf = unit_c
        .row("transitive_infeasible")
        .expect("transitive_infeasible row");
    assert_eq!(inf.verdict, "Safe", "{inf:#?}");
    assert!(
        inf.triage.iter().any(|t| t.status == "infeasible"),
        "{inf:#?}"
    );

    let wit = unit_c
        .row("transitive_witness")
        .expect("transitive_witness row");
    assert_eq!(wit.verdict, "Unsafe", "{wit:#?}");
    assert!(
        wit.triage
            .iter()
            .any(|t| t.status == "finding" && t.class == Some("null-on-allocation-failure")),
        "{wit:#?}"
    );

    let unres = unit_c
        .row("transitive_unresolved")
        .expect("transitive_unresolved row");
    assert_eq!(unres.verdict, "Unknown", "{unres:#?}");
    assert!(
        unres.triage.iter().any(|t| t.status == "unresolved"),
        "{unres:#?}"
    );
}

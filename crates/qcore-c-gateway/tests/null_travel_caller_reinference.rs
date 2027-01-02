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

//! Card NULL-TRAVEL-CALLER-REINFERENCE (gateway rule 14v): positive and
//! negative controls for caller precondition re-inference when a confirmed
//! cross-unit callee's exported `quant null-deref` clause lands on the
//! caller's own untested formal parameter.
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
        "null_travel_reinference.qv".to_owned(),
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
fn unconditional_caller_reinfers_formal_from_confirmed_cross_unit_callee() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let caller_src = "\
int callee(struct S *p);
int caller(struct S *q) { return callee(q); }
";
    // Pass 1 (without travelled exports): caller does not infer #q and records
    // the external call as a formal-sourced candidate.
    let pass1 = analyze(caller_src, &["caller"]);
    let row1 = pass1.row("caller").expect("caller row");
    assert!(
        row1.inferred_preconditions.is_empty(),
        "pass 1 must not infer without confirmed callee: {row1:#?}"
    );
    assert!(
        pass1.external_calls.iter().any(|c| {
            c.function == "caller"
                && c.callee == "callee"
                && c.position == 0
                && c.outcome == "candidate"
                && c.sources == vec!["formal:q".to_owned()]
        }),
        "pass 1 must record formal candidate external call: {pass1:#?}"
    );

    // Pass 2 (with confirmed travelled export): caller re-infers #q, discharges
    // the call-precondition check, becomes Safe, and exports its own clause.
    let pass2 = analyze_with_travelled(caller_src, &["caller"], &travelled);
    let row2 = pass2.row("caller").expect("caller row");
    assert_eq!(row2.verdict, "Safe", "{row2:#?}");
    assert_eq!(row2.inferred_preconditions, vec!["#q".to_owned()], "{row2:#?}");
    assert!(
        row2.scope.contains("inferred quant null-deref #q"),
        "scope must state inferred precondition: {row2:#?}"
    );
    assert!(
        row2.contract_dependencies
            .iter()
            .any(|d| d == "cross-unit-inferred:callee"),
        "caller dependencies must name travelled callee: {row2:#?}"
    );
    assert!(
        row2.checks
            .iter()
            .any(|c| c.kind == "call-precondition" && c.outcome == "proved"),
        "travelled call-precondition must be proved under reinferred clause: {row2:#?}"
    );
    let exported_caller = pass2
        .definitions
        .iter()
        .find(|d| d.function == "caller")
        .expect("caller exported");
    assert_eq!(exported_caller.inferred, vec![(0, "q".to_owned())]);
}

#[test]
fn transitive_three_unit_caller_reinference_and_null_call_violation() {
    if !clang_available() {
        return;
    }
    let (unit_a, travelled_a) = confirmed_callee_unit();
    let unit_b = analyze_with_travelled(
        "int callee(struct S *p); int caller(struct S *q) { return callee(q); }",
        &["caller"],
        &travelled_a,
    );
    let travelled_ab = confirmed_travelled_callees(
        [
            ("lib", "callee.c", unit_a.definitions.as_slice()),
            ("lib", "caller.c", unit_b.definitions.as_slice()),
        ],
        &BTreeSet::new(),
    );
    assert!(travelled_ab.contains_key("caller"), "{travelled_ab:#?}");

    let unit_c = analyze_with_travelled(
        "\
int caller(struct S *q);
int grandcaller(struct S *r) { return caller(r); }
int bad_grandcaller(void) { return caller(0); }
int alloc_grandcaller(void) {
    struct S *p = nd_alloc(sizeof *p);
    return caller(p);
}
",
        &["grandcaller", "bad_grandcaller", "alloc_grandcaller"],
        &travelled_ab,
    );

    let grand = unit_c.row("grandcaller").expect("grandcaller row");
    assert_eq!(grand.verdict, "Safe", "{grand:#?}");
    assert_eq!(grand.inferred_preconditions, vec!["#r".to_owned()], "{grand:#?}");
    assert!(
        grand
            .contract_dependencies
            .iter()
            .any(|d| d == "cross-unit-inferred:caller"),
        "{grand:#?}"
    );

    let bad = unit_c.row("bad_grandcaller").expect("bad_grandcaller row");
    assert_eq!(bad.verdict, "Unsafe", "{bad:#?}");

    let alloc = unit_c
        .row("alloc_grandcaller")
        .expect("alloc_grandcaller row");
    assert_eq!(alloc.verdict, "Unsafe", "{alloc:#?}");
}

#[test]
fn multi_configuration_agreeing_export_reinfers_caller() {
    if !clang_available() {
        return;
    }
    let cfg1 = analyze("int callee(struct S *p) { return p->a; }", &["callee"]);
    let cfg2 = analyze("int callee(struct S *p) { return p->a; }", &["callee"]);
    let travelled = confirmed_travelled_callees(
        [
            ("lib", "callee.c", cfg1.definitions.as_slice()),
            ("lib", "callee.c", cfg2.definitions.as_slice()),
        ],
        &BTreeSet::new(),
    );
    assert!(
        travelled.contains_key("callee"),
        "agreeing multi-configuration export must confirm: {travelled:#?}"
    );
    let caller = analyze_with_travelled(
        "int callee(struct S *p); int caller(struct S *q) { return callee(q); }",
        &["caller"],
        &travelled,
    );
    let row = caller.row("caller").expect("caller row");
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.inferred_preconditions, vec!["#q".to_owned()], "{row:#?}");
}

#[test]
fn tested_first_caller_refuses_reinference() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let unit_b = analyze_with_travelled(
        "\
int callee(struct S *p);
int tested_caller(struct S *q) {
    if (!q) return 0;
    return callee(q);
}
int tested_rebind_caller(struct S *q, struct S *fallback) {
    if (!q) {
        q = fallback;
    }
    return callee(q);
}
",
        &["tested_caller", "tested_rebind_caller"],
        &travelled,
    );

    let tested = unit_b.row("tested_caller").expect("tested_caller row");
    assert_eq!(tested.verdict, "Safe", "{tested:#?}");
    assert!(
        tested.inferred_preconditions.is_empty(),
        "tested-first caller must NOT infer a precondition: {tested:#?}"
    );
    assert_eq!(tested.scope, "unconditional", "{tested:#?}");

    let tested_rebind = unit_b
        .row("tested_rebind_caller")
        .expect("tested_rebind_caller row");
    assert_eq!(tested_rebind.verdict, "Unknown", "{tested_rebind:#?}");
    assert!(
        !tested_rebind
            .inferred_preconditions
            .iter()
            .any(|p| p == "#q"),
        "tested-then-rebound formal must NOT be inferred: {tested_rebind:#?}"
    );
}

#[test]
fn conditional_and_loop_skip_callers_fail_closed() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let unit_b = analyze_with_travelled(
        "\
int callee(struct S *p);
int conditional_caller(struct S *q, int flag) {
    if (flag) {
        return callee(q);
    }
    return 0;
}
int loop_caller(struct S *q, int n) {
    int acc = 0;
    for (int i = 0; i < n; i++) {
        acc += callee(q);
    }
    return acc;
}
",
        &["conditional_caller", "loop_caller"],
        &travelled,
    );

    let cond = unit_b
        .row("conditional_caller")
        .expect("conditional_caller row");
    assert_eq!(cond.verdict, "Unknown", "{cond:#?}");
    assert!(
        cond.inferred_preconditions.is_empty(),
        "branch that skips call must refuse reinference: {cond:#?}"
    );
    assert!(
        cond.checks.iter().any(|c| {
            c.kind == "call-precondition"
                && c.outcome == "candidate"
                && c.sources == vec!["formal:q".to_owned()]
        }),
        "unproved travelled call must remain a formal candidate: {cond:#?}"
    );

    let looped = unit_b.row("loop_caller").expect("loop_caller row");
    assert_eq!(looped.verdict, "Unknown", "{looped:#?}");
    assert!(
        looped.inferred_preconditions.is_empty(),
        "zero-iteration loop path must refuse reinference: {looped:#?}"
    );
}

#[test]
fn rebound_formal_before_call_refuses_reinference_for_rebound_parameter() {
    if !clang_available() {
        return;
    }
    let (_unit_a, travelled) = confirmed_callee_unit();
    let unit_b = analyze_with_travelled(
        "\
int callee(struct S *p);
int rebind_local_caller(struct S *q) {
    struct S local = { 1, 0 };
    q = &local;
    return callee(q);
}
int rebind_other_caller(struct S *q, struct S *r) {
    q = r;
    return callee(q);
}
",
        &["rebind_local_caller", "rebind_other_caller"],
        &travelled,
    );

    let local = unit_b
        .row("rebind_local_caller")
        .expect("rebind_local_caller row");
    assert_eq!(local.verdict, "Safe", "{local:#?}");
    assert!(
        local.inferred_preconditions.is_empty(),
        "formal rebound to local address must NOT be inferred: {local:#?}"
    );

    let other = unit_b
        .row("rebind_other_caller")
        .expect("rebind_other_caller row");
    assert_eq!(other.verdict, "Safe", "{other:#?}");
    assert_eq!(
        other.inferred_preconditions,
        vec!["#r".to_owned()],
        "only the actually dereferenced formal #r (not overwritten #q) may be inferred: {other:#?}"
    );
}

#[test]
fn unconfirmed_ambiguous_internal_withdrawn_arity_and_same_unit_fail_closed() {
    if !clang_available() {
        return;
    }
    // 1. Ambiguous across two distinct files -> exports nothing.
    let unit_a1 = analyze("int callee(struct S *p) { return p->a; }", &["callee"]);
    let unit_a2 = analyze("int callee(struct S *p) { return p->a; }", &["callee"]);
    let ambiguous = confirmed_travelled_callees(
        [
            ("lib", "a1.c", unit_a1.definitions.as_slice()),
            ("lib", "a2.c", unit_a2.definitions.as_slice()),
        ],
        &BTreeSet::new(),
    );
    assert!(
        ambiguous.is_empty(),
        "ambiguous definition across files must export nothing: {ambiguous:#?}"
    );

    // 2. Internal `static` definition -> exports nothing.
    let unit_static = analyze(
        "static int helper(struct S *p) { return p->a; } int use(struct S *p) { return helper(p); }",
        &["use"],
    );
    let internal = confirmed_travelled_callees(
        [("lib", "s.c", unit_static.definitions.as_slice())],
        &BTreeSet::new(),
    );
    assert!(
        !internal.contains_key("helper"),
        "static definition must export nothing: {internal:#?}"
    );

    // 3. Withdrawn dependency -> exports nothing.
    let mut unit_with_dep = unit_a1.definitions.clone();
    unit_with_dep[0]
        .dependencies
        .push("result:withdrawn_fn".to_owned());
    let withdrawn_set = BTreeSet::from(["result:withdrawn_fn".to_owned()]);
    let withdrawn_export = confirmed_travelled_callees(
        [("lib", "a1.c", unit_with_dep.as_slice())],
        &withdrawn_set,
    );
    assert!(
        withdrawn_export.is_empty(),
        "export resting on withdrawn dependency must export nothing: {withdrawn_export:#?}"
    );

    // 4. Arity mismatch -> caller does not infer.
    let (_unit_a, travelled) = confirmed_callee_unit();
    let arity_mismatch = analyze_with_travelled(
        "int callee(struct S *p, int extra); int caller(struct S *q) { return callee(q, 1); }",
        &["caller"],
        &travelled,
    );
    let row_arity = arity_mismatch.row("caller").expect("caller row");
    assert!(
        row_arity.inferred_preconditions.is_empty(),
        "arity mismatch must refuse reinference: {row_arity:#?}"
    );

    // 5. Same-unit definition guard (rule 14v): a unit defining `callee` itself
    // ignores any travelled entry for `callee`.
    let same_unit = analyze_with_travelled(
        "\
int callee(struct S *p) { if (!p) return 0; return p->a; }
int caller(struct S *q) { return callee(q); }
",
        &["caller"],
        &travelled,
    );
    let row_same = same_unit.row("caller").expect("caller row");
    assert!(
        row_same.inferred_preconditions.is_empty(),
        "same-unit callee definition must override travelled export: {row_same:#?}"
    );
}

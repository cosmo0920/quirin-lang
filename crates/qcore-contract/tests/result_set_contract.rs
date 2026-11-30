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

//! Card CELL-GUARD-RESULT-RANGE-CHECKED (contract specification C09.4,
//! grammar G05j): the C library's result sets load as flexible bounds
//! contract v1 declarations stating a value set only, every spelling of one
//! set has one canonical digest, and every malformed, empty, out-of-type or
//! custody-bearing form is refused.

use std::collections::BTreeMap;

use qcore_contract::bounds_contract::{BoundsClause, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;

const LIBC: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/result_sets.qv");

fn one(text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("result_sets.qv".to_owned(), text.to_owned())])
}

fn declaration(clauses: &str, result: &str) -> String {
    format!(
        "module contract;\nextern fn f(x: i32) -> {result}\ncontract {{\n    requires bounds_contract_v1;\n{clauses}}};\n"
    )
}

fn flexible(set: &str) -> String {
    declaration(
        &format!(
            "    requires bounds_revision(flexible);\n    ensures normal result_set({set});\n"
        ),
        "i32",
    )
}

fn error_of(text: &str) -> String {
    load_bounds_contract_sources(&one(text)).expect_err(text)
}

#[test]
fn the_libc_result_sets_load_as_flexible_value_sets() {
    let contracts = load_bounds_contract_sources(&one(LIBC)).expect("loads");
    let canonical = |name: &str| {
        let contract = contracts.contract(name).expect(name);
        assert!(contract.flexible, "{name}");
        assert!(!contract.held(), "{name}");
        // Card CELL-RESULT-SET-ALIGNMENT: `pipe` also states its two
        // slots' written sets beside its result set.
        let written = contract
            .clauses
            .iter()
            .filter(|entry| {
                matches!(
                    entry.clause,
                    qcore_contract::bounds_contract::BoundsClause::WrittenSet { .. }
                )
            })
            .count();
        assert_eq!(
            (contract.clauses.len(), written),
            if name == "pipe" { (3, 2) } else { (1, 0) },
            "{name}"
        );
        contract.result_values().expect(name).canonical()
    };
    assert_eq!(canonical("pipe"), "[-1, 0]");
    assert_eq!(canonical("epoll_ctl"), "[-1, 0]");
    assert_eq!(canonical("open"), "[-1, MAX]");
    // Only the null property and the result-set derivation read it: the
    // bounds consumer's view drops every declaration of the module.
    assert!(contracts.for_bounds().functions.is_empty());
    assert!(contracts.for_bounds().sources.is_empty());
    // The resource loader rejects the module: no custody can come from it.
    assert!(load_resource_contract_sources(&one(LIBC)).is_err());
}

#[test]
fn every_spelling_of_one_set_has_one_canonical_digest() {
    let load = |set: &str| {
        let contracts = load_bounds_contract_sources(&one(&flexible(set))).expect(set);
        let f = contracts.contract("f").unwrap().clone();
        (f.canonical_sha256, f.text_sha256, f.clauses[0].text.clone())
    };
    let (a, ta, text) = load("-1 | [0, MAX]");
    let (b, tb, _) = load("[-1, MAX]");
    let (c, tc, _) = load("[MIN, MAX] ^ [MIN, -2]");
    let (d, _, _) = load("(-1 | [0, 5]) | [6, MAX]");
    assert_eq!(text, "result_set([-1, MAX])");
    assert_eq!(a, b);
    assert_eq!(a, c);
    assert_eq!(a, d);
    // The pin digest is over the text as written, as for every clause.
    assert_ne!(ta, tb);
    assert_ne!(tb, tc);
}

#[test]
fn the_operators_have_set_meaning_and_c_precedence() {
    let set = |text: &str| {
        load_bounds_contract_sources(&one(&flexible(text)))
            .expect(text)
            .contract("f")
            .unwrap()
            .result_values()
            .unwrap()
            .canonical()
    };
    assert_eq!(set("[0, 9] & [5, 12]"), "[5, 9]");
    assert_eq!(set("[0, 9] ^ [5, 12]"), "[0, 4] | [10, 12]");
    assert_eq!(set("-1 | [2, 3] & [3, 9]"), "-1 | 3");
    assert_eq!(set("(-1 | [2, 3]) & [3, 9]"), "3");
    assert_eq!(set("MIN | MAX"), "MIN | MAX");
}

#[test]
fn malformed_empty_and_out_of_type_sets_are_refused() {
    for (set, code) in [
        ("[0, 5] & [6, 9]", "result-set-empty"),
        ("0 ^ 0", "result-set-empty"),
        ("[5, 1]", "result-set-empty"),
        ("2147483648", "result-set-outside-type"),
        ("-2147483649", "result-set-outside-type"),
        ("1 || 2", "result-set-shape"),
        ("1 && 2", "result-set-shape"),
        ("[1, 2", "delimiter"),
        ("01", "result-set-shape"),
        ("-0", "result-set-shape"),
        ("x", "result-set-shape"),
        ("[| 1 |]", "result-set-shape"),
        ("", "result-set-shape"),
    ] {
        let error = error_of(&flexible(set));
        assert!(error.contains(code), "{set}: {error}");
    }
}

#[test]
fn a_result_set_stands_alone_on_a_flexible_integer_declaration() {
    // No flexible marker.
    let error = error_of(&declaration(
        "    ensures normal result_set(-1 | 0);\n",
        "i32",
    ));
    assert!(error.contains("result-set-needs-flexible"), "{error}");
    // The marker on anything else, or beside another clause.
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal nonnull_result_range(-1, 0);\n",
        "i32",
    ));
    assert!(error.contains("bounds-revision-flexible-scope"), "{error}");
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal result_set(-1 | 0);\n    ensures normal nonnull_result_range(-1, 0);\n",
        "i32",
    ));
    assert!(error.contains("bounds-revision-flexible-scope"), "{error}");
    let error = error_of(&declaration(
        "    requires bounds_revision(pinned);\n    ensures normal result_set(-1 | 0);\n",
        "i32",
    ));
    assert!(error.contains("bounds-revision-shape"), "{error}");
    // A precondition, or a pointer result.
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    requires result_set(-1 | 0);\n",
        "i32",
    ));
    assert!(error.contains("result-set-ensures"), "{error}");
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal result_set(-1 | 0);\n",
        "ptr<mut, u8>",
    ));
    assert!(error.contains("result-set-integer"), "{error}");
    // A held result set is refused rather than read held.
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal bounds_review_pending(result_set(-1 | 0), \"why\");\n",
        "i32",
    ));
    assert!(!error.is_empty());
}

#[test]
fn the_universe_is_the_declared_result_type() {
    let usize_max = load_bounds_contract_sources(&one(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal result_set([1, MAX]);\n",
        "usize",
    )))
    .unwrap();
    let f = usize_max.contract("f").unwrap();
    assert_eq!(
        f.result_values().unwrap().intervals(),
        &[(1, i128::from(u64::MAX))]
    );
    assert!(matches!(
        f.clauses[0].clause,
        BoundsClause::ResultSet { .. }
    ));
    let error = error_of(&declaration(
        "    requires bounds_revision(flexible);\n    ensures normal result_set(-1);\n",
        "u32",
    ));
    assert!(error.contains("result-set-outside-type"), "{error}");
}

/// Card RUST-SIDE-CONTRACT-MIGRATION phase 3 (C09.4 as amended): the flexible
/// marker also stands on one `nonnull_result()` alone, quirin-provider-libc's
/// `__errno_location`; beside any other clause it refuses.
#[test]
fn a_flexible_nonnull_result_stands_alone() {
    use qcore_contract::bounds_contract::{
        FLEXIBLE_SCOPE_VECTORS, FlexibleScopeClause, flexible_scope_admits,
    };
    const LIBC_NULL: &str =
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/null_deref.qv");
    let contracts = load_bounds_contract_sources(&BTreeMap::from([(
        "null_deref.qv".to_owned(),
        LIBC_NULL.to_owned(),
    )]))
    .expect("libc/null_deref.qv loads");
    let errno = contracts.contract("__errno_location").expect("declared");
    assert!(errno.flexible);
    assert!(!errno.held());
    assert!(matches!(
        errno.clauses.as_slice(),
        [entry] if entry.clause == BoundsClause::NonnullResult
    ));
    let pointer = |clauses: &str| {
        format!(
            "module contract;\nextern fn g() -> ptr<mut, u8>\ncontract {{\n    requires bounds_contract_v1;\n    requires bounds_revision(flexible);\n{clauses}}};\n"
        )
    };
    assert!(
        load_bounds_contract_sources(&one(&pointer("    ensures normal nonnull_result();\n")))
            .is_ok()
    );
    for clauses in [
        "    ensures normal nonnull_result();\n    ensures normal wellformed_result();\n",
        "    ensures normal wellformed_result();\n",
        "",
    ] {
        let error = error_of(&pointer(clauses));
        assert!(
            error.contains("bounds-revision-flexible-scope"),
            "{clauses}: {error}"
        );
    }
    // The vectors, and Lean's `scopeVectors` line for line.
    let clause = |name: &str| match name {
        "set" => FlexibleScopeClause::ResultSet,
        "written" => FlexibleScopeClause::WrittenSet,
        "nonnull" => FlexibleScopeClause::NonnullResult,
        _ => FlexibleScopeClause::Other,
    };
    for (name, clauses, admitted) in FLEXIBLE_SCOPE_VECTORS {
        let clauses = clauses.iter().map(|c| clause(c)).collect::<Vec<_>>();
        assert_eq!(flexible_scope_admits(&clauses), *admitted, "{name}");
    }
    let rendered = FLEXIBLE_SCOPE_VECTORS
        .iter()
        .map(|(name, clauses, admitted)| {
            let clauses = clauses
                .iter()
                .map(|c| format!("\"{c}\""))
                .collect::<Vec<_>>()
                .join(", ");
            format!("(\"{name}\", [{clauses}], {admitted})")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let lean = include_str!("../../../proof/QCore/FlexibleNonnullResult.lean");
    assert!(
        lean.contains(&format!(
            "def scopeVectors : List (String × List String × Bool) := [{rendered}]"
        )),
        "{rendered}"
    );
}

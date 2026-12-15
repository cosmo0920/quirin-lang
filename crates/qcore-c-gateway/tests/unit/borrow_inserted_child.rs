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

//! Card BORROW-CREATED-INSERTED-CHILD (gateway rule 13a amended): the
//! single-source decision-vector binding for `QCore.BorrowInsertedChild`.
//! Every row of `tests/vectors/borrow_inserted_child.vectors.json` is spelled
//! as a body and run through the real [`super::borrowed_validated`], beside
//! the measured `get_or_create_external_metadata_kvlist` bodies.

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

use super::borrowed_validated;
use crate::decision_vectors;

/// Synthetic declarations: two borrowed results (from the list, from the
/// key), an owned result, and two custody-taking inserts with opposite
/// success classes. `nope`, `ins_none`, `mk` and `del` stay uncontracted.
const CONTRACTS_QV: &str = "\
module contract;

extern fn fetch_b(list: ptr<mut, u8>, key: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(list, nullable);
};

extern fn fetch_k(list: ptr<mut, u8>, key: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(key, nullable);
};

extern fn make2(list: ptr<mut, u8>, key: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_owned(nullable);
};

extern fn ins_take(list: ptr<mut, u8>, key: ptr<mut, u8>, value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_on_return(eq, 0, resource_consumed(value, nullable));
    ensures normal resource_on_return(ne, 0, resource_owned(value, nullable));
    ensures normal resource_return_none();
};

extern fn ins_rev(list: ptr<mut, u8>, key: ptr<mut, u8>, value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(list);
    ensures normal resource_borrowed(key);
    ensures normal resource_on_return(eq, 0, resource_owned(value, nullable));
    ensures normal resource_on_return(ne, 0, resource_consumed(value, nullable));
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "borrow_inserted_child_test.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("the test contracts load")
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// A borrowed-call body: `v` from `CALLEE ( BASE , k )`, returned through a
/// member read.
fn borrowed_call_body(result: &str, base: &str) -> String {
    let callee = match result {
        "borrowedFromBase" => "fetch_b",
        "borrowedFromOther" => "fetch_k",
        "owned" => "make2",
        "uncontracted" => "nope",
        other => panic!("unknown CallResult `{other}`"),
    };
    let base = match base {
        "parent" => "p",
        "member" => "p -> list",
        "other" => "o",
        "null" => "NULL",
        other => panic!("unknown BaseActual `{other}`"),
    };
    format!(
        "{{ V * v ; v = {callee} ( {base} , k ) ; if ( v = = NULL ) {{ return NULL ; }} \
         return v -> d ; }}"
    )
}

/// A created-and-inserted body over the five varied facts.
fn inserted_body(
    disposition: &str,
    container: &str,
    failure: &str,
    guard: &str,
    later: &str,
) -> String {
    let guard = match guard {
        "none" => "",
        "exitsNull" => "if ( c = = NULL ) { return NULL ; }",
        "fallsThrough" => "if ( c = = NULL ) { note ( ) ; }",
        other => panic!("unknown NullGuard `{other}`"),
    };
    let (insert, test) = match disposition {
        "consumedOnSuccess" => ("ins_take", "! = 0"),
        "ownedOnSuccess" => ("ins_rev", "! = 0"),
        // `r < 0` falls through on `r >= 0`, which meets both classes.
        "undecided" => ("ins_take", "< 0"),
        "none" => ("ins_none", "! = 0"),
        other => panic!("unknown Disposition `{other}`"),
    };
    let actuals = match container {
        "unique" => "p , k , c",
        "absent" => "o , k , c",
        "ambiguous" => "p , p -> name , c",
        other => panic!("unknown Container `{other}`"),
    };
    let failure = match failure {
        "exitsNull" => "{ del ( c ) ; return NULL ; }",
        "returnsChild" => "{ return c ; }",
        "fallsThrough" => "{ del ( c ) ; }",
        "conditional" => "{ del ( c ) ; if ( k ) return NULL ; }",
        "jumps" => "{ del ( c ) ; goto out ; }",
        other => panic!("unknown Failure `{other}`"),
    };
    let later = match later {
        "confined" => "",
        "released" => "del ( c ) ;",
        "copied" => "q = c ;",
        other => panic!("unknown Later `{other}`"),
    };
    format!(
        "{{ T * c ; int r ; c = mk ( ) ; {guard} r = {insert} ( {actuals} ) ; \
         if ( r {test} ) {failure} {later} return c ; }}"
    )
}

#[test]
fn borrow_inserted_child_vectors_hold() {
    let contracts = contracts();
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/borrow_inserted_child.vectors.json"
    ));
    let mut harness = vf.harness();
    let rows = harness.assert_table(
        "borrowed_call_admitted",
        |row| {
            let body = borrowed_call_body(row.str("result"), row.str("base"));
            borrowed_validated(&words(&body), "p", &contracts)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 16);
    let rows = harness.assert_table(
        "inserted_child_admitted",
        |row| {
            let body = inserted_body(
                row.str("disposition"),
                row.str("container"),
                row.str("failure"),
                row.str("null_guard"),
                row.str("later"),
            );
            borrowed_validated(&words(&body), "p", &contracts)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 16);
    harness.finish();
}

/// `get_or_create_external_metadata_kvlist` (`lib/cmetrics/src/
/// cmt_decode_opentelemetry.c:232-262`, `lib/ctraces/tests/decoding.c:34-64`
/// and `src/opentelemetry/flb_opentelemetry_metrics.c:342-370` at Fluent Bit
/// 046accf6; the three bodies differ only in whitespace), as the lexer
/// spells it, `NULL` raw or expanded.
fn measured(null: &str, minus_one: bool) -> String {
    let test = if minus_one { "= = - 1" } else { "! = 0" };
    format!(
        "{{ struct cfl_variant * entry_variant ; struct cfl_kvlist * entry_kvlist ; int result ; \
         entry_variant = fetch_b ( root , key ) ; \
         if ( entry_variant = = {null} ) {{ \
           entry_kvlist = mk ( ) ; \
           if ( entry_kvlist = = {null} ) {{ return {null} ; }} \
           result = ins_take ( root , key , entry_kvlist ) ; \
           if ( result {test} ) {{ del ( entry_kvlist ) ; return {null} ; }} \
         }} else {{ entry_kvlist = entry_variant -> data . as_kvlist ; }} \
         return entry_kvlist ; }}"
    )
}

#[test]
fn the_measured_bodies_validate() {
    let contracts = contracts();
    for null in ["NULL", "( ( void * ) 0 )"] {
        let body = measured(null, false);
        assert!(
            borrowed_validated(&words(&body), "root", &contracts),
            "{body}"
        );
    }
    // Without the declarations the body rests on, nothing validates.
    let body = measured("NULL", false);
    assert!(!borrowed_validated(
        &words(&body),
        "root",
        &ResourceContracts::default()
    ));
    // Another parent formal: the fetch and the insert reach `root`, not it.
    assert!(!borrowed_validated(&words(&body), "key", &contracts));
}

#[test]
fn a_success_edge_the_disposition_does_not_decide_is_refused() {
    let contracts = contracts();
    // `result == -1` falls through on `result != -1`, which meets both the
    // consuming `eq 0` and the owning `ne 0` class.
    let body = measured("NULL", true);
    assert!(!borrowed_validated(&words(&body), "root", &contracts));
}

#[test]
fn the_insert_tested_in_its_own_condition_validates() {
    let contracts = contracts();
    let body = words(
        "{ T * c = mk ( ) ; if ( ! c ) return NULL ; \
         if ( ins_take ( p , k , c ) ! = 0 ) { del ( c ) ; return NULL ; } return c ; }",
    );
    assert!(borrowed_validated(&body, "p", &contracts));
    // The same with the failure test negated: the fall-through is the
    // failure class, which leaves the child the caller's.
    let body = words(
        "{ T * c = mk ( ) ; if ( ! c ) return NULL ; \
         if ( ins_take ( p , k , c ) = = 0 ) { return NULL ; } return c ; }",
    );
    assert!(!borrowed_validated(&body, "p", &contracts));
}

#[test]
fn a_child_inserted_but_released_on_another_success_path_is_refused() {
    let contracts = contracts();
    // A later branch releases the inserted child before returning it.
    let body = words(
        "{ T * c ; int r ; c = mk ( ) ; r = ins_take ( p , k , c ) ; \
         if ( r ! = 0 ) { del ( c ) ; return NULL ; } if ( k ) { del ( c ) ; } return c ; }",
    );
    assert!(!borrowed_validated(&body, "p", &contracts));
    // A statement between the creation and the insert.
    let body = words(
        "{ T * c ; int r ; c = mk ( ) ; touch ( ) ; r = ins_take ( p , k , c ) ; \
         if ( r ! = 0 ) { del ( c ) ; return NULL ; } return c ; }",
    );
    assert!(!borrowed_validated(&body, "p", &contracts));
    // The insert's result not tested at once.
    let body = words(
        "{ T * c ; int r ; c = mk ( ) ; r = ins_take ( p , k , c ) ; touch ( ) ; \
         if ( r ! = 0 ) { del ( c ) ; return NULL ; } return c ; }",
    );
    assert!(!borrowed_validated(&body, "p", &contracts));
    // An `else` on the failure test: the success path is no fall-through.
    let body = words(
        "{ T * c ; int r ; c = mk ( ) ; r = ins_take ( p , k , c ) ; \
         if ( r ! = 0 ) { return NULL ; } else { del ( c ) ; } return c ; }",
    );
    assert!(!borrowed_validated(&body, "p", &contracts));
}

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

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::contract_loader::{
    declared_no_return_callees, declared_non_local_exit_callees, load_resource_contract_sources,
    no_return_callees, non_local_exit_callees,
};

fn sources(body: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("test/non_local.qv".to_owned(), body.to_owned())])
}

#[test]
fn resource_no_return_rejects_scalar_return_type() {
    let src = sources(
        r#"
module contract;

extern fn err_fn(L: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};
"#,
    );
    let err = load_resource_contract_sources(&src).unwrap_err();
    assert!(
        err.contains("returns `unit`"),
        "expected unit-only rejection, got: {err}"
    );
}

#[test]
fn resource_non_local_exit_admits_unit_and_scalar_return_and_is_distinct_from_no_return() {
    let src = sources(
        r#"
module contract;

extern fn halt_fn(code: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(code);
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};

extern fn throw_void(L: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
};

extern fn throw_int(L: ptr<mut, u8>, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_borrowed_tail();
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
};
"#,
    );
    let contracts = load_resource_contract_sources(&src).expect("loads");
    let no_ret = no_return_callees(&src).expect("no_return_callees");
    let non_local = non_local_exit_callees(&src).expect("non_local_exit_callees");

    assert_eq!(no_ret, BTreeSet::from(["halt_fn".to_owned()]));
    assert_eq!(
        non_local,
        BTreeSet::from(["throw_void".to_owned(), "throw_int".to_owned()])
    );
    assert_eq!(
        declared_no_return_callees(&contracts).expect("declared_no_return"),
        no_ret
    );
    assert_eq!(
        declared_non_local_exit_callees(&contracts).expect("declared_non_local_exit"),
        non_local
    );
}

#[test]
fn resource_non_local_exit_rejects_pointer_return_and_combining_with_no_return() {
    let ptr_return = sources(
        r#"
module contract;

extern fn bad_ptr(L: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
};
"#,
    );
    let err = load_resource_contract_sources(&ptr_return).unwrap_err();
    assert!(
        err.contains("unit` or a scalar"),
        "expected scalar/unit rejection, got: {err}"
    );

    let both = sources(
        r#"
module contract;

extern fn bad_both(L: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(L);
    ensures normal resource_return_none();
    ensures normal resource_no_return();
    ensures normal resource_non_local_exit();
};
"#,
    );
    let err = load_resource_contract_sources(&both).unwrap_err();
    assert!(
        err.contains("mutually exclusive"),
        "expected mutual exclusion rejection, got: {err}"
    );

    let owned_param = sources(
        r#"
module contract;

extern fn bad_owned(L: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(L, nonnull);
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
};
"#,
    );
    let err = load_resource_contract_sources(&owned_param).unwrap_err();
    assert!(
        err.contains("borrows every parameter"),
        "expected borrowed-only rejection, got: {err}"
    );
}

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

//! Card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**: `[[quant #platform ...]]`
//! declarations in bounds, array-bounds, parallel, depends-on, and outer
//! contract loaders never apply outside their declared platform scope.
//!
//! - `bounds_contract_v1`, `quant #bounds`, `parallel_contract_v1`, and
//!   `quant #depends_on` hold scoped declarations apart from the default table
//!   and apply them only via `specialize_for_target(triple)`, failing closed
//!   for non-matching targets, unknown targets, and re-specialization.
//! - `outer_contract_v1` has no per-target specialization and fails closed by
//!   refusing any `[[quant #platform ...]]` declaration at load time.

use std::collections::BTreeMap;

use qcore_contract::array_bounds_contract::{
    ArrayBoundsContractTable, load_array_bounds_contracts,
};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::depends_on_contract::{DependsOnContractTable, load_depends_on_contracts};
use qcore_contract::outer_contract::load_outer_contract_sources;
use qcore_contract::parallel_contract::{ParallelContractTable, load_parallel_contracts};

const LINUX: &str = "x86_64-pc-linux-gnu";
const WINDOWS: &str = "x86_64-pc-windows-msvc";

fn one(name: &str, text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(name.to_owned(), text.to_owned())])
}

#[test]
fn bounds_loader_keeps_windows_only_declaration_out_of_linux_and_unspecialized() {
    let src = "module contract;
[[quant #platform Windows]]
extern fn win_buf(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";
    let loaded = load_bounds_contract_sources(&one("win_bounds.qv", src)).expect("loads");
    // Unspecialized: never in force.
    assert!(loaded.contract("win_buf").is_none());
    assert!(loaded.own("win_buf").is_none());
    assert_eq!(loaded.platform_functions().len(), 1);

    // Linux: no contract.
    let linux = loaded.specialize_for_target(LINUX);
    assert!(linux.contract("win_buf").is_none());
    assert_eq!(linux.active_target(), Some(LINUX));

    // Windows: in force.
    let windows = loaded.specialize_for_target(WINDOWS);
    assert!(windows.contract("win_buf").is_some());
    assert_eq!(windows.active_target(), Some(WINDOWS));

    // Digests distinguish Linux and Windows specializations.
    assert_ne!(linux.digest(), windows.digest());

    // Unknown target: fail-closed (no contract).
    let unknown = loaded.specialize_for_target(BoundsContracts::UNKNOWN_TARGET);
    assert!(unknown.contract("win_buf").is_none());

    // Re-specializing to a different target: fail-closed (no contract).
    let respec = windows.specialize_for_target(LINUX);
    assert!(respec.contract("win_buf").is_none());
}

#[test]
fn bounds_loader_supports_default_plus_platform_override_and_rejects_overlap() {
    let src = "module contract;
extern fn mk_buf(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(4, bytes);
};
[[quant #platform Windows]]
extern fn mk_buf(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
[[quant #platform Linux]]
extern fn linux_only(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";
    let loaded = load_bounds_contract_sources(&one("both.qv", src)).expect("loads");
    // Unspecialized sees only default `mk_buf`, never `linux_only`.
    assert!(loaded.contract("mk_buf").is_some());
    assert!(loaded.contract("linux_only").is_none());

    let linux = loaded.specialize_for_target(LINUX);
    assert!(linux.contract("mk_buf").is_some());
    assert!(linux.contract("linux_only").is_some());
    assert_eq!(linux.contract("mk_buf"), loaded.contract("mk_buf"));

    let windows = loaded.specialize_for_target(WINDOWS);
    assert!(windows.contract("mk_buf").is_some());
    assert!(windows.contract("linux_only").is_none());
    assert_ne!(windows.contract("mk_buf"), loaded.contract("mk_buf"));

    // Unknown target withdraws even the default for functions with a scoped variant.
    let unknown = loaded.specialize_for_target(BoundsContracts::UNKNOWN_TARGET);
    assert!(unknown.contract("mk_buf").is_none());
    assert!(unknown.contract("linux_only").is_none());

    // Overlapping scopes (Windows + LLP64) are rejected fail-closed.
    let overlap = "module contract;
[[quant #platform Windows]]
extern fn f(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
[[quant #platform LLP64]]
extern fn f(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(4, bytes);
};
";
    let err = load_bounds_contract_sources(&one("overlap.qv", overlap)).unwrap_err();
    assert!(err.contains("overlapping"), "unexpected error: {err}");
}

#[test]
fn bounds_for_bounds_filters_platform_scoped_null_only_declarations() {
    let src = "module contract;
[[quant #platform Windows]]
extern fn win_nonnull() -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result();
};
";
    let loaded = load_bounds_contract_sources(&one("win_null.qv", src)).expect("loads");
    assert!(
        loaded
            .specialize_for_target(WINDOWS)
            .contract("win_nonnull")
            .is_some()
    );
    let bounds_only = loaded.for_bounds();
    assert!(bounds_only.platform_functions().is_empty());
    assert!(
        bounds_only
            .specialize_for_target(WINDOWS)
            .contract("win_nonnull")
            .is_none()
    );
}

#[test]
fn array_bounds_loader_respects_platform_scope_and_rejects_overlap() {
    let src = "module contract;
#import std.contract.bounds;
[[quant #platform Windows]]
extern fn win_len(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..16;
    ensures normal resource_return_none();
};
[[quant #platform Linux]]
extern fn linux_len(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..8;
    ensures normal resource_return_none();
};
extern fn common_len(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..4;
    ensures normal resource_return_none();
};
[[quant #platform Windows]]
extern fn common_len(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..32;
    ensures normal resource_return_none();
};
";
    let table = load_array_bounds_contracts(&one("ab.qv", src)).expect("loads");
    // Unspecialized: only default `common_len`, neither scoped-only function.
    assert_eq!(table.ret_range_of("win_len"), None);
    assert_eq!(table.ret_range_of("linux_len"), None);
    assert_eq!(table.ret_range_of("common_len"), Some((0, 4)));

    // Linux: default `common_len`, `linux_len` active, `win_len` absent.
    let linux = table.specialize_for_target(LINUX);
    assert_eq!(linux.ret_range_of("win_len"), None);
    assert_eq!(linux.ret_range_of("linux_len"), Some((0, 8)));
    assert_eq!(linux.ret_range_of("common_len"), Some((0, 4)));

    // Windows: Windows override of `common_len`, `win_len` active, `linux_len` absent.
    let windows = table.specialize_for_target(WINDOWS);
    assert_eq!(windows.ret_range_of("win_len"), Some((0, 16)));
    assert_eq!(windows.ret_range_of("linux_len"), None);
    assert_eq!(windows.ret_range_of("common_len"), Some((0, 32)));

    // Unknown target: fail-closed.
    let unknown = table.specialize_for_target(ArrayBoundsContractTable::UNKNOWN_TARGET);
    assert_eq!(unknown.ret_range_of("win_len"), None);
    assert_eq!(unknown.ret_range_of("linux_len"), None);
    assert_eq!(unknown.ret_range_of("common_len"), None);

    // Overlapping scopes are rejected fail-closed.
    let overlap = "module contract;
[[quant #platform Windows]]
extern fn dup(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..4;
    ensures normal resource_return_none();
};
[[quant #platform LLP64]]
extern fn dup(n: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..8;
    ensures normal resource_return_none();
};
";
    let err = load_array_bounds_contracts(&one("overlap.qv", overlap)).unwrap_err();
    assert!(err.contains("overlapping"), "unexpected error: {err}");
}

#[test]
fn parallel_loader_respects_platform_scope_and_rejects_overlap() {
    let src = "module contract;
[[quant #platform Windows]]
extern fn win_lock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel lock #m;
};
[[quant #platform Linux]]
extern fn linux_lock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel lock #m;
};
";
    let table = load_parallel_contracts(&one("par.qv", src)).expect("loads");
    // Unspecialized: neither scoped lock is in force.
    assert!(table.functions.get("win_lock").is_none());
    assert!(table.functions.get("linux_lock").is_none());

    let linux = table.specialize_for_target(LINUX);
    assert!(linux.functions.get("win_lock").is_none());
    assert!(linux.functions.get("linux_lock").is_some());

    let windows = table.specialize_for_target(WINDOWS);
    assert!(windows.functions.get("win_lock").is_some());
    assert!(windows.functions.get("linux_lock").is_none());

    let unknown = table.specialize_for_target(ParallelContractTable::UNKNOWN_TARGET);
    assert!(unknown.functions.get("win_lock").is_none());
    assert!(unknown.functions.get("linux_lock").is_none());

    // Overlapping scopes are rejected fail-closed.
    let overlap = "module contract;
[[quant #platform Windows]]
extern fn dup_lock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel lock #m;
};
[[quant #platform LLP64]]
extern fn dup_lock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel unlock #m;
};
";
    let err = load_parallel_contracts(&one("overlap.qv", overlap)).unwrap_err();
    assert!(err.contains("overlapping"), "unexpected error: {err}");
}

#[test]
fn depends_on_loader_respects_platform_scope_and_rejects_overlap_and_cycles() {
    let src = "module contract;
[[quant #platform Windows]]
extern fn win_consumer(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on win_producer(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
[[quant #platform Linux]]
extern fn linux_consumer(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on linux_producer(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";
    let sources = one("dep.qv", src);
    let table = load_depends_on_contracts(&sources).expect("loads");
    // Unspecialized: neither scoped dependency is in force.
    assert!(table.get("win_consumer").is_none());
    assert!(table.get("linux_consumer").is_none());

    let linux = table.specialize_for_target(LINUX);
    assert!(linux.get("win_consumer").is_none());
    assert!(linux.get("linux_consumer").is_some());

    let windows = table.specialize_for_target(WINDOWS);
    assert!(windows.get("win_consumer").is_some());
    assert!(windows.get("linux_consumer").is_none());

    let unknown = table.specialize_for_target(DependsOnContractTable::UNKNOWN_TARGET);
    assert!(unknown.get("win_consumer").is_none());
    assert!(unknown.get("linux_consumer").is_none());

    // Overlapping scopes are rejected fail-closed.
    let overlap = "module contract;
[[quant #platform Windows]]
extern fn dup_dep(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on prod_a(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
[[quant #platform LLP64]]
extern fn dup_dep(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on prod_b(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";
    let overlap_sources = one("overlap.qv", overlap);
    let err = load_depends_on_contracts(&overlap_sources).unwrap_err();
    assert!(err.contains("overlapping"), "unexpected error: {err}");

    // Cycle introduced by a platform-scoped declaration is rejected at load time.
    let cycle = "module contract;
[[quant #platform Windows]]
extern fn cyc_a(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on cyc_b(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
[[quant #platform Windows]]
extern fn cyc_b(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on cyc_a(_) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";
    let cycle_sources = one("cycle.qv", cycle);
    let err = load_depends_on_contracts(&cycle_sources).unwrap_err();
    assert!(
        err.contains("depends-on-contract-cycle"),
        "unexpected error: {err}"
    );
}

#[test]
fn outer_loader_refuses_platform_scoped_declarations_fail_closed() {
    for scope in ["Windows", "Linux"] {
        let src = format!(
            "module contract;
[[quant #platform {scope}]]
extern fn plugin_load(cfg: ptr<mut, u8>) -> i32
contract {{
    requires outer_contract_v1;
    quant #outer [[contract]] test_plugin, #outer_code |-> #stores_none(#flb_core_owned);
    quant #outer where #cfg in #loaded [[runtime]] when #result == 0;
}};
"
        );
        let err = load_outer_contract_sources(&one("outer.qv", &src)).unwrap_err();
        assert!(
            err.contains("outer-platform-scope-unsupported"),
            "scope {scope} should be refused fail-closed, got: {err}"
        );
    }
}

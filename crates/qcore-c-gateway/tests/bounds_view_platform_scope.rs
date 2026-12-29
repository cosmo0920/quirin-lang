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

//! Card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**: dual-target (Linux & Windows)
//! end-to-end gateway controls proving that `[[quant #platform ...]]`
//! declarations in bounds, null-deref, array-bounds, and parallel passes
//! apply only under targets admitted by their scope.

use std::collections::BTreeMap;

use qcore_c_gateway::array_bounds::{
    RefinementVerdict, analyze_c_units_array_bounds_with_contracts,
};
use qcore_c_gateway::c_frontend_identity::CTargetTriple;
use qcore_c_gateway::index_extent::{analyze_bounds_c11, row_verdict};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption,
};
use qcore_c_gateway::null_deref::analyze_null_c11;
use qcore_c_gateway::parallel_race::{ParallelVerdict, analyze_c_units_parallel};
use qcore_contract::array_bounds_contract::load_array_bounds_contracts;
use qcore_contract::bounds_contract::load_bounds_contract_sources;
use qcore_contract::parallel_contract::load_parallel_contracts;
use qcore_core::index_extent::BoundsVerdict;
use qcore_schemas::contract::ResourceContracts;

const LINUX: &str = "x86_64-pc-linux-gnu";
const WINDOWS: &str = "x86_64-pc-windows-msvc";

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

fn unit_for_target<'a>(source: &'a str, triple: &str) -> C11TranslationUnit<'a> {
    C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        preprocessor_options: vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
            CTargetTriple::parse(triple).expect("valid triple"),
        ))],
        ..Default::default()
    }
}

#[test]
fn bounds_c11_windows_only_contract_discharges_windows_not_linux() {
    if !clang_available() {
        return;
    }
    let qv = "module contract;
[[quant #platform Windows]]
extern fn win_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "win_bounds.qv".to_owned(),
        qv.to_owned(),
    )]))
    .expect("loads");

    let c_src = "unsigned char *win_alloc(__SIZE_TYPE__ n);
unsigned char subject(void) {
    unsigned char *p = win_alloc(4);
    if (!p) return 0;
    return p[2];
}
";
    let win_report = analyze_bounds_c11(
        &unit_for_target(c_src, WINDOWS),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("windows analysis succeeds");
    assert_eq!(row_verdict(&win_report.functions[0]), BoundsVerdict::Safe);

    let linux_report = analyze_bounds_c11(
        &unit_for_target(c_src, LINUX),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("linux analysis succeeds");
    assert_eq!(
        row_verdict(&linux_report.functions[0]),
        BoundsVerdict::Unknown
    );
}

#[test]
fn bounds_c11_linux_only_contract_discharges_linux_not_windows() {
    if !clang_available() {
        return;
    }
    let qv = "module contract;
[[quant #platform Linux]]
extern fn linux_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "linux_bounds.qv".to_owned(),
        qv.to_owned(),
    )]))
    .expect("loads");

    let c_src = "unsigned char *linux_alloc(__SIZE_TYPE__ n);
unsigned char subject(void) {
    unsigned char *p = linux_alloc(4);
    if (!p) return 0;
    return p[2];
}
";
    let linux_report = analyze_bounds_c11(
        &unit_for_target(c_src, LINUX),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("linux analysis succeeds");
    assert_eq!(row_verdict(&linux_report.functions[0]), BoundsVerdict::Safe);

    let win_report = analyze_bounds_c11(
        &unit_for_target(c_src, WINDOWS),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("windows analysis succeeds");
    assert_eq!(
        row_verdict(&win_report.functions[0]),
        BoundsVerdict::Unknown
    );
}

#[test]
fn null_c11_windows_only_bounds_nonnull_result_discharges_windows_not_linux() {
    if !clang_available() {
        return;
    }
    let qv = "module contract;
[[quant #platform Windows]]
extern fn win_get() -> ptr<mut, i32>
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result();
};
";
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "win_null.qv".to_owned(),
        qv.to_owned(),
    )]))
    .expect("loads");

    let c_src = "int *win_get(void);
int subject(void) {
    int *p = win_get();
    return *p;
}
";
    let resource = ResourceContracts::default();

    let win_report = analyze_null_c11(
        &unit_for_target(c_src, WINDOWS),
        &["subject".to_owned()],
        &resource,
        &bounds,
    )
    .expect("windows null analysis succeeds");
    assert_eq!(win_report.functions[0].verdict, BoundsVerdict::Safe);

    let linux_report = analyze_null_c11(
        &unit_for_target(c_src, LINUX),
        &["subject".to_owned()],
        &resource,
        &bounds,
    )
    .expect("linux null analysis succeeds");
    assert_eq!(linux_report.functions[0].verdict, BoundsVerdict::Unknown);
}

#[test]
fn array_bounds_pass_windows_only_contract_discharges_windows_not_linux_or_unspecialized() {
    let qv = "module contract;
#import std.contract.bounds;
[[quant #platform Windows]]
extern fn win_idx(void_arg: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..3;
    ensures normal resource_return_none();
};
";
    let table =
        load_array_bounds_contracts(&BTreeMap::from([("ab.qv".to_owned(), qv.to_owned())]))
            .expect("loads");

    let c_src = "int win_idx(int x);
int subject(int x) {
    int arr[4];
    int i = win_idx(x);
    return arr[i];
}
";
    let units = vec![("fixture.c".to_owned(), c_src.to_owned())];

    // Unspecialized: fail-closed (Unknown).
    let unspec = analyze_c_units_array_bounds_with_contracts(&units, &table);
    assert_eq!(unspec.verdict, RefinementVerdict::Unknown);

    // Linux: fail-closed (Unknown).
    let linux =
        analyze_c_units_array_bounds_with_contracts(&units, &table.specialize_for_target(LINUX));
    assert_eq!(linux.verdict, RefinementVerdict::Unknown);

    // Windows: contract in force (Safe).
    let windows =
        analyze_c_units_array_bounds_with_contracts(&units, &table.specialize_for_target(WINDOWS));
    assert_eq!(windows.verdict, RefinementVerdict::Safe);
}

#[test]
fn parallel_pass_windows_only_spawn_contract_applies_on_windows_not_linux_or_unspecialized() {
    let qv = "module contract;
[[quant #platform Windows]]
extern fn win_spawn(entry: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel spawn #entry(#arg);
};
";
    let table =
        load_parallel_contracts(&BTreeMap::from([("par.qv".to_owned(), qv.to_owned())]))
            .expect("loads");

    let c_src = "struct S { int x; };
int win_spawn(void *(*fn)(void *), void *arg);
void *worker(void *arg) {
    struct S *s = (struct S *)arg;
    s->x = 1;
    return 0;
}
int main_fn(struct S *s) {
    win_spawn(worker, s);
    s->x = 2;
    return 0;
}
";
    let units = vec![("fixture.c".to_owned(), c_src.to_owned())];

    // Unspecialized: Windows-only spawn contract is not in force.
    let unspec = analyze_c_units_parallel(&units, &table);
    assert_eq!(unspec.worker_entries.len(), 0);
    assert_eq!(unspec.verdict, ParallelVerdict::Safe);

    // Linux: Windows-only spawn contract is not in force.
    let linux = analyze_c_units_parallel(&units, &table.specialize_for_target(LINUX));
    assert_eq!(linux.worker_entries.len(), 0);
    assert_eq!(linux.verdict, ParallelVerdict::Safe);

    // Windows: Windows-only spawn contract is in force and detects the race.
    let windows = analyze_c_units_parallel(&units, &table.specialize_for_target(WINDOWS));
    assert_eq!(windows.worker_entries.len(), 1);
    assert_eq!(windows.verdict, ParallelVerdict::Unsafe);
}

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

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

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

const WIN_BOUNDS_QV: &str = "module contract;
[[quant #platform Windows]]
extern fn win_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";

const LINUX_BOUNDS_QV: &str = "module contract;
[[quant #platform Linux]]
extern fn linux_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, bytes);
};
";

const WIN_NULL_QV: &str = "module contract;
[[quant #platform Windows]]
extern fn win_get() -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result();
};
";

const WIN_INDEX_QV: &str = "module contract;
#import std.contract.bounds;
[[quant #platform Windows]]
extern fn win_idx(void_arg: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #bounds ret_range 0..3;
    ensures normal resource_return_none();
};
";

const WIN_SPAWN_QV: &str = "module contract;
[[quant #platform Windows]]
extern fn win_spawn(entry: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel spawn #entry(#arg);
};
";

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

/// Reports one analysis to the lock replay.
fn pin(target: &str, source: &str, verdict: &str) {
    verdict_lock::record_running_case(&format!("// target: {target}\n{source}"), verdict, vec![]);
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
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "win_bounds.qv".to_owned(),
        WIN_BOUNDS_QV.to_owned(),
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
    pin(
        WINDOWS,
        c_src,
        &format!("{:?}", row_verdict(&win_report.functions[0])),
    );
    assert_eq!(row_verdict(&win_report.functions[0]), BoundsVerdict::Safe);

    let linux_report = analyze_bounds_c11(
        &unit_for_target(c_src, LINUX),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("linux analysis succeeds");
    pin(
        LINUX,
        c_src,
        &format!("{:?}", row_verdict(&linux_report.functions[0])),
    );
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
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "linux_bounds.qv".to_owned(),
        LINUX_BOUNDS_QV.to_owned(),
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
    pin(
        LINUX,
        c_src,
        &format!("{:?}", row_verdict(&linux_report.functions[0])),
    );
    assert_eq!(row_verdict(&linux_report.functions[0]), BoundsVerdict::Safe);

    let win_report = analyze_bounds_c11(
        &unit_for_target(c_src, WINDOWS),
        &["subject".to_owned()],
        &bounds,
    )
    .expect("windows analysis succeeds");
    pin(
        WINDOWS,
        c_src,
        &format!("{:?}", row_verdict(&win_report.functions[0])),
    );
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
    let bounds = load_bounds_contract_sources(&BTreeMap::from([(
        "win_null.qv".to_owned(),
        WIN_NULL_QV.to_owned(),
    )]))
    .expect("loads");

    let c_src = "unsigned char *win_get(void);
int subject(void) {
    unsigned char *p = win_get();
    return (int) *p;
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
    pin(WINDOWS, c_src, win_report.functions[0].verdict);
    assert_eq!(win_report.functions[0].verdict, "Safe");

    let linux_report = analyze_null_c11(
        &unit_for_target(c_src, LINUX),
        &["subject".to_owned()],
        &resource,
        &bounds,
    )
    .expect("linux null analysis succeeds");
    pin(LINUX, c_src, linux_report.functions[0].verdict);
    assert_eq!(linux_report.functions[0].verdict, "Unknown");
}

#[test]
fn array_bounds_pass_windows_only_contract_discharges_windows_not_linux_or_unspecialized() {
    let table = load_array_bounds_contracts(&BTreeMap::from([(
        "ab.qv".to_owned(),
        WIN_INDEX_QV.to_owned(),
    )]))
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
    pin("unspecialized", c_src, &format!("{:?}", unspec.verdict));
    assert_eq!(unspec.verdict, RefinementVerdict::Unknown);

    // Linux: fail-closed (Unknown).
    let linux =
        analyze_c_units_array_bounds_with_contracts(&units, &table.specialize_for_target(LINUX));
    pin(LINUX, c_src, &format!("{:?}", linux.verdict));
    assert_eq!(linux.verdict, RefinementVerdict::Unknown);

    // Windows: contract in force (Safe).
    let windows =
        analyze_c_units_array_bounds_with_contracts(&units, &table.specialize_for_target(WINDOWS));
    pin(WINDOWS, c_src, &format!("{:?}", windows.verdict));
    assert_eq!(windows.verdict, RefinementVerdict::Safe);
}

#[test]
fn parallel_pass_windows_only_spawn_contract_applies_on_windows_not_linux_or_unspecialized() {
    let table = load_parallel_contracts(&BTreeMap::from([(
        "par.qv".to_owned(),
        WIN_SPAWN_QV.to_owned(),
    )]))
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
    pin("unspecialized", c_src, &format!("{:?}", unspec.verdict));
    assert_eq!(unspec.verdict, ParallelVerdict::Safe);

    // Linux: Windows-only spawn contract is not in force.
    let linux = analyze_c_units_parallel(&units, &table.specialize_for_target(LINUX));
    assert_eq!(linux.worker_entries.len(), 0);
    pin(LINUX, c_src, &format!("{:?}", linux.verdict));
    assert_eq!(linux.verdict, ParallelVerdict::Safe);

    // Windows: Windows-only spawn contract is in force and detects the race.
    let windows = analyze_c_units_parallel(&units, &table.specialize_for_target(WINDOWS));
    assert_eq!(windows.worker_entries.len(), 1);
    pin(WINDOWS, c_src, &format!("{:?}", windows.verdict));
    assert_eq!(windows.verdict, ParallelVerdict::Unsafe);
}

/// Every case above, replayed and pinned by `locks/bounds_view_platform_scope.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bounds_view_platform_scope",
        "subject",
        "platform-scoped",
        &verdict_lock::canonical_contracts_sha256(&[
            ("win_bounds_qv", WIN_BOUNDS_QV),
            ("linux_bounds_qv", LINUX_BOUNDS_QV),
            ("win_null_qv", WIN_NULL_QV),
            ("win_index_qv", WIN_INDEX_QV),
            ("win_spawn_qv", WIN_SPAWN_QV),
        ]),
        &[
            (
                "bounds_c11_windows_only_contract_discharges_windows_not_linux",
                bounds_c11_windows_only_contract_discharges_windows_not_linux as fn(),
            ),
            (
                "bounds_c11_linux_only_contract_discharges_linux_not_windows",
                bounds_c11_linux_only_contract_discharges_linux_not_windows as fn(),
            ),
            (
                "null_c11_windows_only_bounds_nonnull_result_discharges_windows_not_linux",
                null_c11_windows_only_bounds_nonnull_result_discharges_windows_not_linux as fn(),
            ),
            (
                "array_bounds_pass_windows_only_contract_discharges_windows_not_linux_or_unspecialized",
                array_bounds_pass_windows_only_contract_discharges_windows_not_linux_or_unspecialized as fn(),
            ),
            (
                "parallel_pass_windows_only_spawn_contract_applies_on_windows_not_linux_or_unspecialized",
                parallel_pass_windows_only_spawn_contract_applies_on_windows_not_linux_or_unspecialized as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/bounds_view_platform_scope.verdicts.lock"
    ));
}

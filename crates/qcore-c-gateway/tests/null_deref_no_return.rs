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

//! Card RSCM-NO-RETURN-OUTSIDE-CUSTODY: `null_deref` reads
//! `resource_no_return()` from `ResourceContracts` rather than hardcoding
//! `abort`, `exit`, and `__assert_fail`, while keeping the non-contracted exit
//! boundary (`__builtin_trap`, `__builtin_unreachable`, `_exit`, etc.)
//! cleanly separated.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const LIBC_STDLIB: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
));

const BASE_RESOURCE: &str = "module contract;
extern fn nd_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
extern fn custom_fatal() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};
extern fn custom_log() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
extern fn custom_non_local() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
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

/// Reports one analysed function to the lock replay.
fn record_row(source: &str, row: &NullFunctionRow) {
    verdict_lock::record_running_case(
        &format!("// function: {}\n{source}", row.function),
        row.verdict,
        row.checks
            .iter()
            .map(|check| check.outcome.to_string())
            .collect(),
    );
}

fn run_subject(source: &str, resource: &ResourceContracts) -> NullFunctionRow {
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let row = analyze_null_c11(
        &unit,
        &["subject".to_owned()],
        resource,
        &BoundsContracts::default(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{source}"))
    .functions
    .remove(0);
    record_row(source, &row);
    row
}

#[test]
fn declared_resource_no_return_terminates_null_path() {
    if !clang_available() {
        return;
    }
    let resource = load_resource_contract_sources(&BTreeMap::from([(
        "custom.qv".to_owned(),
        BASE_RESOURCE.to_owned(),
    )]))
    .expect("custom contracts load");
    // Notice `custom_fatal` has NO `__attribute__((noreturn))` in C: its
    // no-return property comes solely from `resource_no_return()` in contracts.
    let source = "\
void *nd_alloc(__SIZE_TYPE__ n);
void custom_fatal(void);
int subject(void) {
    int *p = (int *)nd_alloc(sizeof(int));
    if (!p) {
        custom_fatal();
    }
    return *p;
}
";
    let row = run_subject(source, &resource);
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.checks.len(), 1, "{row:#?}");
    assert_eq!(row.checks[0].outcome, "proved", "{row:#?}");
}

#[test]
fn non_noreturn_and_non_local_exit_do_not_terminate_null_path() {
    if !clang_available() {
        return;
    }
    let resource = load_resource_contract_sources(&BTreeMap::from([(
        "custom.qv".to_owned(),
        BASE_RESOURCE.to_owned(),
    )]))
    .expect("custom contracts load");

    for callee in ["custom_log", "custom_non_local", "undeclared_exit"] {
        let source = format!(
            "\
void *nd_alloc(__SIZE_TYPE__ n);
void {callee}(void);
int subject(void) {{
    int *p = (int *)nd_alloc(sizeof(int));
    if (!p) {{
        {callee}();
    }}
    return *p;
}}
"
        );
        let row = run_subject(&source, &resource);
        assert_ne!(
            row.verdict, "Safe",
            "`{callee}` must not terminate the null path: {row:#?}"
        );
    }
}

#[test]
fn custom_no_return_requires_contract_and_boundary_builtins_remain() {
    if !clang_available() {
        return;
    }
    let empty_resource = load_resource_contract_sources(&BTreeMap::from([(
        "alloc_only.qv".to_owned(),
        "module contract;\n\
         extern fn nd_alloc(n: usize) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(n);\n\
             ensures normal resource_return_owned(nullable);\n\
         };\n"
            .to_owned(),
    )]))
    .expect("alloc-only contracts load");
    let with_stdlib = load_resource_contract_sources(&BTreeMap::from([
        ("custom.qv".to_owned(), BASE_RESOURCE.to_owned()),
        ("libc/stdlib.qv".to_owned(), LIBC_STDLIB.to_owned()),
    ]))
    .expect("base + stdlib contracts load");

    // `custom_fatal` without `resource_no_return()` in contracts must NOT
    // terminate (fail-closed); with `custom.qv` it terminates.
    let custom_source = "\
void *nd_alloc(__SIZE_TYPE__ n);
void custom_fatal(void);
int subject(void) {
    int *p = (int *)nd_alloc(sizeof(int));
    if (!p) {
        custom_fatal();
    }
    return *p;
}
";
    let row_without = run_subject(custom_source, &empty_resource);
    assert_ne!(
        row_without.verdict, "Safe",
        "`custom_fatal` without `resource_no_return()` must not terminate: {row_without:#?}"
    );
    let row_with = run_subject(custom_source, &with_stdlib);
    assert_eq!(
        row_with.verdict, "Safe",
        "`custom_fatal` with `resource_no_return()` must terminate: {row_with:#?}"
    );

    // `abort` with `libc/stdlib.qv` terminates.
    let abort_source = "\
void *nd_alloc(__SIZE_TYPE__ n);
void abort(void);
int subject(void) {
    int *p = (int *)nd_alloc(sizeof(int));
    if (!p) {
        abort();
    }
    return *p;
}
";
    let row_abort = run_subject(abort_source, &with_stdlib);
    assert_eq!(
        row_abort.verdict, "Safe",
        "`abort` with `libc/stdlib.qv` must terminate: {row_abort:#?}"
    );

    // Non-contracted exit boundary (`__builtin_trap`) terminates without any
    // contract declaration.
    let trap_source = "\
void *nd_alloc(__SIZE_TYPE__ n);
int subject(void) {
    int *p = (int *)nd_alloc(sizeof(int));
    if (!p) {
        __builtin_trap();
    }
    return *p;
}
";
    let row_trap = run_subject(trap_source, &empty_resource);
    assert_eq!(
        row_trap.verdict, "Safe",
        "`__builtin_trap` non-contracted exit boundary must terminate: {row_trap:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_deref_no_return.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_deref_no_return",
        "subject",
        "null_deref_no_return",
        &verdict_lock::canonical_contracts_sha256(&[
            ("base.qv", BASE_RESOURCE),
            ("libc/stdlib.qv", LIBC_STDLIB),
        ]),
        &[
            (
                "declared_resource_no_return_terminates_null_path",
                declared_resource_no_return_terminates_null_path as fn(),
            ),
            (
                "non_noreturn_and_non_local_exit_do_not_terminate_null_path",
                non_noreturn_and_non_local_exit_do_not_terminate_null_path as fn(),
            ),
            (
                "custom_no_return_requires_contract_and_boundary_builtins_remain",
                custom_no_return_requires_contract_and_boundary_builtins_remain as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/null_deref_no_return.verdicts.lock"));
}

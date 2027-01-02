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

//! Card **CG20-NUMERIC-CORPUS-CENSUS** (gateway rule 11q): conformance suite
//! for the fail-closed C integer arithmetic boundary (`c_numeric.rs` and
//! `c_numeric_obligations.rs`).
//!
//! Negative fail-closed controls (never certify `NumericVerdict::Safe`):
//! - unguarded signed addition `a + b` on arbitrary `int` (`SignedOverflow`
//!   remains `Open`);
//! - unguarded division `a / b` and modulo `a % b` on arbitrary `int`
//!   (`DivisionByZero` and `QuotientOverflow` remain `Open`);
//! - unguarded left shift `x << s` on arbitrary `int` (`ShiftCount`,
//!   `NegativeLeftShift`, and `SignedOverflow` remain `Open`);
//! - constant signed overflow (`2147483647 + 1`), constant division by zero
//!   (`1 / 0`), and constant invalid shift (`1 << 32`) mark their obligations
//!   `Violated` and yield `Unknown`.
//!
//! Positive controls (`NumericVerdict::Safe`):
//! - constant in-range integer arithmetic (`int x = 10 + 20; return x / 5;`)
//!   discharges all obligations and certifies `Safe`;
//! - direct constant expression (`return (10 + 20) / 5;`) and promoted
//!   unsigned-byte arithmetic (`unsigned char c; return c + 1;`) certify
//!   `Safe`.
//!
//! Every fixture is LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`) and checked under both LP64
//! (`x86_64-pc-linux-gnu`) and LLP64 (`x86_64-pc-windows-msvc`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::c_numeric::{Fault, Status};
use qcore_c_gateway::c_numeric_obligations::{
    FunctionNumeric, NumericTarget, NumericVerdict, analyze_numeric_obligations,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;

// LLP64-safe C prefix: uses `__SIZE_TYPE__` instead of plain `unsigned long`.
const PREFIX: &str = "typedef __SIZE_TYPE__ size_t;\n";

const TARGETS: [NumericTarget<'static>; 2] = [
    NumericTarget::Declared("x86_64-pc-linux-gnu"),
    NumericTarget::Declared("x86_64-pc-windows-msvc"),
];

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG20-NUMERIC-CORPUS-CENSUS test: {reason}");
            false
        }
    }
}

fn analyze_subject(body: &str, target: NumericTarget<'_>) -> FunctionNumeric {
    let source = format!("{PREFIX}{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let report = analyze_numeric_obligations(&unit, target)
        .unwrap_or_else(|error| panic!("numeric analysis failed for `{body}`: {error}"));
    let function = report
        .function("subject")
        .unwrap_or_else(|| panic!("no `subject` function in `{body}`"))
        .clone();
    verdict_lock::record_running_case(
        &format!("// target: {target:?}\n{source}"),
        &format!("{:?}", function.verdict),
        function.refused.clone(),
    );
    function
}

fn faults_with(function: &FunctionNumeric, status: Status) -> Vec<Fault> {
    function
        .with_status(status)
        .into_iter()
        .map(|(_, fault)| fault)
        .collect()
}

#[test]
fn unguarded_signed_addition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "int subject(int a, int b) { return a + b; }";
    for target in TARGETS {
        let f = analyze_subject(body, target);
        assert_ne!(f.verdict, NumericVerdict::Safe, "{target:?}: {f:?}");
        assert_eq!(f.verdict, NumericVerdict::Unknown, "{target:?}: {f:?}");
        assert_eq!(
            faults_with(&f, Status::Open),
            [Fault::SignedOverflow],
            "{target:?}: {f:?}"
        );
    }
}

#[test]
fn unguarded_division_and_modulo_stay_non_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "int subject(int a, int b) { return a / b; }",
        "int subject(int a, int b) { return a % b; }",
    ] {
        for target in TARGETS {
            let f = analyze_subject(body, target);
            assert_ne!(f.verdict, NumericVerdict::Safe, "{target:?}: {f:?}");
            assert_eq!(f.verdict, NumericVerdict::Unknown, "{target:?}: {f:?}");
            let open = faults_with(&f, Status::Open);
            assert!(
                open.contains(&Fault::DivisionByZero),
                "{target:?} missing DivisionByZero: {f:?}"
            );
            assert!(
                open.contains(&Fault::QuotientOverflow),
                "{target:?} missing QuotientOverflow: {f:?}"
            );
        }
    }
}

#[test]
fn unguarded_left_shift_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "int subject(int x, int s) { return x << s; }";
    for target in TARGETS {
        let f = analyze_subject(body, target);
        assert_ne!(f.verdict, NumericVerdict::Safe, "{target:?}: {f:?}");
        assert_eq!(f.verdict, NumericVerdict::Unknown, "{target:?}: {f:?}");
        let open = faults_with(&f, Status::Open);
        assert!(
            open.contains(&Fault::ShiftCount),
            "{target:?} missing ShiftCount: {f:?}"
        );
        assert!(
            open.contains(&Fault::NegativeLeftShift),
            "{target:?} missing NegativeLeftShift: {f:?}"
        );
        assert!(
            open.contains(&Fault::SignedOverflow),
            "{target:?} missing SignedOverflow: {f:?}"
        );
    }
}

#[test]
fn constant_signed_overflow_div_by_zero_and_invalid_shift_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "int subject(void) { return 2147483647 + 1; }",
            Fault::SignedOverflow,
        ),
        ("int subject(void) { return 1 / 0; }", Fault::DivisionByZero),
        ("int subject(void) { return 1 << 32; }", Fault::ShiftCount),
    ];
    for (body, expected_fault) in cases {
        for target in TARGETS {
            let f = analyze_subject(body, target);
            assert_ne!(f.verdict, NumericVerdict::Safe, "{target:?}: {f:?}");
            assert_eq!(f.verdict, NumericVerdict::Unknown, "{target:?}: {f:?}");
            assert!(
                faults_with(&f, Status::Violated).contains(&expected_fault),
                "{target:?} expected violated {expected_fault:?}: {f:?}"
            );
        }
    }
}

#[test]
fn constant_in_range_arithmetic_certifies_safe() {
    if !clang_available() {
        return;
    }
    let positive_cases = [
        "int subject(void) { int x = 10 + 20; return x / 5; }",
        "int subject(void) { return (10 + 20) / 5; }",
        "int subject(unsigned char c) { return c + 1; }",
    ];
    for body in positive_cases {
        for target in TARGETS {
            let f = analyze_subject(body, target);
            assert_eq!(f.verdict, NumericVerdict::Safe, "{target:?}: {f:?}");
            assert!(f.refused.is_empty(), "{target:?}: {f:?}");
            assert!(
                faults_with(&f, Status::Open).is_empty(),
                "{target:?}: {f:?}"
            );
            assert!(
                faults_with(&f, Status::Violated).is_empty(),
                "{target:?}: {f:?}"
            );
        }
    }
}

/// Every case above, replayed and pinned by
/// `locks/numeric_arithmetic_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "numeric_arithmetic_boundary",
        "subject",
        "numeric_arithmetic_boundary",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "unguarded_signed_addition_stays_non_safe",
                unguarded_signed_addition_stays_non_safe as fn(),
            ),
            (
                "unguarded_division_and_modulo_stay_non_safe",
                unguarded_division_and_modulo_stay_non_safe as fn(),
            ),
            (
                "unguarded_left_shift_stays_non_safe",
                unguarded_left_shift_stays_non_safe as fn(),
            ),
            (
                "constant_signed_overflow_div_by_zero_and_invalid_shift_stay_non_safe",
                constant_signed_overflow_div_by_zero_and_invalid_shift_stay_non_safe as fn(),
            ),
            (
                "constant_in_range_arithmetic_certifies_safe",
                constant_in_range_arithmetic_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/numeric_arithmetic_boundary.verdicts.lock"
    ));
}

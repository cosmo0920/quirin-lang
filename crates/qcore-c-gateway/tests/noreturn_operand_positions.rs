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

//! Card CG21-NORETURN-OPERAND-POSITIONS: statement-position vs. operand-position
//! declared no-return calls under gateway rules 11o and 15y.
//!
//! All synthetic C declarations are LLP64-safe (`__SIZE_TYPE__`, no plain
//! `long`, no `typedef enum`, no hosted `#include <stdlib.h>`) so every fixture
//! reads identically under LP64 Linux and LLP64 Windows MSVC.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;

// Synthetic trusted test contracts for CG21-NORETURN-OPERAND-POSITIONS.
const CONTRACTS: &str = "\
module contract;

extern fn x_maybe_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn x_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn x_abort() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};

extern fn x_abort_with(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};

extern fn x_abort_plain() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
    ensures normal resource_no_return();
};

extern fn x_nonlocal(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
    ensures normal resource_non_local_exit();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`, no
// `typedef enum`, no hosted headers.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ x_size_t;
void *x_maybe_alloc(x_size_t n);
void *x_alloc(void);
void x_free(void *p);
__attribute__((noreturn)) void x_abort(void);
__attribute__((noreturn)) void x_abort_with(void *p);
void x_abort_plain(void);
int x_nonlocal(void *p);
int x_opaque(void);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "noreturn_operand_positions.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("CG21-NORETURN-OPERAND-POSITIONS fixture contracts load")
}

#[allow(dead_code)]
#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    unsupported: Vec<String>,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run(source: &str) -> Run {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = match verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            let msg = format!("{error:?}");
            if msg.contains("certificate check failed") {
                return Run {
                    status: AnalysisStatus::Unknown,
                    unsupported: vec![msg.clone()],
                    diagnostics: vec![msg],
                };
            }
            panic!("fixture rejected by Clang: {error:?}\n{text}");
        }
    };
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("no summary for `subject`: {outcome:?}"));
    Run {
        status: result.status,
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    }
}

/// Statement-position no-return call (`if (!p) { x_abort(); } x_free(p);`)
/// ends the null branch cleanly (`Safe` with certificate recheck).
#[test]
fn statement_position_noreturn_guard_is_safe_with_certificate_recheck() {
    if !clang_available() {
        return;
    }
    let result = run(
        "void subject(x_size_t n) { void *p = x_maybe_alloc(n); if (!p) { x_abort(); } x_free(p); }",
    );
    assert!(result.safe(), "{result:?}");
}

/// Statement-position no-return call still checks its own actuals'
/// preconditions and refuses an unestablished declaration (no `noreturn`).
#[test]
fn statement_position_noreturn_checks_precondition_and_attribute() {
    if !clang_available() {
        return;
    }
    let use_after_free =
        run("void subject(void) { void *p = x_alloc(); x_free(p); x_abort_with(p); }");
    assert!(!use_after_free.safe(), "{use_after_free:?}");

    let unestablished = run(
        "void subject(x_size_t n) { void *p = x_maybe_alloc(n); if (!p) { x_abort_plain(); } x_free(p); }",
    );
    assert_eq!(
        unestablished.status,
        AnalysisStatus::Unknown,
        "{unestablished:?}"
    );
}

/// Ternary `?:` arm holding a no-return call never hides a leak on the
/// non-aborting arm and never promotes an unmodeled operand to `Safe`.
#[test]
fn ternary_operand_noreturn_is_sound_over_approximation() {
    if !clang_available() {
        return;
    }
    let leaking = run(
        "void subject(int c) { void *p = x_alloc(); int x = c ? (x_abort(), 0) : 1; (void)x; }",
    );
    assert!(!leaking.safe(), "must not hide leak: {leaking:?}");

    let unmodeled_opaque = run(
        "void subject(int c) { void *p = x_alloc(); int x = c ? (x_abort(), x_opaque()) : 1; (void)x; x_free(p); }",
    );
    assert!(
        !unmodeled_opaque.safe(),
        "must not promote unmodeled ternary operand to Safe: {unmodeled_opaque:?}"
    );

    let unestablished = run(
        "void subject(int c) { void *p = x_alloc(); int x = c ? (x_abort_plain(), 0) : 1; (void)x; x_free(p); }",
    );
    assert!(
        !unestablished.safe(),
        "must not promote unestablished no-return in ternary arm to Safe: {unestablished:?}"
    );
}

/// Logical `&&` / `||` operand holding a no-return call never hides a leak
/// and never promotes an unmodeled operand to `Safe`.
#[test]
fn logical_operand_noreturn_is_sound_over_approximation() {
    if !clang_available() {
        return;
    }
    let and_leaking =
        run("void subject(int c) { void *p = x_alloc(); int x = c && (x_abort(), 1); (void)x; }");
    assert!(
        !and_leaking.safe(),
        "must not hide leak in &&: {and_leaking:?}"
    );

    let or_leaking =
        run("void subject(int c) { void *p = x_alloc(); int x = c || (x_abort(), 1); (void)x; }");
    assert!(
        !or_leaking.safe(),
        "must not hide leak in ||: {or_leaking:?}"
    );

    let and_unmodeled = run(
        "void subject(int c) { void *p = x_alloc(); int x = c && (x_abort(), x_opaque()); (void)x; x_free(p); }",
    );
    assert!(
        !and_unmodeled.safe(),
        "must not promote unmodeled && operand to Safe: {and_unmodeled:?}"
    );

    let or_unmodeled = run(
        "void subject(int c) { void *p = x_alloc(); int x = c || (x_abort(), x_opaque()); (void)x; x_free(p); }",
    );
    assert!(
        !or_unmodeled.safe(),
        "must not promote unmodeled || operand to Safe: {or_unmodeled:?}"
    );
}

/// Comma operand holding a no-return call never hides a leak and never
/// promotes an unmodeled operand to `Safe`.
#[test]
fn comma_operand_noreturn_is_sound_over_approximation() {
    if !clang_available() {
        return;
    }
    let leaking = run(
        "void subject(int c) { void *p = x_alloc(); if (c) { int x = (x_abort(), 0); (void)x; } }",
    );
    assert!(
        !leaking.safe(),
        "must not hide leak across comma operand: {leaking:?}"
    );

    let unmodeled_opaque = run(
        "void subject(void) { void *p = x_alloc(); int x = (x_abort(), x_opaque()); (void)x; x_free(p); }",
    );
    assert!(
        !unmodeled_opaque.safe(),
        "must not promote unmodeled comma operand to Safe: {unmodeled_opaque:?}"
    );

    let unestablished = run(
        "void subject(void) { void *p = x_alloc(); int x = (x_abort_plain(), 0); (void)x; x_free(p); }",
    );
    assert!(
        !unestablished.safe(),
        "must not promote unestablished no-return comma operand to Safe: {unestablished:?}"
    );
}

/// Return operand holding a no-return call or non-local exit never hides a
/// leak and never promotes an unmodeled operand to `Safe`.
#[test]
fn return_operand_noreturn_is_sound_over_approximation() {
    if !clang_available() {
        return;
    }
    let leaking =
        run("int subject(int c) { void *p = x_alloc(); if (c) return (x_abort(), 0); return 1; }");
    assert!(
        !leaking.safe(),
        "must not hide leak in return operand: {leaking:?}"
    );

    let unmodeled_opaque = run(
        "int subject(int c) { void *p = x_alloc(); if (c) return (x_abort(), x_opaque()); x_free(p); return 1; }",
    );
    assert!(
        !unmodeled_opaque.safe(),
        "must not promote unmodeled return operand to Safe: {unmodeled_opaque:?}"
    );

    let nonlocal_return = run("int subject(void) { void *p = x_alloc(); return x_nonlocal(p); }");
    assert_eq!(
        nonlocal_return.status,
        AnalysisStatus::Unknown,
        "{nonlocal_return:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/noreturn_operand_positions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "noreturn_operand_positions",
        "subject",
        "noreturn_operand_positions",
        &verdict_lock::canonical_contracts_sha256(&[(
            "noreturn_operand_positions.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "statement_position_noreturn_guard_is_safe_with_certificate_recheck",
                statement_position_noreturn_guard_is_safe_with_certificate_recheck as fn(),
            ),
            (
                "statement_position_noreturn_checks_precondition_and_attribute",
                statement_position_noreturn_checks_precondition_and_attribute as fn(),
            ),
            (
                "ternary_operand_noreturn_is_sound_over_approximation",
                ternary_operand_noreturn_is_sound_over_approximation as fn(),
            ),
            (
                "logical_operand_noreturn_is_sound_over_approximation",
                logical_operand_noreturn_is_sound_over_approximation as fn(),
            ),
            (
                "comma_operand_noreturn_is_sound_over_approximation",
                comma_operand_noreturn_is_sound_over_approximation as fn(),
            ),
            (
                "return_operand_noreturn_is_sound_over_approximation",
                return_operand_noreturn_is_sound_over_approximation as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/noreturn_operand_positions.verdicts.lock"
    ));
}

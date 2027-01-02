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

//! Card CG08-CAST-AND-QUERY-RESIDUALS (gateway rule 11b): conformance boundary
//! between admitted value-preserving casts / constant type queries and the
//! cast/query residuals that rule 11b leaves refused fail-closed (`!safe()`).
//!
//! Positive controls (`Safe` with certificate recheck):
//! - Constant `sizeof(int)` and `_Alignof(int)`.
//! - Value-preserving scalar and object-pointer casts on borrowed and released
//!   calls.
//!
//! Negative fail-closed controls (`!safe()`):
//! - Pointer-to-integer cast of a tracked pointer (`(__SIZE_TYPE__)p`).
//! - Integer-to-pointer cast at a custody position (`(void *)(__SIZE_TYPE__)x`).
//! - VLA `sizeof(int[n])` (runtime-evaluated operand: call argument, effectful
//!   extent, `_Alignof(int[n])`, and `sizeof(*q)` for `int (*q)[n]`).
//! - Cast wrapping an uncontracted call (`(void *)uncontracted_ptr()`,
//!   `(int)uncontracted_int()`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string). Contracts are
//! synthetic trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Box { int a; void *p; };
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
void q_sink_int(int value);
void q_sink_size(size_t value);
void *uncontracted_ptr(void);
int uncontracted_int(void);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn q_sink_int(value: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};

extern fn q_sink_size(value: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "cast_and_query_residuals.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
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
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Positive controls: constant sizeof/_Alignof and value-preserving casts
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_constant_type_queries_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "size_t subject(void) { size_t s = sizeof(int); size_t a = _Alignof(int); return s + a; }",
        "void subject(void) { void *p = q_alloc(); q_sink_size(sizeof(int)); q_free(p); }",
        "void subject(void) { void *p = q_alloc(); size_t a = _Alignof(int); q_sink_size(a); q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn positive_controls_value_preserving_casts_on_borrowed_and_released_calls_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Value-preserving pointer cast on borrowed and released calls.
        "void subject(void) { struct Box *b = q_alloc(); q_observe((void *)b); q_free((void *)b); }",
        "void subject(void) { void *p = q_alloc(); unsigned char *c = (unsigned char *)p; q_observe((void *)c); q_free(c); }",
        "void subject(void) { struct Box *b = q_alloc(); q_free((char *)b); }",
        // Value-preserving scalar cast.
        "void subject(int n) { int m = (int)n; q_sink_int(m); }",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: pointer-to-integer, integer-to-pointer,
// VLA sizeof/alignof, and cast wrapping an uncontracted call
// ---------------------------------------------------------------------------

#[test]
fn pointer_to_integer_cast_of_tracked_pointer_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p = q_alloc(); size_t v = (__SIZE_TYPE__)p; void *q = (void *)v; q_free(q); }",
        "size_t subject(void) { void *p = q_alloc(); return (__SIZE_TYPE__)p; }",
        "void subject(struct Box *b) { void *p = q_alloc(); b->a = (int)(__SIZE_TYPE__)p; q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn integer_to_pointer_cast_at_custody_position_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(size_t x) { void *p = (void *)(__SIZE_TYPE__)x; q_free(p); }",
        "void subject(int x) { void *p = (void *)(__SIZE_TYPE__)x; q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn vla_sizeof_and_alignof_runtime_evaluated_operands_stay_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        // Effectful VLA sizeof(int[n++]) as a call actual (requires unevaluated operand).
        "void subject(int n) { void *p = q_alloc(); q_sink_size(sizeof(int[n++])); q_free(p); }",
        // VLA sizeof(int[n++]) with an effectful runtime-evaluated extent.
        "size_t subject(int n) { size_t z = sizeof(int[n++]); return z; }",
        // VLA sizeof with an uncontracted call in the extent.
        "size_t subject(void) { size_t z = sizeof(int[uncontracted_int()]); return z; }",
        // VLA sizeof with a release inside the extent expression.
        "void subject(int n) { void *p = q_alloc(); size_t z = sizeof(int[(q_free(p), n)]); q_sink_size(z); }",
        // VLA _Alignof(int[n]) is refused by query_operand.
        "size_t subject(int n) { size_t a = _Alignof(int[n]); return a; }",
        // VLA expression operand other than a plain name (`sizeof(*q)` for `int (*q)[n]`).
        "size_t subject(int n, int (*q)[n]) { return sizeof(*q); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn cast_wrapping_uncontracted_call_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p = (void *)uncontracted_ptr(); q_observe(p); }",
        "int subject(void) { return (int)uncontracted_int(); }",
        "void subject(void) { void *p = q_alloc(); q_sink_int((int)uncontracted_int()); q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/cast_and_query_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "cast_and_query_residuals",
        "subject",
        "cast_and_query_residuals",
        &verdict_lock::canonical_contracts_sha256(&[(
            "cast_and_query_residuals.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "positive_controls_constant_type_queries_certify_safe",
                positive_controls_constant_type_queries_certify_safe as fn(),
            ),
            (
                "positive_controls_value_preserving_casts_on_borrowed_and_released_calls_certify_safe",
                positive_controls_value_preserving_casts_on_borrowed_and_released_calls_certify_safe
                    as fn(),
            ),
            (
                "pointer_to_integer_cast_of_tracked_pointer_stays_refused",
                pointer_to_integer_cast_of_tracked_pointer_stays_refused as fn(),
            ),
            (
                "integer_to_pointer_cast_at_custody_position_stays_refused",
                integer_to_pointer_cast_at_custody_position_stays_refused as fn(),
            ),
            (
                "vla_sizeof_and_alignof_runtime_evaluated_operands_stay_refused",
                vla_sizeof_and_alignof_runtime_evaluated_operands_stay_refused as fn(),
            ),
            (
                "cast_wrapping_uncontracted_call_stays_refused",
                cast_wrapping_uncontracted_call_stays_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/cast_and_query_residuals.verdicts.lock"));
}

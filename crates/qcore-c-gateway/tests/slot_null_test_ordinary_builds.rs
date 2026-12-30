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

//! Card **SLOT-NULL-TEST-ORDINARY-BUILDS**: null-test refinement of an `Out`
//! slot (`*NAME`) in ordinary builds, with deref premise recording and
//! fail-closed controls for non-`Out` formals, uninitialized slots, leaks,
//! double releases, and reassigned/aliased/address-taken slot pointers.

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// Analyze `source` (with `DECLARATIONS`) for function `subject` under the
/// CG00 contracts extended with `extra_contract`.
fn g_with_contract(source: &str, extra_contract: &str) -> G {
    let mut sources = contract_sources();
    sources.insert("slot_null_test.qcore".to_owned(), extra_contract.to_owned());
    let loaded = load_resource_contract_sources(&sources).expect("extra contract loads");
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &loaded,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let Some(result) = summary_of(&outcome).and_then(|summary| summary.functions.get("subject"))
    else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("a decided unit without `subject`: {other:?}"),
        };
        return G {
            status: AnalysisStatus::Unknown,
            diagnostics: vec![NOT_PROJECTED.to_owned(), reason],
            unsupported: vec![],
            calls: vec![],
            null_premises: vec![],
        };
    };
    G {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
        calls: vec![],
        null_premises: result
            .null_premises
            .iter()
            .map(|premise| premise.variable.clone())
            .collect(),
    }
}

const OUT_NULLABLE_CONTRACT: &str = "\
module contract;
extern fn subject(out: ptr<mut, ptr<mut, u8>>, fail: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nullable);
    ensures normal resource_borrowed(fail);
    ensures normal resource_return_none();
};
";

const OUT_NONNULL_CONTRACT: &str = "\
module contract;
extern fn subject(out: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nonnull);
    ensures normal resource_return_none();
};
";

const OUT_TWO_FORMALS_CONTRACT: &str = "\
module contract;
extern fn subject(out: ptr<mut, ptr<mut, u8>>, other: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nonnull);
    ensures normal resource_borrowed(other);
    ensures normal resource_return_none();
};
";

const BORROWED_SLOT_CONTRACT: &str = "\
module contract;
extern fn subject(p: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

/// Positive: an every-exit declared `Out` body testing `if (*out)`, `if (!*out)`,
/// `if (*out == 0)` / `if (*out != 0)` after writing `*out` refines cleanly,
/// discharges as `Safe`, and records the slot-pointer deref premise for `out`.
#[test]
fn declared_out_slot_null_tests_discharge_and_record_deref_premise() {
    if !clang_available() {
        return;
    }
    for body in [
        "int subject(void **out, int fail) { \
           *out = q_maybe_alloc(); \
           if (!*out) return -1; \
           if (fail) { q_free(*out); *out = 0; return -1; } \
           return 0; \
         }",
        "int subject(void **out, int fail) { \
           *out = q_maybe_alloc(); \
           if (*out == 0) return -1; \
           if (fail) { q_free(*out); *out = 0; return -1; } \
           return 0; \
         }",
        "int subject(void **out, int fail) { \
           *out = 0; \
           if (!fail) { *out = q_maybe_alloc(); } \
           if (*out) { if (fail) { q_free(*out); *out = 0; return -1; } } \
           return 0; \
         }",
        "int subject(void **out, int fail) { \
           *out = q_maybe_alloc(); \
           if (*out != 0) { if (fail) { q_free(*out); *out = 0; return -1; } return 0; } \
           return -1; \
         }",
    ] {
        let run = g_with_contract(body, OUT_NULLABLE_CONTRACT);
        assert!(run.safe(), "{body}: {run:?}");
        assert!(
            run.null_premises.iter().any(|v| v == "out"),
            "expected deref premise for `out` in {body}: {run:?}"
        );
    }
}

/// Positive: W4 summary inference (no declared contract on `subject`) discovers
/// `Out { nullable: true }` for an every-exit `Out` body that tests `*out` after
/// writing it, discharges as `Safe`, and records the deref premise.
#[test]
fn inferred_out_slot_null_test_discharges_and_records_deref_premise() {
    if !clang_available() {
        return;
    }
    let run = g("int subject(void **out, int fail) { \
        *out = q_maybe_alloc(); \
        if (!*out) return -1; \
        if (fail) { q_free(*out); *out = 0; return -1; } \
        return 0; \
    }");
    assert!(run.safe(), "{run:?}");
    assert!(
        run.null_premises.iter().any(|v| v == "out"),
        "expected deref premise for `out`: {run:?}"
    );
}

/// Negative control: a non-`Out` (borrowed or released) formal testing `if (*p)`
/// is never eligible and stays `Unknown`.
#[test]
fn non_out_formal_slot_test_stays_unknown() {
    if !clang_available() {
        return;
    }
    let borrowed = g_with_contract(
        "void subject(void **p) { if (*p) { q_observe(*p); } }",
        BORROWED_SLOT_CONTRACT,
    );
    assert!(borrowed.unknown(), "{borrowed:?}");

    let undeclared = g("void subject(void **p) { if (*p) { cg_sink(1); } }");
    assert!(undeclared.unknown(), "{undeclared:?}");
}

/// Negative control: an `Out` slot tested before being written (uninitialized
/// caller memory) or written on only one branch before testing stays `Unknown`
/// (never `Safe`).
#[test]
fn uninitialized_or_partially_written_out_slot_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Tested before any write to `*out`, even though every exit writes `*out`.
    let before_write = g_with_contract(
        "void subject(void **out) { \
           if (*out) { *out = q_alloc(); return; } \
           *out = q_alloc(); \
         }",
        OUT_NONNULL_CONTRACT,
    );
    assert!(
        before_write.unknown() && before_write.has("UnknownAlias"),
        "{before_write:?}"
    );

    // Written on only one branch, then tested at the join.
    let partial_write = g_with_contract(
        "int subject(void **out, int fail) { \
           if (!fail) { *out = q_alloc(); } \
           if (*out) { q_free(*out); *out = 0; } \
           return 0; \
         }",
        OUT_NULLABLE_CONTRACT,
    );
    assert!(partial_write.unknown(), "{partial_write:?}");
}

/// Negative control: an `Out` slot leaked on a branch or double-freed stays
/// `Unsafe` (never `Safe`).
#[test]
fn leaked_or_double_freed_out_slot_stays_unsafe() {
    if !clang_available() {
        return;
    }
    // Overwriting a live non-null `*out` leaks the first allocation.
    let leaked = g_with_contract(
        "int subject(void **out, int fail) { \
           *out = q_maybe_alloc(); \
           if (*out) { *out = q_alloc(); } \
           return fail; \
         }",
        OUT_NULLABLE_CONTRACT,
    );
    assert!(leaked.unsafe_() && leaked.has("Leak"), "{leaked:?}");

    // Freeing `*out` twice on the non-null branch is a DoubleRelease.
    let double_freed = g_with_contract(
        "int subject(void **out, int fail) { \
           *out = q_maybe_alloc(); \
           if (*out) { q_free(*out); q_free(*out); *out = 0; } \
           return fail; \
         }",
        OUT_NULLABLE_CONTRACT,
    );
    assert!(
        double_freed.unsafe_() && double_freed.has("DoubleRelease"),
        "{double_freed:?}"
    );
}

/// Negative control: a reassigned, aliased, or address-taken slot pointer
/// stays `Unknown` (never `Safe`).
#[test]
fn reassigned_aliased_or_addressed_slot_pointer_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Reassigned slot pointer (`out = other`).
    let reassigned = g_with_contract(
        "void subject(void **out, void **other) { \
           *out = q_alloc(); \
           out = other; \
           if (*out) { cg_sink(1); } \
         }",
        OUT_TWO_FORMALS_CONTRACT,
    );
    assert!(reassigned.unknown(), "{reassigned:?}");

    // Aliased slot pointer (`void **alias = out`).
    let aliased_decl = g_with_contract(
        "void subject(void **out) { \
           void **alias = out; \
           *out = q_alloc(); \
           if (*out) { cg_sink(1); } \
           (void)alias; \
         }",
        OUT_NONNULL_CONTRACT,
    );
    assert!(aliased_decl.unknown(), "{aliased_decl:?}");

    // Address-taken slot pointer (`&out`).
    let address_taken = g_with_contract(
        "void subject(void **out) { \
           void ***pp = &out; \
           *out = q_alloc(); \
           if (*out) { cg_sink(1); } \
           (void)pp; \
         }",
        OUT_NONNULL_CONTRACT,
    );
    assert!(address_taken.unknown(), "{address_taken:?}");
}

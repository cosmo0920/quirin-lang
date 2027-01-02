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

//! Card W43-INDEX-TRAVERSAL-ACCUSING-UNEXERCISED-IN-CORPUS — accusing-arm
//! conformance suite for stepped pointers (`InvalidRelease` and
//! `UseAfterRelease`).
//!
//! Exercises both accusing arms of W43-INDEX-TRAVERSAL with attributed leaves,
//! safe controls, and fail-closed negative controls:
//! - `InvalidRelease`: freeing a forward-stepped pointer (`p = base; p++;
//!   x_free(p);`, `p = base + 1; x_free(p);`, loop-stepped `p += 1` from a
//!   forward-stepped start) -> `Unsafe` (`invalid_release`) with attributed
//!   acquisition and violation lines;
//! - `UseAfterRelease`: freeing `base` then dereferencing/reading/branching on
//!   stepped `p` (`*p`, `if (*p)`, `p[0]`), storing through stepped `p`,
//!   branch-joined partial release of `base`, or passing stepped `p` to a
//!   borrowed callee (`x_note(p)`) or release (`x_free(p)`) -> `Unsafe`
//!   (`use_after_release`) with attributed leaves;
//! - Safe controls: walking a stepped copy while `base` is live, passing it to
//!   a borrowed callee, then freeing `base` (and re-allocation after free) ->
//!   `Safe`;
//! - Fail-closed negative controls: stepped pointer that may still be at
//!   `base` (conditional step `if (c) p++;`, loop starting at `base`, backward
//!   step `p--`, variable offset `p = base + k`) handed to release ->
//!   `Unknown` (refused, never falsely accused).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, `unsigned long long`, no
//! plain `long` at contract positions, no `typedef enum`). Each test function
//! is placed in its own `source` string. The synthetic `x_*` contracts promote
//! nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`, no
// `typedef enum`.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
char *x_fresh(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void x_note(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_accusing_arm.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent index-traversal accusing-arm test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> UnrestrictedLegacyResult {
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn outcome(source: &str) -> (&'static str, Vec<LegacyDiagnostic>, Vec<String>) {
    let result = analyze(source);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let diagnostics = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .clone();
    let mut keys = diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => {
                "kind_mismatched_release".to_owned()
            }
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_close".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, diagnostics, keys)
}

fn assert_invalid_release(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics, keys) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "{label}: forward-stepped release must report Unsafe, got {status} with {keys:?}\n{source}"
    );
    let accused: Vec<_> = diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            LegacyDiagnosticKind::InvalidRelease { acquisition_line } => {
                Some((d.line, acquisition_line))
            }
            _ => None,
        })
        .collect();
    assert!(
        !accused.is_empty(),
        "{label}: expected `InvalidRelease` diagnostic, got {keys:?}\n{source}"
    );
    for (line, acq_line) in accused {
        assert!(
            acq_line > 0 && line > acq_line,
            "{label}: expected attributed leaf (line={line} > acquisition_line={acq_line} > 0)\n{source}"
        );
    }
}

fn assert_use_after_release(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, diagnostics, keys) = outcome(&source);
    assert_eq!(
        status, "Unsafe",
        "{label}: stepped use after base release must report Unsafe, got {status} with {keys:?}\n{source}"
    );
    let accused: Vec<_> = diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            LegacyDiagnosticKind::UseAfterRelease { acquisition_line } => {
                Some((d.line, acquisition_line))
            }
            _ => None,
        })
        .collect();
    assert!(
        !accused.is_empty(),
        "{label}: expected `UseAfterRelease` diagnostic, got {keys:?}\n{source}"
    );
    for (line, acq_line) in accused {
        assert!(
            acq_line > 0 && line > acq_line,
            "{label}: expected attributed leaf (line={line} > acquisition_line={acq_line} > 0)\n{source}"
        );
    }
}

fn assert_safe(label: &str, body: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, _diagnostics, keys) = outcome(&source);
    assert_eq!(
        (status, keys),
        ("Safe", Vec::<String>::new()),
        "{label}: safe stepped-pointer control must certify Safe with no diagnostics\n{source}"
    );
}

fn assert_refused_not_accused(label: &str, body: &str, expected_alias: &str) {
    if !clang_available() {
        return;
    }
    let source = format!("{DECLARATIONS}\n{body}");
    let (status, _diagnostics, keys) = outcome(&source);
    assert_eq!(
        status, "Unknown",
        "{label}: fail-closed control must stay Unknown, got {status} with {keys:?}\n{source}"
    );
    assert!(
        !keys
            .iter()
            .any(|k| k == "invalid_release" || k == "use_after_release"),
        "{label}: must not falsely accuse, got {keys:?}\n{source}"
    );
    assert!(
        keys.iter().any(|k| k == expected_alias),
        "{label}: expected `{expected_alias}`, got {keys:?}\n{source}"
    );
}

// -- InvalidRelease accusing arm ----------------------------------------------

#[test]
fn release_of_post_incremented_copy_accuses_invalid_release() {
    assert_invalid_release(
        "`p = base; p++; x_free(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            p++;\n\
            x_free(p);\n\
         }",
    );
}

#[test]
fn release_of_pre_incremented_copy_accuses_invalid_release() {
    assert_invalid_release(
        "`p = base; ++p; x_free(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            ++p;\n\
            x_free(p);\n\
            x_free(base);\n\
         }",
    );
}

#[test]
fn release_of_forward_offset_pointer_accuses_invalid_release() {
    assert_invalid_release(
        "`p = base + 1; x_free(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(p);\n\
         }",
    );
}

#[test]
fn release_of_loop_stepped_forward_pointer_accuses_invalid_release() {
    assert_invalid_release(
        "`p = base + 1; while (*p) { p += 1; } x_free(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(32);\n\
            p = base + 1;\n\
            while (*p) {\n\
                p += 1;\n\
            }\n\
            x_free(p);\n\
         }",
    );
}

#[test]
fn release_of_compound_plus_stepped_pointer_accuses_invalid_release() {
    assert_invalid_release(
        "`p = base; p += 1; x_free(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            p += 1;\n\
            x_free(p);\n\
         }",
    );
}

// -- UseAfterRelease accusing arm ---------------------------------------------

#[test]
fn dereference_read_of_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; x_free(base); v = *p;`",
        "int w(void) {\n\
            char *base;\n\
            char *p;\n\
            int v;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            v = *p;\n\
            return v;\n\
         }",
    );
}

#[test]
fn condition_read_of_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base; p++; x_free(base); if (*p) { ... }`",
        "int w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            p++;\n\
            x_free(base);\n\
            if (*p) {\n\
                return 1;\n\
            }\n\
            return 0;\n\
         }",
    );
}

#[test]
fn subscript_read_of_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; x_free(base); v = p[0];`",
        "int w(void) {\n\
            char *base;\n\
            char *p;\n\
            int v;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            v = p[0];\n\
            return v;\n\
         }",
    );
}

#[test]
fn store_through_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; x_free(base); *p = 0;`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            *p = 0;\n\
         }",
    );
}

#[test]
fn borrowed_callee_with_forward_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; x_free(base); x_note(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            x_note(p);\n\
         }",
    );
}

#[test]
fn borrowed_callee_with_loop_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`for (p = base; *p; p++) {} x_free(base); x_note(p);`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            for (p = base; *p; p++) {\n\
            }\n\
            x_free(base);\n\
            x_note(p);\n\
         }",
    );
}

#[test]
fn branch_joined_partial_release_of_base_before_stepped_read_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; if (c) { x_free(base); } v = *p;`",
        "int w(int c) {\n\
            char *base;\n\
            char *p;\n\
            int v;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            if (c) {\n\
                x_free(base);\n\
            }\n\
            v = *p;\n\
            return v;\n\
         }",
    );
}

#[test]
fn release_of_stepped_pointer_after_base_free_accuses_use_after_release() {
    assert_use_after_release(
        "`p = base + 1; x_free(base); x_free(p);` reports UseAfterRelease",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            x_free(p);\n\
         }",
    );
}

// -- Safe controls ------------------------------------------------------------

#[test]
fn walking_stepped_copy_while_base_live_then_freeing_base_is_safe() {
    assert_safe(
        "walk with `p++` and read `*p` while `base` is live, then `x_free(base)`",
        "int w(void) {\n\
            char *base;\n\
            char *p;\n\
            int v;\n\
            v = 0;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            while (*p) {\n\
                v = p[0];\n\
                p++;\n\
            }\n\
            x_free(base);\n\
            return v;\n\
         }",
    );
}

#[test]
fn borrowed_callee_on_stepped_copy_while_base_live_then_freeing_base_is_safe() {
    assert_safe(
        "forward-stepped `p` passed to borrowed `x_note(p)` while `base` is live",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            if (*p) {\n\
                x_note(p);\n\
            }\n\
            x_free(base);\n\
         }",
    );
}

#[test]
fn reallocated_base_with_fresh_stepped_copy_is_safe() {
    assert_safe(
        "free `base`, re-allocate `base`, step fresh `p`, read `*p`, free `base`",
        "int w(void) {\n\
            char *base;\n\
            char *p;\n\
            int v;\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            x_free(base);\n\
            base = x_fresh(16);\n\
            p = base + 1;\n\
            v = *p;\n\
            x_free(base);\n\
            return v;\n\
         }",
    );
}

// -- Fail-closed negative controls --------------------------------------------

#[test]
fn conditional_step_handed_to_release_refuses_without_accusing() {
    assert_refused_not_accused(
        "`p = base; if (c) { p++; } x_free(p);` may still be at `base`",
        "void w(int c) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base;\n\
            if (c) {\n\
                p++;\n\
            }\n\
            x_free(p);\n\
         }",
        "unknown_alias:p",
    );
}

#[test]
fn loop_starting_at_base_handed_to_release_refuses_without_accusing() {
    assert_refused_not_accused(
        "`for (p = base; *p; p++) {} x_free(p);` may exit after 0 iterations",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            for (p = base; *p; p++) {\n\
            }\n\
            x_free(p);\n\
         }",
        "unknown_alias:p",
    );
}

#[test]
fn backward_step_handed_to_release_refuses_without_accusing() {
    assert_refused_not_accused(
        "`p = base + 2; p--; x_free(p);` may return to `base`",
        "void w(void) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + 2;\n\
            p--;\n\
            x_free(p);\n\
         }",
        "unknown_alias:p",
    );
}

#[test]
fn variable_offset_step_handed_to_release_refuses_without_accusing() {
    assert_refused_not_accused(
        "`p = base + k; x_free(p);` where `k` may be 0",
        "void w(__SIZE_TYPE__ k) {\n\
            char *base;\n\
            char *p;\n\
            base = x_fresh(16);\n\
            p = base + k;\n\
            x_free(p);\n\
         }",
        "unknown_alias:p",
    );
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_accusing_arm.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("index_traversal_accusing_arm","w","index_traversal_accusing_arm",&verdict_lock::canonical_contracts_sha256(&[("index_traversal_accusing_arm.qcore", CONTRACTS)]),&[("release_of_post_incremented_copy_accuses_invalid_release", release_of_post_incremented_copy_accuses_invalid_release as fn()),("release_of_pre_incremented_copy_accuses_invalid_release", release_of_pre_incremented_copy_accuses_invalid_release as fn()),("release_of_forward_offset_pointer_accuses_invalid_release", release_of_forward_offset_pointer_accuses_invalid_release as fn()),("release_of_loop_stepped_forward_pointer_accuses_invalid_release", release_of_loop_stepped_forward_pointer_accuses_invalid_release as fn()),("release_of_compound_plus_stepped_pointer_accuses_invalid_release", release_of_compound_plus_stepped_pointer_accuses_invalid_release as fn()),("dereference_read_of_stepped_pointer_after_base_free_accuses_use_after_release", dereference_read_of_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("condition_read_of_stepped_pointer_after_base_free_accuses_use_after_release", condition_read_of_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("subscript_read_of_stepped_pointer_after_base_free_accuses_use_after_release", subscript_read_of_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("store_through_stepped_pointer_after_base_free_accuses_use_after_release", store_through_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("borrowed_callee_with_forward_stepped_pointer_after_base_free_accuses_use_after_release", borrowed_callee_with_forward_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("borrowed_callee_with_loop_stepped_pointer_after_base_free_accuses_use_after_release", borrowed_callee_with_loop_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("branch_joined_partial_release_of_base_before_stepped_read_accuses_use_after_release", branch_joined_partial_release_of_base_before_stepped_read_accuses_use_after_release as fn()),("release_of_stepped_pointer_after_base_free_accuses_use_after_release", release_of_stepped_pointer_after_base_free_accuses_use_after_release as fn()),("walking_stepped_copy_while_base_live_then_freeing_base_is_safe", walking_stepped_copy_while_base_live_then_freeing_base_is_safe as fn()),("borrowed_callee_on_stepped_copy_while_base_live_then_freeing_base_is_safe", borrowed_callee_on_stepped_copy_while_base_live_then_freeing_base_is_safe as fn()),("reallocated_base_with_fresh_stepped_copy_is_safe", reallocated_base_with_fresh_stepped_copy_is_safe as fn()),("conditional_step_handed_to_release_refuses_without_accusing", conditional_step_handed_to_release_refuses_without_accusing as fn()),("loop_starting_at_base_handed_to_release_refuses_without_accusing", loop_starting_at_base_handed_to_release_refuses_without_accusing as fn()),("backward_step_handed_to_release_refuses_without_accusing", backward_step_handed_to_release_refuses_without_accusing as fn()),("variable_offset_step_handed_to_release_refuses_without_accusing", variable_offset_step_handed_to_release_refuses_without_accusing as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_accusing_arm.verdicts.lock"
    ));
}

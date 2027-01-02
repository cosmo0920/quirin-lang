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

//! Card **CG10-TYPED-PLACE-RESIDUALS** (gateway rules 10t / 10v / 78):
//! conformance suite for the fail-closed boundary on refused typed-place
//! shapes and root identity (`typed_place.rs` / `typed_access_path.rs`):
//!
//! Negative fail-closed controls (`!safe()`):
//! - pointer-array element dereference writes (`arr[i]->a = 1;`, `(*arr)->a = 1;`)
//!   on a tracked `struct S **arr` (`Decision::ElementPlace`);
//! - deeper multi-hop pointer places (`s->in.next->a = 1;`, `s->links[i]->a = 1;`)
//!   on a tracked `struct S *s` (`Decision::DeeperPlace`);
//! - refused pointer-arithmetic place writes (`(*(s + i)).next->a = 1;`,
//!   `(s + i)->next->a = 1;`, `(*(arr + i))->a = 1;`, cast-in-offset
//!   `((struct S *)((char *)s + i))->a = 1;`, pointer-arithmetic pointer stores
//!   `(s + i)->next = 0;`, and offset nesting exceeding `MAX_OFFSET_DEPTH`);
//! - double-pointer element stores (`pp[i] = q_alloc();` on `void **` / `struct S **`);
//! - places rooted at a freed tracked pointer
//!   (`struct S *s = q_alloc(); q_free(s); s->in.x = 1;`);
//! - array-root places outside admitted bounds (file-scope / block-static array
//!   writes) and shadowed root identity (`Refusal::Identity`).
//!
//! Positive controls (`safe()` + certificate recheck):
//! - direct member write (`s->a = 1;`) and nested value-member write
//!   (`s->in.x = 1;`) on an untracked formal `struct S *s`, and on a live
//!   tracked pointer `struct S *s = q_alloc(); ... q_free(s);`.
//!
//! Every fixture is LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic test assumptions.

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
struct S;
struct I { int x; struct S *next; };
struct S { int a; struct I in; struct S *next; struct S *links[4]; };
void *q_alloc(void);
void q_free(void *p);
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
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "typed_place_residuals.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("CG10 typed-place-residuals contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG10-TYPED-PLACE-RESIDUALS test: {reason}");
            false
        }
    }
}

#[allow(dead_code)]
#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run_subject(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let Some(result) = summary.and_then(|s| s.functions.get("subject")) else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("unexpected outcome without `subject`: {other:?}"),
        };
        return Run {
            status: AnalysisStatus::Unknown,
            diagnostics: vec![reason],
        };
    };
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

/// Pointer-array element dereference writes (`arr[i]->a = 1;`, `(*arr)->a = 1;`)
/// on a tracked `struct S **arr` classify as `Decision::ElementPlace` and must
/// stay refused (`!safe()`).
#[test]
fn pointer_array_element_dereference_write_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int i) { struct S **arr = q_alloc(); arr[i]->a = 1; q_free(arr); }",
        "void subject(int i) { struct S **arr = q_alloc(); (*(arr + i))->a = 1; q_free(arr); }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "pointer-array element dereference write must stay refused: {source}\n{res:?}"
        );
    }
}

/// Deeper multi-hop pointer places (`s->in.next->a = 1;`, `s->links[i]->a = 1;`)
/// on a tracked `struct S *s` classify as `Decision::DeeperPlace` and must stay
/// refused (`!safe()`).
#[test]
fn deeper_multi_hop_pointer_place_write_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_alloc(); s->in.next->a = 1; q_free(s); }",
        "void subject(int i) { struct S *s = q_alloc(); s->links[i]->a = 1; q_free(s); }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "deeper multi-hop pointer place write must stay refused: {source}\n{res:?}"
        );
    }
}

/// Refused pointer-arithmetic place writes (deeper hop after offset, element
/// hop after offset, cast-in-offset, pointer-valued store through offset, and
/// offset nesting deeper than `MAX_OFFSET_DEPTH`) must stay refused (`!safe()`).
#[test]
fn refused_pointer_arithmetic_place_write_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int i) { struct S *s = q_alloc(); (*(s + i)).next->a = 1; q_free(s); }",
        "void subject(int i) { struct S *s = q_alloc(); (s + i)->next->a = 1; q_free(s); }",
        "void subject(int i) { struct S **arr = q_alloc(); (*(arr + i))->a = 1; q_free(arr); }",
        "void subject(struct S *s, int i) { ((struct S *)((char *)s + i))->a = 1; }",
        "void subject(struct S *s, int i) { (s + i)->next = 0; }",
        "void subject(struct S *s, int i) { (*(s + i)).next = 0; }",
        "void subject(struct S *s, int i) { (((((((((s + i) + i) + i) + i) + i) + i) + i) + i) + i)->a = 1; }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "refused pointer-arithmetic place write must stay refused: {source}\n{res:?}"
        );
    }
}

/// Double-pointer element stores (`pp[i] = q_alloc();`) have no record member
/// step and leak/refuse fail-closed (`!safe()`).
#[test]
fn double_pointer_element_store_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void **pp, int i) { pp[i] = q_alloc(); }",
        "void subject(struct S **pp, int i) { pp[i] = q_alloc(); }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "double-pointer element store must stay refused: {source}\n{res:?}"
        );
    }
}

/// Places rooted at a freed tracked pointer
/// (`struct S *s = q_alloc(); q_free(s); s->in.x = 1;`) must stay non-`Safe`.
#[test]
fn freed_tracked_pointer_place_write_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_alloc(); q_free(s); s->in.x = 1; }",
        "void subject(void) { struct S *s = q_alloc(); q_free(s); s->a = 1; }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "place write rooted at a freed tracked pointer must stay non-Safe: {source}\n{res:?}"
        );
    }
}

/// Array-root places outside admitted bounds (file-scope and block-static
/// array stores) and shadowed tracked-pointer root identity must stay refused
/// (`!safe()`).
#[test]
fn array_root_and_unresolved_identity_places_stay_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "static struct S g_arr[4]; void subject(int i) { g_arr[i].next = q_alloc(); }",
        "void subject(int i) { static struct S arr[4]; arr[i].next = q_alloc(); }",
        "void subject(void) { struct S *s = q_alloc(); { struct S *s = 0; (void)s; } s->in.x = 1; q_free(s); }",
    ] {
        let res = run_subject(source);
        assert!(
            !res.safe(),
            "array-root or unresolved-identity place write must stay refused: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

/// Direct member write (`s->a = 1;`) and nested value-member write
/// (`s->in.x = 1;`) on an untracked formal `struct S *s`, as well as on a live
/// tracked pointer, certify `Safe` with certificate recheck.
#[test]
fn direct_and_nested_member_writes_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { s->a = 1; }",
        "void subject(struct S *s) { s->in.x = 1; }",
        "void subject(void) { struct S *s = q_alloc(); s->a = 1; s->in.x = 1; q_free(s); }",
    ] {
        let res = run_subject(source);
        assert!(
            res.safe(),
            "admitted direct/nested member write must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/typed_place_residuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "typed_place_residuals",
        "subject",
        "typed_place_residuals",
        &verdict_lock::canonical_contracts_sha256(&[(
            "typed_place_residuals.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "pointer_array_element_dereference_write_stays_refused",
                pointer_array_element_dereference_write_stays_refused as fn(),
            ),
            (
                "deeper_multi_hop_pointer_place_write_stays_refused",
                deeper_multi_hop_pointer_place_write_stays_refused as fn(),
            ),
            (
                "refused_pointer_arithmetic_place_write_stays_refused",
                refused_pointer_arithmetic_place_write_stays_refused as fn(),
            ),
            (
                "double_pointer_element_store_stays_refused",
                double_pointer_element_store_stays_refused as fn(),
            ),
            (
                "freed_tracked_pointer_place_write_stays_non_safe",
                freed_tracked_pointer_place_write_stays_non_safe as fn(),
            ),
            (
                "array_root_and_unresolved_identity_places_stay_refused",
                array_root_and_unresolved_identity_places_stay_refused as fn(),
            ),
            (
                "direct_and_nested_member_writes_certify_safe",
                direct_and_nested_member_writes_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/typed_place_residuals.verdicts.lock"));
}

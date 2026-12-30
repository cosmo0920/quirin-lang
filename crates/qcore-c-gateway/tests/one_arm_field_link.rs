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

//! Card **W44-CALL-RESULT-ONE-ARM-LINK**: an owned call result allocated and
//! linked into a returned record on one arm only (`if (partitions) {
//! r->partitions = copy(partitions); } return r;`).
//!
//! Every fixture runs the real Clang-backed gateway over synthetic contracts
//! using LLP64-safe declarations (`__SIZE_TYPE__` for `size_t`, no hosted
//! headers). `Safe` here is `Safe` over synthetic trusted test assumptions and
//! promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn calloc(nmemb: usize, size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(nmemb);\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn rec_new() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn rec_free(r: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(r, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn mid_new() -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn list_copy(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn list_try(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn list_free(l: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(l, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
typedef struct list_s { int cnt; int size; } list_t;\n\
typedef struct mid_s { list_t *partitions; } mid_t;\n\
struct rec_s { list_t *partitions; struct list_s *spelled; mid_t *mid; int n; };\n\
typedef struct rec_s rec_t;\n\
void *calloc(size_t nmemb, size_t size);\n\
void free(void *p);\n\
rec_t *rec_new(void);\n\
void rec_free(rec_t *r);\n\
mid_t *mid_new(void);\n\
void *list_copy(const void *s);\n\
void *list_try(const void *s);\n\
void list_free(void *l);\n";

const ESCAPE_REFUSED: &str =
    "field-link escape: a linked child may still be live on a path the escape does not carry it";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "one_arm_field_link.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W44-CALL-RESULT-ONE-ARM-LINK test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_unsupported(&self, description: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description: d } if d == description)
        })
    }
}

fn analyze_fn(body: &str, function: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        function,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    };
    let result = &summary.functions[function];
    verdict_lock::record_running_case(
        &format!("// entry: {function}\n{source}"),
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    Run {
        status: result.status,
        diagnostics: result.diagnostics.iter().map(|d| d.kind.clone()).collect(),
    }
}

fn analyze(body: &str) -> Run {
    analyze_fn(body, "w")
}

/// Positive: `rd_kafka_ElectLeaders_new` shape — zero-allocated owner, owned
/// call result allocated and linked into a defining-alias member on one arm
/// only, then owner returned.
#[test]
fn elect_leaders_one_arm_link_is_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
    assert!(run.diagnostics.is_empty(), "{run:?}");
}

/// Positive: same shape with a `struct list_s *` member spelling and a
/// checked nullable allocation inside the arm.
#[test]
fn nullable_one_arm_link_with_error_exit_is_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->spelled = list_try(partitions);
        if (!r->spelled) {
            rec_free(r);
            return 0;
        }
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Positive: distinct children allocated and linked on opposite arms of the
/// same branch; each child exists only on the arm that links it.
#[test]
fn distinct_children_on_opposite_arms_is_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *a, const list_t *b, int flag) {
    rec_t *r = rec_new();
    if (flag) {
        r->partitions = list_copy(a);
    } else {
        r->partitions = list_copy(b);
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Positive: an unrelated branch after the one-arm link preserves the
/// conditional link across the second join.
#[test]
fn unrelated_branch_after_one_arm_link_stays_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions, int flag) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    if (flag) {
        r->n = 1;
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Positive: nested one-arm links (`r->mid` conditional inside `if (a)`,
/// `r->partitions` conditional inside nested `if (b)`) both discharge when `r`
/// escapes.
#[test]
fn nested_one_arm_links_discharge_on_escape() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *a, const list_t *b) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (a) {
        r->mid = mid_new();
        if (!r->mid) {
            rec_free(r);
            return 0;
        }
        if (b) {
            r->partitions = list_copy(b);
        }
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Negative control: child allocated BEFORE the branch (live on both arms,
/// linked on only one). Must stay refused or Unsafe (leak), NEVER Safe.
#[test]
fn child_allocated_before_branch_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = rec_new();
    list_t *c = list_copy(partitions);
    if (partitions) {
        r->partitions = c;
    }
    return r;
}",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Negative control: reversed condition — allocated on `if (partitions)`,
/// linked on `if (!partitions)`. Must NEVER be Safe.
#[test]
fn reversed_condition_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = rec_new();
    list_t *c = 0;
    if (partitions) {
        c = list_copy(partitions);
    }
    if (!partitions) {
        r->partitions = c;
    }
    return r;
}",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Negative control: re-assigned condition between allocation and link.
/// Must NEVER be Safe.
#[test]
fn reassigned_condition_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions, int flag) {
    rec_t *r = rec_new();
    list_t *c = 0;
    if (flag) {
        c = list_copy(partitions);
    }
    flag = 0;
    if (flag) {
        r->partitions = c;
    }
    return r;
}",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Negative control: member overwritten with NULL after the join leaks the
/// child allocated on the true arm -> Unsafe (leak).
#[test]
fn overwritten_member_with_null_after_join_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    r->partitions = 0;
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_leak(), "{run:?}");
}

/// Negative control: member overwritten with a second allocation after the
/// join leaks the first child -> Unsafe (leak).
#[test]
fn overwritten_member_with_new_call_after_join_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    r->partitions = list_copy(partitions);
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_leak(), "{run:?}");
}

/// Negative control: member conditionally overwritten after the join leaves
/// the child live and unlinked on the overwrite arm -> Unknown (refused).
#[test]
fn conditional_overwrite_after_join_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions, int clear) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    if (clear) {
        r->partitions = 0;
    }
    return r;
}",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
    assert!(run.has_unsupported(ESCAPE_REFUSED), "{run:?}");
}

/// Negative control: non-escaping owner freed with raw `free(r)` leaks the
/// conditionally linked child -> Unsafe (leak).
#[test]
fn non_escaping_owner_raw_free_reports_leak() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
void w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    free(r);
}",
    );
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert!(run.has_leak(), "{run:?}");
}

/// Negative control: non-escaping owner freed with plain destructor
/// `rec_free(r)` stays Unknown (withdrawn, NEVER Safe).
#[test]
fn non_escaping_owner_plain_destructor_is_not_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
void w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    rec_free(r);
}",
    );
    assert_eq!(run.status, AnalysisStatus::Unknown, "{run:?}");
}

/// Negative control: reading the member after a one-arm link is STILL
/// refused because `partial_links` still marks the field partial.
#[test]
fn member_read_after_one_arm_link_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
void w(const list_t *partitions) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return;
    if (partitions) {
        r->partitions = list_copy(partitions);
    }
    list_free(r->partitions);
    rec_free(r);
}",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Negative control: loop re-acquisition overwriting a one-arm linked member
/// must still be rejected (never Safe).
#[test]
fn loop_overwrite_of_one_arm_link_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "\
rec_t *w(const list_t *partitions, int n, int flag) {
    rec_t *r = calloc(1, sizeof(*r));
    if (!r) return 0;
    for (int i = 0; i < n; i++) {
        if (flag) {
            r->partitions = list_copy(partitions);
        }
    }
    return r;
}",
    );
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/one_arm_field_link.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "one_arm_field_link",
        "each fixture entry",
        "one_arm_field_link",
        &verdict_lock::canonical_contracts_sha256(&[("one_arm_field_link.qv", CONTRACTS)]),
        &[
            (
                "elect_leaders_one_arm_link_is_safe",
                elect_leaders_one_arm_link_is_safe as fn(),
            ),
            (
                "nullable_one_arm_link_with_error_exit_is_safe",
                nullable_one_arm_link_with_error_exit_is_safe as fn(),
            ),
            (
                "distinct_children_on_opposite_arms_is_safe",
                distinct_children_on_opposite_arms_is_safe as fn(),
            ),
            (
                "unrelated_branch_after_one_arm_link_stays_safe",
                unrelated_branch_after_one_arm_link_stays_safe as fn(),
            ),
            (
                "nested_one_arm_links_discharge_on_escape",
                nested_one_arm_links_discharge_on_escape as fn(),
            ),
            (
                "child_allocated_before_branch_stays_refused",
                child_allocated_before_branch_stays_refused as fn(),
            ),
            (
                "reversed_condition_is_never_safe",
                reversed_condition_is_never_safe as fn(),
            ),
            (
                "reassigned_condition_is_never_safe",
                reassigned_condition_is_never_safe as fn(),
            ),
            (
                "overwritten_member_with_null_after_join_is_unsafe_leak",
                overwritten_member_with_null_after_join_is_unsafe_leak as fn(),
            ),
            (
                "overwritten_member_with_new_call_after_join_is_unsafe_leak",
                overwritten_member_with_new_call_after_join_is_unsafe_leak as fn(),
            ),
            (
                "conditional_overwrite_after_join_stays_refused",
                conditional_overwrite_after_join_stays_refused as fn(),
            ),
            (
                "non_escaping_owner_raw_free_reports_leak",
                non_escaping_owner_raw_free_reports_leak as fn(),
            ),
            (
                "non_escaping_owner_plain_destructor_is_not_safe",
                non_escaping_owner_plain_destructor_is_not_safe as fn(),
            ),
            (
                "member_read_after_one_arm_link_stays_refused",
                member_read_after_one_arm_link_stays_refused as fn(),
            ),
            (
                "loop_overwrite_of_one_arm_link_is_never_safe",
                loop_overwrite_of_one_arm_link_is_never_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/one_arm_field_link.verdicts.lock"));
}

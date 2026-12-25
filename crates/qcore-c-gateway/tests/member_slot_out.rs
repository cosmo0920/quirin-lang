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

//! Card U5-Wire (§C04.26): end-to-end integration tests for
//! `resource_member_out(p, field, nullable|nonnull)` mirroring
//! `QCore.MemberSlotOutParam`.
//!
//! Covers:
//! 1. Live object + empty slot (`Uninit`) -> `TransferToObj` (`Safe`),
//!    discharged by `obj`'s destructor with zero orphan local leaks;
//! 2. Live object + `Owned` slot -> `OverwriteLeak` (`Unsafe` `Leak`);
//! 3. Released object -> `UseAfterRelease` (`Unsafe` `UseAfterRelease`);
//! 4. Live object + `Unknown` slot (conditional branch join or second write
//!    after nullable write) -> `FieldStateUnknown` (`Unknown`);
//! 5. Unknown object liveness (unannotated formal, unchecked nullable handle,
//!    `NULL`, `&ptr_var`) -> `ObjLivenessUnknown` (`Unknown`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn opts_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn opts_destroy(opts: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(opts, nullable);
    ensures normal resource_return_none();
};

extern fn opts_destroy_if_heap(opts: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(opts, nullable);
    ensures normal resource_return_none();
};

extern fn fill_description(opts: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(opts);
    ensures normal resource_member_out(opts, description, nonnull);
    ensures normal resource_return_none();
};

extern fn fill_label_nullable(opts: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(opts);
    ensures normal resource_member_out(opts, label, nullable);
    ensures normal resource_return_none();
};

extern fn use_opts(opts: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(opts);
    ensures normal resource_return_none();
};
";

const HEADER: &str = "\
#define NULL ((void *)0)
struct opts {
    char *description;
    char *label;
};
struct opts *opts_create(void);
void opts_destroy(struct opts *opts);
void opts_destroy_if_heap(struct opts *opts);
int fill_description(struct opts *opts);
int fill_label_nullable(struct opts *opts);
int use_opts(const struct opts *opts);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_slot_out.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("member_slot_out fixture contracts load")
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    let source = format!("{HEADER}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "test",
        &contracts(),
    )
    .expect("fixture compiles");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for test fixture")
        }
    };
    let summary = program
        .functions
        .get("test")
        .cloned()
        .expect("function `test` present");
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    summary
}

#[test]
fn live_heap_obj_empty_slot_transfers_and_destructor_discharges_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    fill_description(o);
    use_opts(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn live_heap_obj_two_distinct_fields_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    fill_description(o);
    fill_label_nullable(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn local_struct_empty_slot_and_in_place_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct opts o;
    fill_description(&o);
    opts_destroy_if_heap(&o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn live_heap_obj_overwrite_owned_slot_is_unsafe_leak() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    fill_description(o);
    fill_description(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn local_struct_overwrite_owned_slot_is_unsafe_leak() {
    let summary = analyze(
        "\
void test(void) {
    struct opts o;
    fill_description(&o);
    fill_description(&o);
    opts_destroy_if_heap(&o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn write_after_destroy_is_unsafe_use_after_release() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    opts_destroy(o);
    fill_description(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn joined_branch_slot_state_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(int cond) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    if (cond) {
        fill_description(o);
    }
    fill_description(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("member-slot-state-unknown")
        )),
        "expected member-slot-state-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn second_write_after_nullable_slot_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    if (!o) {
        return;
    }
    fill_label_nullable(o);
    fill_label_nullable(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("member-slot-state-unknown")
        )),
        "expected member-slot-state-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unannotated_formal_obj_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(struct opts *o) {
    fill_description(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("member-slot-obj-liveness-unknown")
        )),
        "expected member-slot-obj-liveness-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unchecked_nullable_tracked_obj_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(void) {
    struct opts *o = opts_create();
    fill_description(o);
    opts_destroy(o);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("member-slot-obj-liveness-unknown")
        )),
        "expected member-slot-obj-liveness-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn null_obj_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(void) {
    fill_description(NULL);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("member-slot-obj-liveness-unknown")
        )),
        "expected member-slot-obj-liveness-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/member_slot_out.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("member_slot_out.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "member_slot_out",
        "test",
        "member_slot_out",
        &contracts_sha,
        &[
            (
                "live_heap_obj_empty_slot_transfers_and_destructor_discharges_safe",
                live_heap_obj_empty_slot_transfers_and_destructor_discharges_safe as fn(),
            ),
            (
                "live_heap_obj_two_distinct_fields_is_safe",
                live_heap_obj_two_distinct_fields_is_safe as fn(),
            ),
            (
                "local_struct_empty_slot_and_in_place_destroy_is_safe",
                local_struct_empty_slot_and_in_place_destroy_is_safe as fn(),
            ),
            (
                "live_heap_obj_overwrite_owned_slot_is_unsafe_leak",
                live_heap_obj_overwrite_owned_slot_is_unsafe_leak as fn(),
            ),
            (
                "local_struct_overwrite_owned_slot_is_unsafe_leak",
                local_struct_overwrite_owned_slot_is_unsafe_leak as fn(),
            ),
            (
                "write_after_destroy_is_unsafe_use_after_release",
                write_after_destroy_is_unsafe_use_after_release as fn(),
            ),
            (
                "joined_branch_slot_state_refuses_fail_closed_unknown",
                joined_branch_slot_state_refuses_fail_closed_unknown as fn(),
            ),
            (
                "second_write_after_nullable_slot_refuses_fail_closed_unknown",
                second_write_after_nullable_slot_refuses_fail_closed_unknown as fn(),
            ),
            (
                "unannotated_formal_obj_refuses_fail_closed_unknown",
                unannotated_formal_obj_refuses_fail_closed_unknown as fn(),
            ),
            (
                "unchecked_nullable_tracked_obj_refuses_fail_closed_unknown",
                unchecked_nullable_tracked_obj_refuses_fail_closed_unknown as fn(),
            ),
            (
                "null_obj_refuses_fail_closed_unknown",
                null_obj_refuses_fail_closed_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/member_slot_out.verdicts.lock"));
}

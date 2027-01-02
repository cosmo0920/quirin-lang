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

//! Card CG17-ALIGNMENT-UNDECIDED (gateway rule 11u): conformance boundary
//! for alignment obligations of derived/cast addresses (`layout_extents.rs`,
//! `layout.alignment.v1`, and route-G dereference admission).
//!
//! Negative fail-closed controls:
//! - Casting a `char *` / `unsigned char *` buffer or byte-offset pointer
//!   (`buf + 1`) to a stricter-alignment pointer type (`int *`, `struct S *`)
//!   and dereferencing (`*(int *)(buf + 1) = 1;`, `((struct S *)(buf + 1))->a = 1;`)
//!   stays refused (`!safe()`), and `layout_report` records `Alignment::Undecided`
//!   with `PropertyVerdict::Unknown`.
//! - Casting an unaligned integer/offset address (`(struct S *)(addr + 1)`) to a
//!   struct pointer and dereferencing stays refused (`!safe()`).
//! - Constant-offset misalignment (`*(int *)((char *)&x + 1) = 1;`) and
//!   non-multiple scaled offsets (`*(int *)((char *)p + i) = 1;`) stay non-proved
//!   (`PropertyVerdict::Unknown`, `!safe()`).
//!
//! Positive controls (`Safe` with certificate recheck):
//! - Direct `char *` / `unsigned char *` byte access (`buf[0] = 1;`), direct
//!   `struct S *` member access (`s->a = 1;`), and same-type dereference
//!   (`*p = 1;`) certify `Safe` with zero alignment obligations.
//! - Alignment-preserving casts to `char *` / `unsigned char *` / `void *` emit
//!   no alignment obligation (`PropertyVerdict::Safe`).
//! - Same-alignment derived casts with multiple offsets certify
//!   `Alignment::Aligned` and `PropertyVerdict::Safe` under
//!   `P-CG17-POINTER-ALIGNED`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string). Contracts are
//! synthetic trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::layout_extents::{
    Alignment, LayoutReport, Offset, POINTER_ALIGNED_PREMISE, PropertyVerdict, alignment,
    alignment_verdict, layout_report,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int a; int b; void *p; };
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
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
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "alignment_undecided_boundary.qcore".to_owned(),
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

fn report(source: &str) -> LayoutReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    layout_report(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &|_| None,
    )
    .expect("fixture parses for layout_report")
}

// ---------------------------------------------------------------------------
// Pure decision boundary controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_alignment_boundary_stays_fail_closed_when_undecided_or_misaligned() {
    // Byte-aligned base (1) to stricter targets (4, 8) is always Undecided.
    assert_eq!(alignment(4, 1, Offset::Const(1)), Alignment::Undecided);
    assert_eq!(alignment(8, 1, Offset::Const(1)), Alignment::Undecided);
    assert_eq!(alignment(4, 1, Offset::Const(0)), Alignment::Undecided);
    assert_eq!(alignment(8, 4, Offset::Const(0)), Alignment::Undecided);
    // Non-multiple scaled stride or unknown offset stays Undecided.
    assert_eq!(alignment(4, 4, Offset::Scaled(1)), Alignment::Undecided);
    assert_eq!(alignment(4, 4, Offset::Scaled(2)), Alignment::Undecided);
    assert_eq!(alignment(4, 4, Offset::Unknown), Alignment::Undecided);
    // Zero required alignment stays Undecided.
    assert_eq!(alignment(0, 4, Offset::Const(0)), Alignment::Undecided);
    // Constant misalignment is Misaligned and joins to Unknown, never Safe.
    assert_eq!(alignment(4, 4, Offset::Const(1)), Alignment::Misaligned);
    assert_eq!(
        alignment_verdict(&[Alignment::Aligned, Alignment::Undecided]),
        PropertyVerdict::Unknown
    );
    assert_eq!(
        alignment_verdict(&[Alignment::Aligned, Alignment::Misaligned]),
        PropertyVerdict::Unknown
    );
    // Alignment-preserving / multiple-aligned cases certify Safe.
    assert_eq!(alignment(1, 1, Offset::Const(1)), Alignment::Aligned);
    assert_eq!(alignment(4, 4, Offset::Const(8)), Alignment::Aligned);
    assert_eq!(alignment(4, 4, Offset::Scaled(4)), Alignment::Aligned);
    assert_eq!(
        alignment_verdict(&[Alignment::Aligned]),
        PropertyVerdict::Safe
    );
    assert_eq!(alignment_verdict(&[]), PropertyVerdict::Safe);
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: unaligned / undecided casts and dereferences
// ---------------------------------------------------------------------------

#[test]
fn char_buffer_offset_cast_to_stricter_pointer_stays_refused_and_undecided() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(char *buf) { *(int *)(buf + 1) = 1; }",
        "void subject(unsigned char *buf) { *(int *)(buf + 1) = 1; }",
        "void subject(char *buf) { ((struct S *)(buf + 1))->a = 1; }",
        "void subject(unsigned char *buf) { ((struct S *)(buf + 1))->a = 1; }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "route G must refuse {source}: {outcome:?}");
        let layout = report(source);
        assert_eq!(
            layout.alignment.len(),
            1,
            "expected one derived cast obligation for {source}: {layout:?}"
        );
        assert_eq!(layout.alignment[0].decision, Alignment::Undecided);
        assert_eq!(layout.verdict, PropertyVerdict::Unknown);
    }
}

#[test]
fn direct_char_pointer_and_integer_address_casts_to_stricter_pointer_stay_refused() {
    if !clang_available() {
        return;
    }
    // Derived char* -> stricter-alignment casts are undecided in the alignment consumer.
    for source in [
        "void subject(char *buf) { *(int *)(buf + 0) = 1; }",
        "void subject(unsigned char *buf) { ((struct S *)(buf + 0))->a = 1; }",
    ] {
        let layout = report(source);
        assert!(
            !layout.alignment.is_empty(),
            "expected alignment obligation for {source}"
        );
        assert_eq!(layout.alignment[0].decision, Alignment::Undecided);
        assert_eq!(layout.verdict, PropertyVerdict::Unknown);
    }
    // Integer-to-pointer offset casts are refused by Route G as well.
    for source in [
        "void subject(size_t addr) { ((struct S *)(addr + 1))->a = 1; }",
        "void subject(size_t addr) { *(int *)(addr + 1) = 1; }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "route G must refuse {source}: {outcome:?}");
    }
}

#[test]
fn misaligned_constant_and_unaligned_scaled_offsets_stay_non_proved() {
    if !clang_available() {
        return;
    }
    let misaligned_src = "void subject(void) { int x = 0; *(int *)((char *)&x + 1) = 1; }";
    let outcome = run(misaligned_src);
    assert!(!outcome.safe(), "{misaligned_src}: {outcome:?}");
    let layout = report(misaligned_src);
    assert_eq!(layout.alignment.len(), 1);
    assert_eq!(layout.alignment[0].offset, Offset::Const(1));
    assert_eq!(layout.alignment[0].decision, Alignment::Misaligned);
    assert_eq!(layout.verdict, PropertyVerdict::Unknown);

    let scaled_src = "void subject(int *p, int i) { *(int *)((char *)p + i) = 1; }";
    let outcome = run(scaled_src);
    assert!(!outcome.safe(), "{scaled_src}: {outcome:?}");
    let layout = report(scaled_src);
    assert_eq!(layout.alignment.len(), 1);
    assert_eq!(layout.alignment[0].offset, Offset::Scaled(1));
    assert_eq!(layout.alignment[0].decision, Alignment::Undecided);
    assert_eq!(layout.verdict, PropertyVerdict::Unknown);
}

// ---------------------------------------------------------------------------
// Positive controls: same-type / byte access and alignment-preserving casts
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_same_type_and_byte_access_certify_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(char *buf) { buf[0] = 1; }",
        "void subject(unsigned char *buf) { buf[0] = 1; }",
        "void subject(struct S *s) { s->a = 1; }",
        "void subject(int *p) { *p = 1; }",
        "void subject(struct S *s) { void *h = q_alloc(); s->a = 1; q_free(h); }",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
        let layout = report(source);
        assert!(layout.alignment.is_empty(), "{source}: {layout:?}");
        assert_eq!(layout.verdict, PropertyVerdict::Safe);
    }
}

#[test]
fn positive_controls_alignment_preserving_casts_certify_safe() {
    if !clang_available() {
        return;
    }
    // Casting to byte-aligned targets (char * / unsigned char * / void *)
    // emits no alignment obligation.
    for source in [
        "void subject(void) { struct S *s = q_alloc(); char *c = (char *)s; q_observe((void *)c); q_free(c); }",
        "void subject(void) { struct S *s = q_alloc(); unsigned char *u = (unsigned char *)s; q_observe((void *)u); q_free(u); }",
        "void subject(int *p) { char *c = (char *)(p + 1); q_observe((void *)c); }",
    ] {
        let layout = report(source);
        assert!(layout.alignment.is_empty(), "{source}: {layout:?}");
        assert_eq!(layout.verdict, PropertyVerdict::Safe);
    }
    // Same-alignment base with multiple constant or scaled offset certifies
    // Aligned and Safe under P-CG17-POINTER-ALIGNED.
    let aligned_const = report("int subject(int *p) { return *(int *)((char *)p + 8); }");
    assert_eq!(aligned_const.alignment.len(), 1);
    assert_eq!(aligned_const.alignment[0].decision, Alignment::Aligned);
    assert_eq!(aligned_const.verdict, PropertyVerdict::Safe);
    assert_eq!(aligned_const.assumptions, [POINTER_ALIGNED_PREMISE]);

    let aligned_scaled = report("int subject(int *p, int i) { return *(int *)(void *)(p + i); }");
    assert_eq!(aligned_scaled.alignment.len(), 1);
    assert_eq!(aligned_scaled.alignment[0].decision, Alignment::Aligned);
    assert_eq!(aligned_scaled.verdict, PropertyVerdict::Safe);
    assert_eq!(aligned_scaled.assumptions, [POINTER_ALIGNED_PREMISE]);
}

/// Every case above, replayed and pinned by
/// `locks/alignment_undecided_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "alignment_undecided_boundary",
        "subject",
        "alignment_undecided_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "alignment_undecided_boundary.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "pure_alignment_boundary_stays_fail_closed_when_undecided_or_misaligned",
                pure_alignment_boundary_stays_fail_closed_when_undecided_or_misaligned as fn(),
            ),
            (
                "char_buffer_offset_cast_to_stricter_pointer_stays_refused_and_undecided",
                char_buffer_offset_cast_to_stricter_pointer_stays_refused_and_undecided as fn(),
            ),
            (
                "direct_char_pointer_and_integer_address_casts_to_stricter_pointer_stay_refused",
                direct_char_pointer_and_integer_address_casts_to_stricter_pointer_stay_refused
                    as fn(),
            ),
            (
                "misaligned_constant_and_unaligned_scaled_offsets_stay_non_proved",
                misaligned_constant_and_unaligned_scaled_offsets_stay_non_proved as fn(),
            ),
            (
                "positive_controls_same_type_and_byte_access_certify_safe",
                positive_controls_same_type_and_byte_access_certify_safe as fn(),
            ),
            (
                "positive_controls_alignment_preserving_casts_certify_safe",
                positive_controls_alignment_preserving_casts_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/alignment_undecided_boundary.verdicts.lock"
    ));
}

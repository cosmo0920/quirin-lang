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

//! Card `W43-INDEX-TRAVERSAL-CONDITION-UNTYPED`:
//! a controlling expression (`if`/`while`/`for`) whose indexed or member
//! access cannot be typed by the declaration reader must stay refused
//! fail-closed (`!safe()`), while a controlling expression reading a typed
//! scalar member or element on a complete struct/buffer certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Controlling expression reading through an untyped `void *` cast
//!      (`if (((const char *)raw)[i] != 0)` and `while (*(const int *)raw != 0)`)
//!      stays non-`Safe`.
//!   2. Controlling expression reading through a computed byte pointer offset
//!      over a cast/untyped base (`if (*((const unsigned char *)raw + i) != 0)`
//!      and `for (i = 0; i < n && *((const char *)raw + i) != 0; i++)`) stays
//!      non-`Safe`.
//!   3. Controlling expression reading a `union` member (`u->as_int` /
//!      `u.as_int`) stays non-`Safe`.
//!   4. Controlling expression reading a bitfield member (`bf->ready` /
//!      `bf->mode`) stays non-`Safe`.
//!   5. Controlling expression reading an unclassified multi-level pointer
//!      indexed access (`char **argv`: `argv[i] != 0` and `argv[i][0] != 0`)
//!      stays non-`Safe`.
//! - Positive controls:
//!   6. Controlling expression reading a typed scalar member (`rec->active`,
//!   `local.flags`) on a complete non-union `struct` certifies `Safe` with
//!   certificate recheck.
//!   7. Controlling expression reading a typed scalar element/pointer
//!   (`for (i = 0; i < rec->len && buf[i] != 0; i++)` and
//!   `while (*p != 0) p++;`) certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Record {
    int active;
    unsigned int flags;
    size_t len;
};
union RawWord {
    int as_int;
    unsigned int as_uint;
};
struct BitFlags {
    unsigned int ready : 1;
    unsigned int mode : 3;
};
void *q_alloc(void);
void q_free(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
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

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "index_traversal_condition_untyped.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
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
struct CustodyRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe && self.diagnostics.is_empty()
    }
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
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
    CustodyRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed control: untyped `void *` cast in condition
// ---------------------------------------------------------------------------

#[test]
fn untyped_void_pointer_cast_in_condition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let if_cast_index = run_custody(
        "\
int subject(size_t i) {
    void *raw = q_alloc();
    int hit = 0;
    if (((const char *)raw)[i] != 0) {
        hit = 1;
    }
    q_free(raw);
    return hit;
}",
    );
    assert!(
        !if_cast_index.safe(),
        "if condition reading ((const char *)raw)[i] on tracked raw must stay non-Safe: {if_cast_index:?}"
    );

    let while_cast_deref = run_custody(
        "\
int subject(void *raw) {
    int count = 0;
    while (*(const volatile int *)raw != 0) {
        count = 1;
        break;
    }
    return count;
}",
    );
    assert!(
        !while_cast_deref.safe(),
        "while condition reading *(const volatile int *)raw must stay non-Safe: {while_cast_deref:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: computed byte pointer offset in condition
// ---------------------------------------------------------------------------

#[test]
fn computed_byte_pointer_offset_in_condition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let if_byte_offset = run_custody(
        "\
int subject(size_t i) {
    void *raw = q_alloc();
    int hit = 0;
    if (*((const unsigned char *)raw + i) != 0) {
        hit = 1;
    }
    q_free(raw);
    return hit;
}",
    );
    assert!(
        !if_byte_offset.safe(),
        "if condition reading *((const unsigned char *)raw + i) on tracked raw must stay non-Safe: \
         {if_byte_offset:?}"
    );

    let for_byte_offset = run_custody(
        "\
int subject(void *raw, size_t n) {
    size_t i;
    int seen = 0;
    for (i = 0; i < n && *((const volatile char *)raw + i) != 0; i++) {
        seen = 1;
    }
    return seen;
}",
    );
    assert!(
        !for_byte_offset.safe(),
        "for condition reading *((const volatile char *)raw + i) must stay non-Safe: {for_byte_offset:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: union member access in condition
// ---------------------------------------------------------------------------

#[test]
fn union_member_access_in_condition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let union_arrow = run_custody(
        "\
int subject(void) {
    union RawWord *u = (union RawWord *)q_alloc();
    int hit = 0;
    if (u->as_int != 0) {
        hit = 1;
    }
    q_free(u);
    return hit;
}",
    );
    assert!(
        !union_arrow.safe(),
        "if condition reading union member u->as_int on tracked union must stay non-Safe: {union_arrow:?}"
    );

    let union_volatile = run_custody(
        "\
int subject(volatile union RawWord *u) {
    if (u->as_int != 0) {
        return 1;
    }
    return 0;
}",
    );
    assert!(
        !union_volatile.safe(),
        "if condition reading volatile union member u->as_int must stay non-Safe: {union_volatile:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed control: bitfield member access in condition
// ---------------------------------------------------------------------------

#[test]
fn bitfield_member_access_in_condition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let bitfield_if = run_custody(
        "\
int subject(volatile struct BitFlags *bf) {
    int hit = 0;
    if (bf->ready != 0) {
        hit = 1;
    }
    return hit;
}",
    );
    assert!(
        !bitfield_if.safe(),
        "if condition reading volatile bitfield bf->ready must stay non-Safe: {bitfield_if:?}"
    );

    let bitfield_while = run_custody(
        "\
int subject(volatile struct BitFlags *bf) {
    int count = 0;
    while (bf->mode != 0) {
        count = 1;
        break;
    }
    return count;
}",
    );
    assert!(
        !bitfield_while.safe(),
        "while condition reading volatile bitfield bf->mode must stay non-Safe: {bitfield_while:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Negative fail-closed control: unclassified multi-star indexed access
// ---------------------------------------------------------------------------

#[test]
fn unclassified_multi_star_indexed_access_in_condition_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let argv_if = run_custody(
        "\
int subject(char **argv, size_t i) {
    if (argv[i] != 0) {
        return 1;
    }
    return 0;
}",
    );
    assert!(
        !argv_if.safe(),
        "if condition reading char **argv element argv[i] must stay non-Safe: {argv_if:?}"
    );

    let argv_for = run_custody(
        "\
int subject(size_t n) {
    char **argv = (char **)q_alloc();
    size_t i;
    int seen = 0;
    for (i = 0; i < n && argv[i][0] != 0; i++) {
        seen = 1;
    }
    q_free(argv);
    return seen;
}",
    );
    assert!(
        !argv_for.safe(),
        "for condition reading char **argv nested element argv[i][0] on tracked argv must stay non-Safe: \
         {argv_for:?}"
    );
}

// ---------------------------------------------------------------------------
// 6. Positive control: typed scalar member on a complete struct
// ---------------------------------------------------------------------------

#[test]
fn typed_scalar_member_on_complete_struct_certifies_safe() {
    if !clang_available() {
        return;
    }
    let arrow_member = run_custody(
        "\
int subject(void) {
    struct Record *rec = (struct Record *)q_alloc();
    int hit = 0;
    if (rec->active != 0) {
        hit = 1;
    }
    q_free(rec);
    return hit;
}",
    );
    assert!(
        arrow_member.safe(),
        "if condition reading typed scalar member rec->active on complete struct must certify \
         Safe: {arrow_member:?}"
    );

    let dot_member = run_custody(
        "\
int subject(struct Record rec) {
    int hit = 0;
    if (rec.flags != 0) {
        hit = 1;
    }
    return hit;
}",
    );
    assert!(
        dot_member.safe(),
        "if condition reading typed scalar member rec.flags on complete struct object must \
         certify Safe: {dot_member:?}"
    );
}

// ---------------------------------------------------------------------------
// 7. Positive control: typed scalar element and pointer traversal conditions
// ---------------------------------------------------------------------------

#[test]
fn typed_scalar_element_and_deref_conditions_certify_safe() {
    if !clang_available() {
        return;
    }
    let for_indexed = run_custody(
        "\
int subject(const char *buf) {
    struct Record *rec = (struct Record *)q_alloc();
    size_t i;
    int seen = 0;
    for (i = 0; i < rec->len && buf[i] != 0; i++) {
        seen = 1;
    }
    q_free(rec);
    return seen;
}",
    );
    assert!(
        for_indexed.safe(),
        "for condition reading rec->len and buf[i] must certify Safe: {for_indexed:?}"
    );

    let while_deref = run_custody(
        "\
void subject(const char *s) {
    const char *p;
    p = s;
    while (*p != 0) {
        p++;
    }
}",
    );
    assert!(
        while_deref.safe(),
        "while condition reading typed scalar dereference *p must certify Safe: {while_deref:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_condition_untyped.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_condition_untyped",
        "subject",
        "index_traversal_condition_untyped",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_condition_untyped.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "untyped_void_pointer_cast_in_condition_stays_non_safe",
                untyped_void_pointer_cast_in_condition_stays_non_safe as fn(),
            ),
            (
                "computed_byte_pointer_offset_in_condition_stays_non_safe",
                computed_byte_pointer_offset_in_condition_stays_non_safe as fn(),
            ),
            (
                "union_member_access_in_condition_stays_non_safe",
                union_member_access_in_condition_stays_non_safe as fn(),
            ),
            (
                "bitfield_member_access_in_condition_stays_non_safe",
                bitfield_member_access_in_condition_stays_non_safe as fn(),
            ),
            (
                "unclassified_multi_star_indexed_access_in_condition_stays_non_safe",
                unclassified_multi_star_indexed_access_in_condition_stays_non_safe as fn(),
            ),
            (
                "typed_scalar_member_on_complete_struct_certifies_safe",
                typed_scalar_member_on_complete_struct_certifies_safe as fn(),
            ),
            (
                "typed_scalar_element_and_deref_conditions_certify_safe",
                typed_scalar_element_and_deref_conditions_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_condition_untyped.verdicts.lock"
    ));
}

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

//! Card `W43-INDIRECT-UNTYPED-SINGLE-ACCESS`:
//! a single indirect access (`*B`, `B[I]`, `B->F`, `S.F`) whose base or member
//! type cannot be positively classified stays refused fail-closed (`!safe()`),
//! while fully typed scalar member reads/writes on a complete `struct` formal
//! (and plain scalar pointer dereferences) certify `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Access through a cast of `void *` (tracked `void *`, `void *` loaded
//!      from a tracked struct, `void *` cast to a struct with an alias peer in
//!      scope, and `volatile` cast target) stays non-`Safe`.
//!   2. Access to an incomplete/opaque pointer-typed member, a union pointer
//!      member, a union bit-field member, or a `volatile` member without
//!      classification stays non-`Safe`.
//!   3. Type-punned dereference (read or write) of a computed `char *` offset
//!      stays non-`Safe`.
//! - Positive controls:
//!   4. Fully typed scalar member read and write on a complete `struct` formal
//!   (`item->value`, `item->count`) and scalar pointer dereference (`*p`)
//!   certify `Safe` with certificate recheck.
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
struct OpaqueRecord;
struct Item {
    int value;
    size_t count;
};
struct Holder {
    struct OpaqueRecord *incomplete;
    void *opaque;
    size_t count;
};
struct VolatileItem {
    volatile int flag;
};
union MixedUnion {
    int tag;
    void *ptr;
};
union BitUnion {
    unsigned int bits : 3;
    int raw;
};
void *q_alloc(void);
void q_free(void *p);
struct OpaqueRecord *opaque_incomplete(void);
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
        "indirect_untyped_single_access.qv".to_owned(),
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
        self.status == AnalysisStatus::Safe
    }

    fn summary(&self) -> String {
        format!(
            "status={:?}, diagnostics={:?}",
            self.status, self.diagnostics
        )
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
// 1. Negative fail-closed control: access through cast of `void *`
// ---------------------------------------------------------------------------

#[test]
fn cast_of_void_pointer_single_access_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // Tracked `void *` allocation cast to `int *` and written.
    let tracked_void = run_custody(
        "\
void subject(void) {
    void *raw = q_alloc();
    *(int *)raw = 42;
    q_free(raw);
}",
    );
    assert!(
        !tracked_void.safe(),
        "dereferencing cast of tracked void* must stay non-Safe: {}",
        tracked_void.summary()
    );

    // `void *` loaded from a tracked struct member (`view-over-link`).
    let loaded_void = run_custody(
        "\
int subject(void) {
    struct Holder *h = (struct Holder *)q_alloc();
    int v = *(int *)h->opaque;
    q_free(h);
    return v;
}",
    );
    assert!(
        !loaded_void.safe(),
        "dereferencing cast of void* loaded from tracked owner must stay non-Safe: {}",
        loaded_void.summary()
    );

    // `void *` cast to `struct Item *` on a tracked allocation with alias peer.
    let aliased_void = run_custody(
        "\
void subject(struct Item *peer) {
    void *raw = q_alloc();
    ((struct Item *)raw)->value = peer->value;
    q_free(raw);
}",
    );
    assert!(
        !aliased_void.safe(),
        "struct member write through cast of void* with alias peer must stay non-Safe: {}",
        aliased_void.summary()
    );

    // `void *` cast to `volatile int *`.
    let volatile_void = run_custody(
        "\
void subject(void *raw) {
    *(volatile int *)raw = 1;
}",
    );
    assert!(
        !volatile_void.safe(),
        "dereferencing volatile cast of void* must stay non-Safe: {}",
        volatile_void.summary()
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: incomplete/opaque, union, or volatile member
// ---------------------------------------------------------------------------

#[test]
fn incomplete_union_or_unclassified_member_access_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // Pointer-typed member to an incomplete/opaque struct written from an
    // uncontracted source.
    let incomplete_member = run_custody(
        "\
void subject(struct Holder *h) {
    h->incomplete = opaque_incomplete();
}",
    );
    assert!(
        !incomplete_member.safe(),
        "unclassified incomplete-struct pointer member write must stay non-Safe: {}",
        incomplete_member.summary()
    );

    // Pointer-valued store through a union member (`Outcome::RefusedPointerStore`).
    let union_pointer_member = run_custody(
        "\
void subject(union MixedUnion *u) {
    u->ptr = 0;
}",
    );
    assert!(
        !union_pointer_member.safe(),
        "pointer-typed union member store must stay non-Safe: {}",
        union_pointer_member.summary()
    );

    // Union bit-field member write (`MemberStorage::UnionBitfield`).
    let union_bitfield = run_custody(
        "\
void subject(union BitUnion *ub) {
    ub->bits = 1;
}",
    );
    assert!(
        !union_bitfield.safe(),
        "union bit-field member write must stay non-Safe: {}",
        union_bitfield.summary()
    );

    // `volatile` scalar member write.
    let volatile_member = run_custody(
        "\
void subject(struct VolatileItem *v) {
    v->flag = 1;
}",
    );
    assert!(
        !volatile_member.safe(),
        "volatile member write must stay non-Safe: {}",
        volatile_member.summary()
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: dereference of computed `char *` offset
// ---------------------------------------------------------------------------

#[test]
fn dereference_of_computed_char_offset_stays_non_safe() {
    if !clang_available() {
        return;
    }

    // Type-punned read of a computed `char *` byte offset on a tracked allocation.
    let punned_read = run_custody(
        "\
int subject(size_t off) {
    char *buf = (char *)q_alloc();
    int v = *(int *)(buf + off);
    q_free(buf);
    return v;
}",
    );
    assert!(
        !punned_read.safe(),
        "type-punned read of computed char* offset must stay non-Safe: {}",
        punned_read.summary()
    );

    // Type-punned write of a computed `char *` byte offset.
    let punned_write = run_custody(
        "\
void subject(char *buf, size_t off) {
    *(int *)(buf + off) = 7;
}",
    );
    assert!(
        !punned_write.safe(),
        "type-punned write of computed char* offset must stay non-Safe: {}",
        punned_write.summary()
    );

    // Computed `char *` byte offset write over a tracked `struct Item *` cast.
    let struct_byte_offset = run_custody(
        "\
void subject(size_t off) {
    struct Item *item = (struct Item *)q_alloc();
    *((char *)item + off) = 1;
    q_free(item);
}",
    );
    assert!(
        !struct_byte_offset.safe(),
        "dereference of computed char* offset over struct* must stay non-Safe: {}",
        struct_byte_offset.summary()
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: fully typed scalar member read/write certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn fully_typed_scalar_member_read_write_certifies_safe() {
    if !clang_available() {
        return;
    }

    let struct_scalar = run_custody(
        "\
int subject(struct Item *item) {
    int prev = item->value;
    item->value = prev + 1;
    item->count = item->count + 1;
    return item->value;
}",
    );
    assert!(
        struct_scalar.safe(),
        "fully typed scalar member read/write on complete struct formal must certify Safe: {}",
        struct_scalar.summary()
    );

    let pointer_scalar = run_custody(
        "\
int subject(int *p) {
    *p = *p + 1;
    return *p;
}",
    );
    assert!(
        pointer_scalar.safe(),
        "fully typed scalar pointer dereference read/write must certify Safe: {}",
        pointer_scalar.summary()
    );
}

/// Every case above, replayed and pinned by
/// `locks/indirect_untyped_single_access.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "indirect_untyped_single_access",
        "subject",
        "indirect_untyped_single_access",
        &verdict_lock::canonical_contracts_sha256(&[(
            "indirect_untyped_single_access.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "cast_of_void_pointer_single_access_stays_non_safe",
                cast_of_void_pointer_single_access_stays_non_safe as fn(),
            ),
            (
                "incomplete_union_or_unclassified_member_access_stays_non_safe",
                incomplete_union_or_unclassified_member_access_stays_non_safe as fn(),
            ),
            (
                "dereference_of_computed_char_offset_stays_non_safe",
                dereference_of_computed_char_offset_stays_non_safe as fn(),
            ),
            (
                "fully_typed_scalar_member_read_write_certifies_safe",
                fully_typed_scalar_member_read_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/indirect_untyped_single_access.verdicts.lock"
    ));
}

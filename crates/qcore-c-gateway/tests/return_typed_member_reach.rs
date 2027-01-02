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

//! Card `RETURN-POSITION-TYPED-MEMBER-REACH`: conformance boundary for
//! return-position typed member reads (`return s->a;`, `return s->in.x;`,
//! `return s->next->a;`).
//!
//! - Negative fail-closed controls:
//!   1. Returning a scalar field from a freed struct
//!      (`q_free(s); return s->a;`) stays non-`Safe`.
//!   2. Returning a scalar field from an unchecked nullable allocation
//!      (`struct S *s = q_nullable_alloc(); return s->a;`) stays non-`Safe`.
//!   3. Returning a pointer field (`return s->next;`) on tracked `s` without
//!      release stays non-`Safe`.
//!   4. Returning through a `void *` cast-offset
//!      (`return *(int *)((char *)p + 4);`) on tracked `p` stays non-`Safe`.
//!   5. Returning a union-punned pointer member (`return u->p;`) stays
//!      non-`Safe`.
//!   6. Returning through an untyped (`void *`) pointer chain stays non-`Safe`.
//! - Positive controls:
//!   7. Returning a typed scalar member (`return s->a;`) from an untracked
//!   formal `struct S *s` certifies `Safe` (with certificate recheck).
//!   8. Returning a nested value member (`return s->in.x;`) from an untracked
//!   formal `struct S *s` certifies `Safe` (with certificate recheck).
//!   9. Returning a typed scalar member chain (`return s->next->a;`) from an
//!   untracked formal `struct S *s` certifies `Safe` (with certificate
//!   recheck).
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

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct Inner {
    int x;
};
struct S {
    int a;
    size_t len;
    struct Inner in;
    struct S *next;
};
struct RawChain {
    void *next;
};
union Punned {
    int *p;
    unsigned long long n;
};
void *q_alloc(void);
void *q_nullable_alloc(void);
void q_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_nullable_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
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
        "return_typed_member_reach.qcore".to_owned(),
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
// 1. Negative control: returning a scalar field from a freed struct stays
//    non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_scalar_field_from_freed_struct_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    struct S *s = q_alloc();
    q_free(s);
    return s->a;
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning a scalar field from a freed struct must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative control: returning a scalar field from an unchecked nullable
//    allocation stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_scalar_field_from_unchecked_nullable_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    struct S *s = q_nullable_alloc();
    return s->a;
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning a scalar field from an unchecked nullable allocation must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative control: returning a pointer field on tracked s without release
//    stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_pointer_field_on_tracked_base_without_release_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
struct S *subject(void) {
    struct S *s = q_alloc();
    return s->next;
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning a pointer field on tracked s without release must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Negative control: returning through a void * cast-offset on tracked p
//    stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_through_void_cast_offset_on_tracked_pointer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    void *p = q_alloc();
    return *(int *)((char *)p + 4);
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning through a void * cast-offset on tracked p must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Negative control: returning a union-punned pointer member stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_union_punned_pointer_member_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "int *subject(union Punned *u) { return u->p; }";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning a union-punned pointer member must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 6. Negative control: returning through an untyped (void *) pointer chain
//    stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn return_through_untyped_pointer_chain_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void) { struct RawChain *r = q_alloc(); int v = *(int *)((char *)r->next + 4); q_free(r); return v; }";
    let res = run(source);
    assert!(
        !res.safe(),
        "returning through an untyped void * pointer chain must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 7. Positive control: returning a typed scalar member from an untracked
//    formal struct S *s certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn return_typed_scalar_member_from_untracked_formal_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(struct S *s) { return s->a; }";
    let res = run(source);
    assert!(
        res.safe(),
        "returning typed scalar member s->a from untracked formal must certify Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 8. Positive control: returning a nested value member from an untracked
//    formal struct S *s certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn return_nested_value_member_from_untracked_formal_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(struct S *s) { return s->in.x; }";
    let res = run(source);
    assert!(
        res.safe(),
        "returning nested value member s->in.x from untracked formal must certify Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 9. Positive control: returning a typed scalar member chain from an untracked
//    formal struct S *s certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn return_typed_scalar_member_chain_from_untracked_formal_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(struct S *s) { return s->next->a; }";
    let res = run(source);
    assert!(
        res.safe(),
        "returning typed scalar member chain s->next->a from untracked formal must certify Safe: {source}\n{res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_typed_member_reach.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_typed_member_reach",
        "subject",
        "return_typed_member_reach",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_typed_member_reach.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "return_scalar_field_from_freed_struct_stays_non_safe",
                return_scalar_field_from_freed_struct_stays_non_safe as fn(),
            ),
            (
                "return_scalar_field_from_unchecked_nullable_alloc_stays_non_safe",
                return_scalar_field_from_unchecked_nullable_alloc_stays_non_safe as fn(),
            ),
            (
                "return_pointer_field_on_tracked_base_without_release_stays_non_safe",
                return_pointer_field_on_tracked_base_without_release_stays_non_safe as fn(),
            ),
            (
                "return_through_void_cast_offset_on_tracked_pointer_stays_non_safe",
                return_through_void_cast_offset_on_tracked_pointer_stays_non_safe as fn(),
            ),
            (
                "return_union_punned_pointer_member_stays_non_safe",
                return_union_punned_pointer_member_stays_non_safe as fn(),
            ),
            (
                "return_through_untyped_pointer_chain_stays_non_safe",
                return_through_untyped_pointer_chain_stays_non_safe as fn(),
            ),
            (
                "return_typed_scalar_member_from_untracked_formal_certifies_safe",
                return_typed_scalar_member_from_untracked_formal_certifies_safe as fn(),
            ),
            (
                "return_nested_value_member_from_untracked_formal_certifies_safe",
                return_nested_value_member_from_untracked_formal_certifies_safe as fn(),
            ),
            (
                "return_typed_scalar_member_chain_from_untracked_formal_certifies_safe",
                return_typed_scalar_member_chain_from_untracked_formal_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_typed_member_reach.verdicts.lock"
    ));
}

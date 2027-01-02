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

//! Card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (gateway rules 10t / 11d / 118):
//! a typed-place root bound to a possibly-null borrowed alias, a tracked
//! identity that is not a single live non-null identity (freed, nullable, or
//! multi-target ambiguous), an ineligible root (address-taken `&r` or
//! shadowed), or a root with a bound place rooted at it stays refused
//! fail-closed (never `Safe`).
//!
//! Positive controls confirm that a null-checked live tracked root and a
//! non-null borrowed-result root certify `Safe` with certificate recheck.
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
struct Inner { void *p; int x; };
struct Node { int a; struct Inner in; struct Node *next; };
void *x_get(void *p);
void *x_find(void *p);
void *x_alloc(void);
void *x_alloc_nullable(void);
void x_free(void *p);
void x_observe(void *p);
void x_make(void **dst);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn x_get(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn x_find(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_interior(p, nullable);
};

extern fn x_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn x_alloc_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn x_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn x_make(dst: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(dst, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "bound_root_nullable_or_tracked.qcore".to_owned(),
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
// Class 1: Possibly-null borrowed alias / nullable derived result (fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn unguarded_nullable_derived_root_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Node *p) { struct Node *r = x_find(p); r->a = 1; }",
        "void subject(struct Node *p) { struct Node *r = x_find(p); r->in.x = 1; }",
        "void subject(struct Node *p) { struct Node *r = x_find(p); x_observe(&r->in); }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "unguarded nullable derived root must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Class 2: Non-live, nullable, or multi-target tracked identity (fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn unguarded_nullable_tracked_root_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct Node *r = x_alloc_nullable(); r->a = 1; x_free(r); }",
        "void subject(void) { struct Node *r = x_alloc_nullable(); r->in.x = 1; x_free(r); }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "unguarded nullable tracked root must never certify Safe: {source}\n{res:?}"
        );
    }
}

#[test]
fn freed_tracked_root_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct Node *r = x_alloc(); x_free(r); r->a = 1; }",
        "void subject(void) { struct Node *r = x_alloc(); x_free(r); r->in.x = 1; }",
        "void subject(void) { struct Node *r = x_alloc(); x_free(r); x_observe(&r->in); }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "freed tracked root must never certify Safe: {source}\n{res:?}"
        );
    }
}

#[test]
fn multi_target_branch_joined_tracked_root_with_partial_release_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int cond) {\n\
         struct Node *a = x_alloc();\n\
         struct Node *b = x_alloc();\n\
         struct Node *r;\n\
         if (cond) { r = a; x_free(a); } else { r = b; }\n\
         r->a = 1;\n\
         if (!cond) { x_free(b); }\n\
         }",
        "void subject(int cond) {\n\
         struct Node *a = x_alloc();\n\
         struct Node *b = x_alloc();\n\
         struct Node *r;\n\
         if (cond) { r = a; } else { r = b; x_free(b); }\n\
         r->in.x = 1;\n\
         if (cond) { x_free(a); }\n\
         }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "multi-target branch-joined tracked root with partial release must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Class 3: Ineligible root — address-taken `&r` or shadowed (fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn address_taken_root_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         struct Node **slot = &r;\n\
         r->a = 1;\n\
         x_observe(slot);\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         struct Node **slot = &r;\n\
         r->in.x = 1;\n\
         x_observe(slot);\n\
         }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "address-taken root must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Class 4: Root with a bound place rooted at it (fail-closed)
// ---------------------------------------------------------------------------

#[test]
fn rooted_place_bound_root_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_make(&r->in.p);\n\
         r->a = 1;\n\
         }",
        "void subject(struct Node *o) {\n\
         struct Node *r = x_get(o);\n\
         x_make(&r->in.p);\n\
         r->in.x = 1;\n\
         }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "root with bound rooted place must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: null-checked live tracked root and non-null borrowed root
// ---------------------------------------------------------------------------

#[test]
fn null_checked_live_tracked_root_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    let res = run("void subject(void) {\n\
         struct Node *r = x_alloc_nullable();\n\
         if (!r) return;\n\
         r->a = 1;\n\
         x_free(r);\n\
         }");
    assert_eq!(
        res.status,
        AnalysisStatus::Safe,
        "null-checked live tracked root must certify Safe with rechecked certificate: {res:?}"
    );
}

#[test]
fn non_null_borrowed_result_root_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct Node *o) { struct Node *r = x_get(o); r->a = 1; }",
        "void subject(struct Node *o) { struct Node *r = x_find(o); if (!r) return; r->a = 1; }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "non-null borrowed-result root must certify Safe with rechecked certificate: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/bound_root_nullable_or_tracked.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bound_root_nullable_or_tracked",
        "subject",
        "bound_root_nullable_or_tracked",
        &verdict_lock::canonical_contracts_sha256(&[(
            "bound_root_nullable_or_tracked.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "unguarded_nullable_derived_root_stays_refused",
                unguarded_nullable_derived_root_stays_refused as fn(),
            ),
            (
                "unguarded_nullable_tracked_root_stays_refused",
                unguarded_nullable_tracked_root_stays_refused as fn(),
            ),
            (
                "freed_tracked_root_stays_refused",
                freed_tracked_root_stays_refused as fn(),
            ),
            (
                "multi_target_branch_joined_tracked_root_with_partial_release_stays_refused",
                multi_target_branch_joined_tracked_root_with_partial_release_stays_refused
                    as fn(),
            ),
            (
                "address_taken_root_stays_refused",
                address_taken_root_stays_refused as fn(),
            ),
            (
                "rooted_place_bound_root_stays_refused",
                rooted_place_bound_root_stays_refused as fn(),
            ),
            (
                "null_checked_live_tracked_root_certifies_safe",
                null_checked_live_tracked_root_certifies_safe as fn(),
            ),
            (
                "non_null_borrowed_result_root_certifies_safe",
                non_null_borrowed_result_root_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/bound_root_nullable_or_tracked.verdicts.lock"
    ));
}

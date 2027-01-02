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

//! Card CG10-RESULT-HOLDER-DESTRUCTOR-MEMBER-EFFECT (gateway rules 13e, 38j,
//! 74a, 74aa): derived result-holder retention (`retained_by` /
//! `member_effect`) requires an explicit premise on each destructor's member
//! effect — if a destructor destroys the holder without freeing the retained
//! member (or if the caller releases the retained member separately after
//! storing it into a holder and then destroys the holder), it must stay
//! fail-closed (never `Safe` on a leak or double-release), while a properly
//! matched holder destructor or non-escaped local release certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Storing a `q_alloc()` member into a `q_alloc()` holder (`h->p = b;`)
//!      and freeing `h` with a plain `q_free(h)` or raw `free(h)` (which does
//!      not free `h->p`) stays non-`Safe`.
//!   2. Freeing `b` separately AND passing `h` to a destructor that also frees
//!      `h->p` (same-TU member-releasing destructor, declared destructor
//!      without member-effect premise, or via a same-TU result-holder helper)
//!      stays non-`Safe`.
//!   3. Passing `h` to an uncontracted holder destructor stays `Unknown`.
//! - Positive controls:
//!   4. Freeing `b` and `h` independently without storing `b` into `h`
//!   certifies `Safe` (with certificate recheck).
//!   5. Balanced holder create/destroy with no unmodeled member retention
//!   (e.g., null/scalar member only) certifies `Safe` (with certificate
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
struct Holder {
    int tag;
    void *p;
};
void *q_alloc(void);
void q_free(void *p);
void free(void *p);
void h_destroy_decl(struct Holder *h);
void uncontracted_destroy(struct Holder *h);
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
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn h_destroy_decl(h: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nullable);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "result_holder_destructor_effect.qcore".to_owned(),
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

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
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
// 1. Negative control: storing owned member into holder and freeing holder
//    with plain q_free(h) or free(h) (which does not free h->p) stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn plain_holder_free_with_retained_member_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             void *b = q_alloc();\n\
             h->p = b;\n\
             q_free(h);\n\
         }",
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             void *b = q_alloc();\n\
             h->p = b;\n\
             free(h);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "plain holder free without freeing retained member must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative control: freeing member separately and then passing holder to
//    a destructor that also frees h->p stays non-Safe (no double-release Safe)
// ---------------------------------------------------------------------------

#[test]
fn separate_member_free_with_member_releasing_destructor_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Same-TU destructor that releases both h->p and h (rule 5k P4).
        "void h_destroy_member(struct Holder *h) { q_free(h->p); q_free(h); }\n\
         void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             void *b = q_alloc();\n\
             h->p = b;\n\
             q_free(b);\n\
             h_destroy_member(h);\n\
         }",
        // Declared destructor without an explicit member-effect premise.
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             void *b = q_alloc();\n\
             h->p = b;\n\
             q_free(b);\n\
             h_destroy_decl(h);\n\
         }",
        // Same-TU result-holder helper (rules 74a / 74aa): separate release of
        // retained member either before or after member-releasing destructor
        // must stay non-Safe.
        "struct Holder *make_holder(void *p) {\n\
             struct Holder *h = q_alloc();\n\
             h->p = p;\n\
             return h;\n\
         }\n\
         void h_destroy_member(struct Holder *h) { q_free(h->p); q_free(h); }\n\
         void subject(void) {\n\
             void *b = q_alloc();\n\
             struct Holder *h = make_holder(b);\n\
             q_free(b);\n\
             h_destroy_member(h);\n\
         }",
        "struct Holder *make_holder(void *p) {\n\
             struct Holder *h = q_alloc();\n\
             h->p = p;\n\
             return h;\n\
         }\n\
         void h_destroy_member(struct Holder *h) { q_free(h->p); q_free(h); }\n\
         void subject(void) {\n\
             void *b = q_alloc();\n\
             struct Holder *h = make_holder(b);\n\
             h_destroy_member(h);\n\
             q_free(b);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "double-release hazard via separate member free + holder destructor must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative control: uncontracted holder destructor stays Unknown
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_holder_destructor_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             void *b = q_alloc();\n\
             h->p = b;\n\
             uncontracted_destroy(h);\n\
         }",
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             h->p = 0;\n\
             uncontracted_destroy(h);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            res.unknown() && !res.safe(),
            "uncontracted holder destructor must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive control: independent local release without storing b into h
//    certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn independent_local_release_without_store_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    struct Holder *h = q_alloc();
    void *b = q_alloc();
    q_free(b);
    q_free(h);
}";
    let res = run(source);
    assert!(
        res.safe(),
        "independent local release of b and h without storing b into h must certify Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Positive control: balanced holder create/destroy with no unmodeled
//    member retention certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn balanced_holder_create_destroy_without_member_retention_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             struct Holder *h = q_alloc();\n\
             h->tag = 1;\n\
             h->p = 0;\n\
             q_free(h);\n\
         }",
        "struct Holder *make_empty_holder(void) {\n\
             struct Holder *h = q_alloc();\n\
             h->tag = 1;\n\
             h->p = 0;\n\
             return h;\n\
         }\n\
         void subject(void) {\n\
             struct Holder *h = make_empty_holder();\n\
             h_destroy_decl(h);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "balanced holder create/destroy without unmodeled member retention must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/result_holder_destructor_effect.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "result_holder_destructor_effect",
        "subject",
        "result_holder_destructor_effect",
        &verdict_lock::canonical_contracts_sha256(&[(
            "result_holder_destructor_effect.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "plain_holder_free_with_retained_member_stays_non_safe",
                plain_holder_free_with_retained_member_stays_non_safe as fn(),
            ),
            (
                "separate_member_free_with_member_releasing_destructor_stays_non_safe",
                separate_member_free_with_member_releasing_destructor_stays_non_safe as fn(),
            ),
            (
                "uncontracted_holder_destructor_stays_unknown",
                uncontracted_holder_destructor_stays_unknown as fn(),
            ),
            (
                "independent_local_release_without_store_certifies_safe",
                independent_local_release_without_store_certifies_safe as fn(),
            ),
            (
                "balanced_holder_create_destroy_without_member_retention_certifies_safe",
                balanced_holder_create_destroy_without_member_retention_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/result_holder_destructor_effect.verdicts.lock"
    ));
}

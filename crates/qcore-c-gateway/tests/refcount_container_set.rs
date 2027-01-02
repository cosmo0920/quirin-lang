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

//! Card REFCOUNT-CONTAINER-REFERENCE-SET (gateway rules 13b, 13c): a
//! container-destroy call that drops references held inside a caller's
//! container is not stated in the reference-count contract vocabulary (C04.17),
//! so storing a `ref_new()` or `ref_keep(p)` handle into a container and
//! calling an uncontracted or plain container-destroy function without an
//! explicit local `ref_drop` must stay non-`Safe`, while explicit local
//! `ref_drop` certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Pushing a `ref_new()` or `ref_keep(p)` handle into a container via an
//!      uncontracted `container_push_uncontracted(c, r);` and destroying the
//!      container (`container_destroy_uncontracted(c);`,
//!      `container_destroy_plain(c);`, or `container_destroy_released(c);`)
//!      without an explicit local `ref_drop` stays non-`Safe` (`Unknown`).
//!   2. Pushing a `ref_new()` or `ref_keep(p)` handle into a container via a
//!      `Borrowed`-contracted `container_push_borrowed(c, r);` and destroying
//!      the container via an uncontracted `container_destroy_uncontracted(c);`
//!      stays non-`Safe` (`Unknown`), and via a plain `container_destroy_plain(c);`
//!      or `container_destroy_released(c);` stays non-`Safe` (`Leak`).
//!   3. Calling an uncontracted `container_destroy_uncontracted(c);` even with
//!      an explicit local `ref_drop(r);` still stays non-`Safe` (`Unknown`).
//! - Positive control:
//!   4. Local `void *r = ref_new(); ref_use(r); ref_drop(r);` (and
//!   `void *r = ref_keep(p); ref_use(r); ref_drop(r);`) certifies `Safe`
//!   (with certificate recheck).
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
struct Container {
    void *head;
    size_t count;
};
void *ref_new(void);
void *ref_keep(void *p);
void ref_use(void *p);
void ref_drop(void *p);
void container_push_uncontracted(struct Container *c, void *r);
void container_push_borrowed(struct Container *c, void *r);
void container_destroy_uncontracted(struct Container *c);
void container_destroy_plain(struct Container *c);
void container_destroy_released(struct Container *c);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn ref_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn ref_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ref_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn ref_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn container_push_borrowed(c: ptr<mut, u8>, r: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(r);
    ensures normal resource_return_none();
};

extern fn container_destroy_plain(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_none();
};

extern fn container_destroy_released(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(c, nullable);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_container_set.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic refcount container contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent REFCOUNT-CONTAINER-REFERENCE-SET test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    /// Printed by a failed assertion.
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
// 1. Negative fail-closed control: uncontracted container_push + container
//    destroy without explicit local ref_drop stays non-Safe (Unknown)
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_container_push_and_destroy_without_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_uncontracted(c, r);\n\
             container_destroy_uncontracted(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_uncontracted(c, r);\n\
             container_destroy_uncontracted(c);\n\
         }",
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_uncontracted(c, r);\n\
             container_destroy_plain(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_uncontracted(c, r);\n\
             container_destroy_released(c);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "uncontracted container push + destroy without drop must stay Unknown, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: Borrowed-contracted container_push +
//    container destroy without explicit local ref_drop stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn borrowed_container_push_and_uncontracted_destroy_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_borrowed(c, r);\n\
             container_destroy_uncontracted(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_borrowed(c, r);\n\
             container_destroy_uncontracted(c);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "borrowed container push + uncontracted destroy must stay Unknown, got {result:?} for:\n{source}"
        );
    }
}

#[test]
fn borrowed_container_push_and_plain_destroy_without_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_borrowed(c, r);\n\
             container_destroy_plain(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_borrowed(c, r);\n\
             container_destroy_plain(c);\n\
         }",
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_borrowed(c, r);\n\
             container_destroy_released(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_borrowed(c, r);\n\
             container_destroy_released(c);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe(),
            "borrowed container push + plain destroy without drop must stay non-Safe, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: uncontracted container destroy stays
//    non-Safe even when an explicit local ref_drop is also present
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_container_destroy_even_with_local_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Container *c) {\n\
             void *r = ref_new();\n\
             container_push_borrowed(c, r);\n\
             ref_drop(r);\n\
             container_destroy_uncontracted(c);\n\
         }",
        "void subject(struct Container *c, void *p) {\n\
             void *r = ref_keep(p);\n\
             container_push_uncontracted(c, r);\n\
             ref_drop(r);\n\
             container_destroy_plain(c);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "uncontracted container call must stay Unknown even with local ref_drop, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive control: explicit local ref_new/ref_keep + ref_use + ref_drop
//    certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn explicit_local_ref_drop_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) {\n\
             void *r = ref_new();\n\
             ref_use(r);\n\
             ref_drop(r);\n\
         }",
        "void subject(void *p) {\n\
             void *r = ref_keep(p);\n\
             ref_use(r);\n\
             ref_drop(r);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            result.safe(),
            "explicit local ref_drop must certify Safe, got {result:?} for:\n{source}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/refcount_container_set.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_container_set",
        "subject",
        "refcount_container_set",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_container_set.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_container_push_and_destroy_without_drop_stays_non_safe",
                uncontracted_container_push_and_destroy_without_drop_stays_non_safe as fn(),
            ),
            (
                "borrowed_container_push_and_uncontracted_destroy_stays_non_safe",
                borrowed_container_push_and_uncontracted_destroy_stays_non_safe as fn(),
            ),
            (
                "borrowed_container_push_and_plain_destroy_without_drop_stays_non_safe",
                borrowed_container_push_and_plain_destroy_without_drop_stays_non_safe as fn(),
            ),
            (
                "uncontracted_container_destroy_even_with_local_drop_stays_non_safe",
                uncontracted_container_destroy_even_with_local_drop_stays_non_safe as fn(),
            ),
            (
                "explicit_local_ref_drop_certifies_safe",
                explicit_local_ref_drop_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/refcount_container_set.verdicts.lock"));
}

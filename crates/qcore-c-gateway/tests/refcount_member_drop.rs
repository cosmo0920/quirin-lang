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

//! Card REFCOUNT-MEMBER-REFERENCE-DROP (gateway rule 13b): dropping a
//! reference-counted handle stored in a struct member (`ref_drop(owner->item);`)
//! inside an owner's destructor must stay refused fail-closed (`!safe()`),
//! because member-held reference drops are outside the local reference-count
//! tracking route; while balanced local `ref_keep(p); ref_drop(p);` and
//! `void *p = ref_new(); ref_drop(p);` certify `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Dropping a member-held reference (`ref_drop(owner->item);`), including
//!      nullable drops, member nullification + owner release, and macro-style
//!      block-scope copies (`void *tmp = owner->item; ref_drop(tmp);`), stays
//!      refused (`Unknown`, never `Safe`).
//!   2. Dropping a member-held reference under an `if (owner->item)` null guard
//!      (both non-nullable and nullable drops, direct and via local copy) stays
//!      refused (`Unknown`, never `Safe`).
//!   3. Unbalanced local `ref_keep(p)` without `ref_drop(p)` (and unbalanced
//!      `ref_new()` without `ref_drop(p)`) stays non-`Safe`.
//! - Positive controls:
//!   4. Balanced local `ref_keep(p); ref_drop(p);` (and through the kept
//!   result, and with nullable drop) and balanced local
//!   `void *p = ref_new(); ref_drop(p);` certify `Safe` (with certificate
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
struct Item {
    int refcnt;
};
struct Owner {
    struct Item *item;
};
void *ref_new(void);
void *ref_new_nullable(void);
void *ref_keep(void *p);
void ref_use(void *p);
void ref_drop(void *p);
void ref_drop_nullable(void *p);
void owner_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn ref_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_return_kind(reference);
};

extern fn ref_new_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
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

extern fn ref_drop_nullable(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p, nullable);
    ensures normal resource_return_none();
};

extern fn owner_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_member_drop.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent REFCOUNT-MEMBER-REFERENCE-DROP test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn mentions(&self, key: &str) -> bool {
        self.diagnostics.iter().any(|diag| diag.contains(key))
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
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative control: dropping a member-held reference in an owner's
//    destructor stays refused fail-closed (`!safe()`, `Unknown`)
// ---------------------------------------------------------------------------

#[test]
fn member_reference_drop_in_destructor_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        // Direct member drop: `ref_drop(owner->item);`
        "void subject(struct Owner *owner) {\n\
             ref_drop(owner->item);\n\
         }",
        // Destructor drops member reference, clears member, and frees owner.
        "void subject(struct Owner *owner) {\n\
             ref_drop(owner->item);\n\
             owner->item = 0;\n\
             owner_free(owner);\n\
         }",
        // Nullable reference drop on a member still refuses (member-held ref).
        "void subject(struct Owner *owner) {\n\
             ref_drop_nullable(owner->item);\n\
         }",
        // Macro-style block-scope copy of a member before dropping.
        "void subject(struct Owner *owner) {\n\
             void *tmp = owner->item;\n\
             ref_drop(tmp);\n\
         }",
        // Macro-style block-scope copy with nullable drop.
        "void subject(struct Owner *owner) {\n\
             void *tmp = owner->item;\n\
             ref_drop_nullable(tmp);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown(),
            "member-held reference drop must stay refused fail-closed (Unknown): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative control: dropping a member-held reference after `if (owner->item)`
//    null guard stays refused fail-closed (`!safe()`, `Unknown`)
// ---------------------------------------------------------------------------

#[test]
fn member_reference_drop_under_null_guard_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Owner *owner) {\n\
             if (owner->item) {\n\
                 ref_drop(owner->item);\n\
             }\n\
         }",
        "void subject(struct Owner *owner) {\n\
             if (owner->item != 0) {\n\
                 ref_drop(owner->item);\n\
                 owner->item = 0;\n\
             }\n\
         }",
        "void subject(struct Owner *owner) {\n\
             if (owner->item) {\n\
                 ref_drop_nullable(owner->item);\n\
             }\n\
         }",
        "void subject(struct Owner *owner) {\n\
             void *tmp = owner->item;\n\
             if (tmp) {\n\
                 ref_drop(tmp);\n\
             }\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown(),
            "null-guarded member-held reference drop must stay refused fail-closed (Unknown): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative control: unbalanced local `ref_keep(p)` without `ref_drop(p)`
//    stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn unbalanced_local_keep_without_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void *p) {\n\
             ref_keep(p);\n\
         }",
        "void subject(void *p) {\n\
             ref_keep(p);\n\
             ref_keep(p);\n\
             ref_drop(p);\n\
         }",
        "void subject(void) {\n\
             void *p = ref_new();\n\
             ref_use(p);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.mentions("Leak"),
            "unbalanced local reference keep/acquire must stay non-Safe (Leak): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive control: balanced local `ref_keep(p); ref_drop(p);` and
//    `void *p = ref_new(); ref_drop(p);` certify Safe
// ---------------------------------------------------------------------------

#[test]
fn balanced_local_keep_and_drop_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void *p) {\n\
             ref_keep(p);\n\
             ref_drop(p);\n\
         }",
        "void subject(void *p) {\n\
             void *q = ref_keep(p);\n\
             ref_drop(q);\n\
         }",
        "void subject(void *p) {\n\
             ref_keep(p);\n\
             ref_drop_nullable(p);\n\
         }",
        "void subject(void) {\n\
             void *p = ref_new();\n\
             ref_drop(p);\n\
         }",
        "void subject(void) {\n\
             void *p = ref_new_nullable();\n\
             ref_drop_nullable(p);\n\
         }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "balanced local reference keep/acquire and drop must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/refcount_member_drop.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_member_drop",
        "subject",
        "refcount_member_drop",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_member_drop.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "member_reference_drop_in_destructor_stays_non_safe",
                member_reference_drop_in_destructor_stays_non_safe as fn(),
            ),
            (
                "member_reference_drop_under_null_guard_stays_non_safe",
                member_reference_drop_under_null_guard_stays_non_safe as fn(),
            ),
            (
                "unbalanced_local_keep_without_drop_stays_non_safe",
                unbalanced_local_keep_without_drop_stays_non_safe as fn(),
            ),
            (
                "balanced_local_keep_and_drop_certifies_safe",
                balanced_local_keep_and_drop_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/refcount_member_drop.verdicts.lock"));
}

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

//! Card REFCOUNT-KEEP-INTO-PLACE (gateway rule 13b): storing a refcount `keep`
//! result straight into a struct member (`owner->item = ref_keep(p);`) or
//! calling `ref_keep` on a non-plain-name operand (`ref_keep(owner->item)`)
//! must stay refused fail-closed (`!safe()`), and a discarded `ref_keep(p);`
//! without a matching drop must stay non-`Safe`, while storing into a local
//! variable and balancing with `ref_drop` certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. `owner->item = ref_keep(p);` (and member/deref non-plain destinations,
//!      with or without a later `ref_drop(p);`) stays non-`Safe`.
//!   2. `void *q = ref_keep(owner->item); ref_drop(q);` (non-plain-name
//!      operand) stays non-`Safe`.
//!   3. `ref_keep(p);` with discarded result and no drop stays non-`Safe`.
//! - Positive control:
//!   4. `void *q = ref_keep(p); ref_drop(q);` on a formal `void *p` certifies
//!   `Safe` (with certificate recheck).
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
struct Owner {
    void *item;
};
void *ref_keep(void *p);
void ref_drop(void *p);
void ref_use(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn ref_keep(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_kept(p);
    ensures normal resource_return_alias(p, nonnull);
};

extern fn ref_drop(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_reference_dropped(p);
    ensures normal resource_return_none();
};

extern fn ref_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "refcount_keep_into_place.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic refcount contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent REFCOUNT-KEEP-INTO-PLACE test: {reason}");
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
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. }))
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
// 1. Negative fail-closed control: storing ref_keep result straight into a
//    struct member (or other non-plain place) stays refused (!safe())
// ---------------------------------------------------------------------------

#[test]
fn keep_straight_into_member_place_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Owner *owner, void *p) {\n\
             owner->item = ref_keep(p);\n\
         }",
        "void subject(struct Owner *owner, void *p) {\n\
             owner->item = ref_keep(p);\n\
             ref_drop(p);\n\
         }",
        "void subject(void **out, void *p) {\n\
             *out = ref_keep(p);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "keep into non-plain place must stay refused Unknown, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: calling ref_keep on a non-plain-name
//    operand stays refused (!safe())
// ---------------------------------------------------------------------------

#[test]
fn keep_of_non_plain_name_operand_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Owner *owner) {\n\
             void *q = ref_keep(owner->item);\n\
             ref_drop(q);\n\
         }",
        "void subject(struct Owner *owner) {\n\
             void *q = ref_keep(owner->item);\n\
             ref_use(q);\n\
         }",
        "void subject(struct Owner *owner) {\n\
             ref_keep(owner->item);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            !result.safe() && result.unknown(),
            "keep of non-plain operand must stay refused Unknown, got {result:?} for:\n{source}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: discarded ref_keep(p) without drop stays
//    non-Safe
// ---------------------------------------------------------------------------

#[test]
fn discarded_keep_without_drop_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let result = run("void subject(void *p) {\n\
             ref_keep(p);\n\
         }");
    assert!(
        !result.safe() && result.has_leak(),
        "discarded ref_keep(p) without drop must stay non-Safe with Leak, got {result:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive control: storing ref_keep(p) into a local and balancing with
//    ref_drop certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn keep_into_local_balanced_with_drop_is_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void *p) {\n\
             void *q = ref_keep(p);\n\
             ref_drop(q);\n\
         }",
        "void subject(void *p) {\n\
             void *q = ref_keep(p);\n\
             ref_use(q);\n\
             ref_drop(q);\n\
         }",
        "void subject(void *p) {\n\
             ref_keep(p);\n\
             ref_drop(p);\n\
         }",
    ] {
        let result = run(source);
        assert!(
            result.safe(),
            "balanced keep into plain local and drop must certify Safe, got {result:?} for:\n{source}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/refcount_keep_into_place.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_keep_into_place",
        "subject",
        "refcount_keep_into_place",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_keep_into_place.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "keep_straight_into_member_place_stays_non_safe",
                keep_straight_into_member_place_stays_non_safe as fn(),
            ),
            (
                "keep_of_non_plain_name_operand_stays_non_safe",
                keep_of_non_plain_name_operand_stays_non_safe as fn(),
            ),
            (
                "discarded_keep_without_drop_stays_non_safe",
                discarded_keep_without_drop_stays_non_safe as fn(),
            ),
            (
                "keep_into_local_balanced_with_drop_is_safe",
                keep_into_local_balanced_with_drop_is_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/refcount_keep_into_place.verdicts.lock"));
}

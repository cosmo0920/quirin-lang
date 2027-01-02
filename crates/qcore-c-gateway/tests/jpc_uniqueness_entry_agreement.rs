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

//! Card `JPC-UNIQUENESS-ENTRY-AGREEMENT-UNSTATED`:
//! exercises the entry-agreement condition for acyclic fixed-point uniqueness
//! (`QCore.JpcUniquenessEntryAgreement`) and canonical empty-entry seeding
//! (`legacy_joined_provenance::entry_facts` / `seed_incoming`).
//!
//! - Positive controls (canonical empty entry seed, unique acyclic/off-cycle solution):
//!   1. Acyclic diamond conditional allocation + release certifies `Safe` with
//!      certificate recheck.
//!   2. Multi-stage acyclic conditional allocation with aliasing certifies
//!      `Safe` with certificate recheck.
//!   3. Off-cycle conditional allocation before a loop (cyclic CFG using the
//!      fixed-point pass with the same empty entry seed) certifies `Safe` with
//!      certificate recheck.
//! - Negative fail-closed controls (empty entry seed refuses unproven entry claims):
//!   4. Caller-supplied formal pointer conditionally released without local
//!   acquisition stays non-`Safe` (entry state is never seeded with caller
//!   provenance).
//!   5. Acyclic conditional allocation without release stays non-`Safe`.
//!   6. On-cycle conditional allocation inside a loop stays non-`Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, no pinned line
//! numbers). Contracts are synthetic trusted test assumptions, not library
//! facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/jpc_uniqueness_entry_agreement.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JPC-UNIQUENESS-ENTRY-AGREEMENT-UNSTATED contracts must load cleanly")
}

fn analyze(name: &str, body: &str) -> (UnrestrictedLegacyResult, LegacyFunctionSummary) {
    let contracts = load_contracts();
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result =
        verdict_lock::analyze_recorded_c11(&unit, name, &contracts, &format!("entry: {name}"))
            .expect("C11 translation unit should parse and analyze");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for `{name}`")
        }
    };
    let summary = program
        .functions
        .get(name)
        .cloned()
        .unwrap_or_else(|| panic!("missing function summary for `{name}`"));
    (result, summary)
}

#[test]
fn acyclic_diamond_conditional_release_certifies_safe() {
    let (result, summary) = analyze(
        "acyclic_diamond",
        r#"
void acyclic_diamond(int c, size_t n) {
    void *p = 0;
    if (c) {
        p = q_alloc(n);
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "acyclic diamond conditional release must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert).expect("acyclic diamond certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe acyclic diamond should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn acyclic_chained_branches_with_alias_certifies_safe() {
    let (result, summary) = analyze(
        "acyclic_chained_alias",
        r#"
void acyclic_chained_alias(int c1, int c2, size_t n) {
    void *p = 0;
    void *q = 0;
    if (c1) {
        p = q_alloc(n);
    }
    if (c2) {
        q = p;
    } else {
        q = p;
    }
    if (q) {
        q_free(q);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "acyclic chained alias release must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("acyclic chained alias certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe acyclic chained alias should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn cyclic_beside_off_cycle_alloc_preserves_empty_entry_and_certifies_safe() {
    let (result, summary) = analyze(
        "cyclic_off_cycle_alloc",
        r#"
void cyclic_off_cycle_alloc(int c, int n, size_t sz) {
    void *p = 0;
    if (c) {
        p = q_alloc(sz);
    }
    while (n > 0) {
        n = n - 1;
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "off-cycle alloc before loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("off-cycle alloc before loop certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe off-cycle alloc before loop should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn entry_formal_pointer_is_not_seeded_and_stays_non_safe() {
    // Negative control: entry state is pinned to empty (`Facts::default()`).
    // A caller-supplied formal pointer `p` is never seeded as a local
    // acquisition, so freeing it must stay non-Safe (fail-closed).
    let (result, summary) = analyze(
        "release_formal_not_seeded",
        r#"
void release_formal_not_seeded(void *p, int c) {
    if (c) {
        if (p) {
            q_free(p);
        }
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "formal pointer release without local acquisition must stay non-Safe, got {:?}",
        summary.status
    );
    assert_ne!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn acyclic_conditional_alloc_without_release_stays_non_safe() {
    // Negative control: conditional acquisition without release must stay
    // non-Safe (fail-closed).
    let (result, summary) = analyze(
        "acyclic_leak",
        r#"
void acyclic_leak(int c, size_t n) {
    void *p = 0;
    if (c) {
        p = q_alloc(n);
    }
    (void)p;
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "unreleased acyclic conditional allocation must stay non-Safe, got {:?}",
        summary.status
    );
    assert_ne!(summary.status, AnalysisStatus::Safe);
}

#[test]
fn on_cycle_alloc_with_pinned_entry_stays_non_safe() {
    // Negative control: allocation inside a loop cycle is ineligible for
    // per-site identity facts and must stay non-Safe (fail-closed).
    let (result, summary) = analyze(
        "on_cycle_alloc",
        r#"
void on_cycle_alloc(int c, int n, size_t sz) {
    void *p = 0;
    while (n > 0) {
        if (c) {
            p = q_alloc(sz);
        }
        n = n - 1;
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "on-cycle conditional allocation must stay non-Safe, got {:?}",
        summary.status
    );
    assert_ne!(summary.status, AnalysisStatus::Safe);
}

/// Every case above, replayed and pinned by
/// `locks/jpc_uniqueness_entry_agreement.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "jpc_uniqueness_entry_agreement",
        "per-case",
        "jpc_uniqueness_entry_agreement",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/jpc_uniqueness_entry_agreement.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "acyclic_diamond_conditional_release_certifies_safe",
                acyclic_diamond_conditional_release_certifies_safe as fn(),
            ),
            (
                "acyclic_chained_branches_with_alias_certifies_safe",
                acyclic_chained_branches_with_alias_certifies_safe as fn(),
            ),
            (
                "cyclic_beside_off_cycle_alloc_preserves_empty_entry_and_certifies_safe",
                cyclic_beside_off_cycle_alloc_preserves_empty_entry_and_certifies_safe as fn(),
            ),
            (
                "entry_formal_pointer_is_not_seeded_and_stays_non_safe",
                entry_formal_pointer_is_not_seeded_and_stays_non_safe as fn(),
            ),
            (
                "acyclic_conditional_alloc_without_release_stays_non_safe",
                acyclic_conditional_alloc_without_release_stays_non_safe as fn(),
            ),
            (
                "on_cycle_alloc_with_pinned_entry_stays_non_safe",
                on_cycle_alloc_with_pinned_entry_stays_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/jpc_uniqueness_entry_agreement.verdicts.lock"
    ));
}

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

//! Card JOINED-PROVENANCE-CYCLE-SITES:
//! a resource site created inside a loop derives NO conditional-provenance /
//! joined-provenance fact (by the deliberate `acyclic_sites` restriction in
//! `crates/qcore-c-gateway/src/legacy_joined_provenance.rs`), because a site
//! inside a loop represents one abstract resource per syntactic site rather
//! than per dynamic object across iterations.
//!
//! - Negative fail-closed controls:
//!   1. Loop-born conditional allocation overwriting a pointer across
//!      iterations (`void *p = 0; while (n > 0) { if (c) { p = q_alloc(); } n = n - 1; } if (p) q_free(p);`)
//!      stays non-`Safe`.
//!   2. Loop-born conditional allocation freed conditionally on a separate
//!      flag (post-loop or in-loop + post-loop) stays non-`Safe`.
//!   3. Loop-born conditional allocation joining against an unknown external
//!      pointer (`void *p = external; while (n > 0) { if (!p) { p = q_alloc(); } n = n - 1; } if (p) { q_free(p); }`)
//!      stays non-`Safe` and never settles the cycle-born site to
//!      `SiteDisposition::Released`.
//! - Positive controls:
//!   4. Acyclic conditional acquire/release
//!   (`void *p = 0; if (c) { p = q_alloc(); } if (p) { q_free(p); }`)
//!   certifies `Safe` with certificate recheck.
//!   5. Off-cycle conditional acquire/release with a separate trailing loop
//!   that does not rebind `p` certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, no pinned line
//! numbers). Contracts are synthetic trusted test assumptions, not library
//! facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts, SiteDisposition,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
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

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/joined_provenance_cycle_sites.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JOINED-PROVENANCE-CYCLE-SITES contracts must load cleanly")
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
fn loop_born_conditional_alloc_overwrite_stays_non_safe() {
    let (result, summary) = analyze(
        "loop_overwrite_post_free",
        r#"
void loop_overwrite_post_free(int n, int c) {
    void *p = 0;
    while (n > 0) {
        if (c) {
            p = q_alloc();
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
        "loop-born conditional alloc overwriting `p` across iterations must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn loop_born_conditional_alloc_freed_on_separate_flag_stays_non_safe() {
    let (result, summary) = analyze(
        "loop_flag_post_free",
        r#"
void loop_flag_post_free(int n, int c) {
    void *p = 0;
    int has_p = 0;
    while (n > 0) {
        if (c) {
            p = q_alloc();
            has_p = 1;
        }
        n = n - 1;
    }
    if (has_p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "loop-born conditional alloc freed on a separate flag must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn loop_born_conditional_alloc_in_loop_and_post_loop_flag_free_stays_non_safe() {
    let (result, summary) = analyze(
        "loop_flag_interleaved_free",
        r#"
void loop_flag_interleaved_free(int n, int c, int d) {
    void *p = 0;
    int has_p = 0;
    while (n > 0) {
        if (c) {
            p = q_alloc();
            has_p = 1;
        }
        if (has_p && d) {
            q_free(p);
            has_p = 0;
        }
        n = n - 1;
    }
    if (has_p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "loop-born conditional alloc with interleaved separate-flag free must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn loop_born_conditional_alloc_joining_external_never_settles_release() {
    let (result, summary) = analyze(
        "loop_external_join_free",
        r#"
extern void *external;
void loop_external_join_free(int n) {
    void *p = external;
    while (n > 0) {
        if (!p) {
            p = q_alloc();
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
        "loop-born site joining against `external` must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "cycle-born site must derive no joined-provenance fact and must not settle as Released: {:?}",
        summary.exits
    );
}

#[test]
fn acyclic_conditional_alloc_and_guarded_free_certifies_safe() {
    let (result, summary) = analyze(
        "acyclic_conditional_alloc_free",
        r#"
void acyclic_conditional_alloc_free(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "acyclic conditional alloc/free must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("acyclic conditional alloc/free certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe acyclic conditional alloc/free should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn off_cycle_conditional_alloc_with_trailing_loop_certifies_safe() {
    let (result, summary) = analyze(
        "off_cycle_alloc_with_trailing_loop",
        r#"
void off_cycle_alloc_with_trailing_loop(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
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
            "off-cycle conditional alloc with unrelated trailing loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("off-cycle conditional alloc certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe off-cycle conditional alloc should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/joined_provenance_cycle_sites.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "joined_provenance_cycle_sites",
        "per-case",
        "joined_provenance_cycle_sites",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/joined_provenance_cycle_sites.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "loop_born_conditional_alloc_overwrite_stays_non_safe",
                loop_born_conditional_alloc_overwrite_stays_non_safe as fn(),
            ),
            (
                "loop_born_conditional_alloc_freed_on_separate_flag_stays_non_safe",
                loop_born_conditional_alloc_freed_on_separate_flag_stays_non_safe as fn(),
            ),
            (
                "loop_born_conditional_alloc_in_loop_and_post_loop_flag_free_stays_non_safe",
                loop_born_conditional_alloc_in_loop_and_post_loop_flag_free_stays_non_safe
                    as fn(),
            ),
            (
                "loop_born_conditional_alloc_joining_external_never_settles_release",
                loop_born_conditional_alloc_joining_external_never_settles_release as fn(),
            ),
            (
                "acyclic_conditional_alloc_and_guarded_free_certifies_safe",
                acyclic_conditional_alloc_and_guarded_free_certifies_safe as fn(),
            ),
            (
                "off_cycle_conditional_alloc_with_trailing_loop_certifies_safe",
                off_cycle_conditional_alloc_with_trailing_loop_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/joined_provenance_cycle_sites.verdicts.lock"
    ));
}

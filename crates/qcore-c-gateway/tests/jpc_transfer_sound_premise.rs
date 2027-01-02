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

//! Card JPC-TRANSFERSOUND-UNNAMED-PREMISE:
//! direct discharge of the `TransferSound` premise of
//! `QCore.JoinedProvenanceCycles.fixed_point_is_sound` (`QCore.JpcTransferSoundPremise`)
//! and fail-closed audit of `legacy_joined_provenance::Facts::step`.
//!
//! - Positive controls (sound transfer preservation):
//!   1. Conditional acquire, alias, intervening framed contracted call, and
//!      null-guarded release certifies `Safe` with certificate recheck.
//!   2. Off-cycle conditional acquire across a cyclic loop containing a
//!      framed contracted call, followed by null-guarded release, certifies
//!      `Safe` with certificate recheck.
//! - Negative fail-closed controls (refusal on unmodeled / overwriting edges):
//!   3. Rebinding `p` via a function-pointer formal callback (`p = cb();`)
//!   forgets `p`'s provenance and stays non-`Safe`.
//!   4. Taking `p`'s address (`&p`) and calling an uncontracted helper leaves
//!   `p` outside the preserved frame and stays non-`Safe`.
//!   5. An unmodeled/uncontracted call inside a trailing loop fails closed
//!   (non-`Safe`).
//!   6. Rebinding `p` to an external pointer on one branch destroys the
//!   conditional provenance across the join and stays non-`Safe`.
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
void *q_alloc(void);
void q_free(void *p);
void q_tick(void);
void q_opaque(void **pp);
void q_unmodeled(void);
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

extern fn q_tick() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/jpc_transfer_sound_premise.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JPC-TRANSFERSOUND-UNNAMED-PREMISE contracts must load cleanly")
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
fn conditional_acquire_alias_and_framed_call_preserves_provenance_safe() {
    let (result, summary) = analyze(
        "cond_acquire_alias_framed_call",
        r#"
void cond_acquire_alias_framed_call(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    void *q = p;
    q_tick();
    if (q) {
        q_free(q);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "sound acquire + alias + framed call + guarded release must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("sound transfer preservation certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe transfer preservation should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn off_cycle_conditional_acquire_survives_loop_with_framed_call_safe() {
    let (result, summary) = analyze(
        "off_cycle_acquire_loop_framed_call",
        r#"
void off_cycle_acquire_loop_framed_call(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    while (n > 0) {
        q_tick();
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
            "off-cycle conditional acquire across cyclic loop with framed call must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("cyclic framed-call certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe cyclic framed-call function should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn callback_formal_overwrite_forgets_provenance_non_safe() {
    let (result, summary) = analyze(
        "callback_overwrite_provenance",
        r#"
void callback_overwrite_provenance(int c, void *(*cb)(void)) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    if (cb) {
        p = cb();
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "callback formal overwriting `p` must forget provenance and stay non-Safe: {:?}",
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
fn address_taken_local_across_uncontracted_call_stays_non_safe() {
    let (result, summary) = analyze(
        "addr_taken_uncontracted_call",
        r#"
void addr_taken_uncontracted_call(int c) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    q_opaque(&p);
    if (p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "address-taken local passed to uncontracted call must fail closed (non-Safe): {:?}",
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
fn unmodeled_call_in_loop_forgets_provenance_non_safe() {
    let (result, summary) = analyze(
        "unmodeled_call_in_loop",
        r#"
void unmodeled_call_in_loop(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    while (n > 0) {
        q_unmodeled();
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
        "unmodeled call inside loop must fail closed (non-Safe): {:?}",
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
fn rebound_by_external_pointer_on_branch_stays_non_safe() {
    let (result, summary) = analyze(
        "rebound_external_branch",
        r#"
extern void *external;
void rebound_external_branch(int c, int d) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    }
    if (d) {
        p = external;
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "branch rebinding `p` to `external` must destroy conditional provenance and stay non-Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/jpc_transfer_sound_premise.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "jpc_transfer_sound_premise",
        "per-case",
        "jpc_transfer_sound_premise",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/jpc_transfer_sound_premise.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "conditional_acquire_alias_and_framed_call_preserves_provenance_safe",
                conditional_acquire_alias_and_framed_call_preserves_provenance_safe as fn(),
            ),
            (
                "off_cycle_conditional_acquire_survives_loop_with_framed_call_safe",
                off_cycle_conditional_acquire_survives_loop_with_framed_call_safe as fn(),
            ),
            (
                "callback_formal_overwrite_forgets_provenance_non_safe",
                callback_formal_overwrite_forgets_provenance_non_safe as fn(),
            ),
            (
                "address_taken_local_across_uncontracted_call_stays_non_safe",
                address_taken_local_across_uncontracted_call_stays_non_safe as fn(),
            ),
            (
                "unmodeled_call_in_loop_forgets_provenance_non_safe",
                unmodeled_call_in_loop_forgets_provenance_non_safe as fn(),
            ),
            (
                "rebound_by_external_pointer_on_branch_stays_non_safe",
                rebound_by_external_pointer_on_branch_stays_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/jpc_transfer_sound_premise.verdicts.lock"
    ));
}

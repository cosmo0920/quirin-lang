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

//! Card `JPC-OFF-CYCLE-THEOREM-ACYCLIC-ONLY`:
//! exercises the per-node off-cycle property over execution on CFGs that
//! contain cycles elsewhere (matching `QCore.JpcOffCycleReach` and
//! `legacy_joined_provenance::acyclic_sites` / `on_cycle`).
//!
//! - Positive controls (off-cycle acquisition in a cyclic CFG):
//!   1. Off-cycle conditional allocation BEFORE a loop (mirrors
//!      `cyclicExample` node `0`) certifies `Safe` with certificate recheck.
//!   2. Off-cycle conditional allocation AFTER a loop (mirrors
//!      `cyclicExample` node `3`) certifies `Safe` with certificate recheck.
//!   3. Off-cycle conditional allocation on a branch PARALLEL to a loop
//!      certifies `Safe` with certificate recheck.
//! - Negative fail-closed controls (on-cycle acquisition):
//!   4. On-cycle conditional allocation inside a loop (mirrors `cyclicExample`
//!   node `1`) stays non-`Safe`.
//!   5. Mixed cyclic CFG with both an off-cycle allocation and an on-cycle
//!   allocation keeps the function non-`Safe` (the eligible site does not
//!   admit the cycle-born site).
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
        "synthetic/jpc_off_cycle_reach.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JPC-OFF-CYCLE-THEOREM-ACYCLIC-ONLY contracts must load cleanly")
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
fn off_cycle_alloc_before_loop_in_cyclic_cfg_certifies_safe() {
    let (result, summary) = analyze(
        "off_cycle_before_loop",
        r#"
void off_cycle_before_loop(int c, int n) {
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
            "off-cycle conditional alloc before loop must certify Safe, got {:?} with diagnostics {:?}",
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
fn off_cycle_alloc_after_loop_in_cyclic_cfg_certifies_safe() {
    let (result, summary) = analyze(
        "off_cycle_after_loop",
        r#"
void off_cycle_after_loop(int c, int n) {
    while (n > 0) {
        n = n - 1;
    }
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
            "off-cycle conditional alloc after loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("off-cycle alloc after loop certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe off-cycle alloc after loop should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn off_cycle_alloc_parallel_to_loop_in_cyclic_cfg_certifies_safe() {
    let (result, summary) = analyze(
        "off_cycle_parallel_to_loop",
        r#"
void off_cycle_parallel_to_loop(int c, int n) {
    void *p = 0;
    if (c) {
        p = q_alloc();
    } else {
        while (n > 0) {
            n = n - 1;
        }
    }
    if (p) {
        q_free(p);
    }
}
"#,
    );
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!(
            "off-cycle conditional alloc parallel to loop must certify Safe, got {:?} with diagnostics {:?}",
            summary.status, summary.diagnostics
        );
    };
    check_legacy_safety_certificate(&cert)
        .expect("off-cycle alloc parallel to loop certificate must pass recheck");
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert!(
        summary.diagnostics.is_empty(),
        "Safe off-cycle alloc parallel to loop should carry zero diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn on_cycle_alloc_inside_loop_stays_non_safe() {
    let (result, summary) = analyze(
        "on_cycle_alloc_in_loop",
        r#"
void on_cycle_alloc_in_loop(int n, int c) {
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
        "on-cycle conditional alloc inside loop must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe for on-cycle alloc: {:?}",
        summary.diagnostics
    );
}

#[test]
fn mixed_off_cycle_and_on_cycle_allocs_in_same_cfg_stays_non_safe() {
    let (result, summary) = analyze(
        "mixed_off_and_on_cycle_allocs",
        r#"
void mixed_off_and_on_cycle_allocs(int n, int c, int d) {
    void *p = 0;
    void *q = 0;
    if (c) {
        p = q_alloc();
    }
    while (n > 0) {
        if (d) {
            q = q_alloc();
        }
        n = n - 1;
    }
    if (p) {
        q_free(p);
    }
    if (q) {
        q_free(q);
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "mixed cyclic CFG with an on-cycle alloc must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "summary status must remain non-Safe when an on-cycle alloc co-occurs with an off-cycle alloc: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/jpc_off_cycle_reach.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "jpc_off_cycle_reach",
        "per-case",
        "jpc_off_cycle_reach",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/jpc_off_cycle_reach.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "off_cycle_alloc_before_loop_in_cyclic_cfg_certifies_safe",
                off_cycle_alloc_before_loop_in_cyclic_cfg_certifies_safe as fn(),
            ),
            (
                "off_cycle_alloc_after_loop_in_cyclic_cfg_certifies_safe",
                off_cycle_alloc_after_loop_in_cyclic_cfg_certifies_safe as fn(),
            ),
            (
                "off_cycle_alloc_parallel_to_loop_in_cyclic_cfg_certifies_safe",
                off_cycle_alloc_parallel_to_loop_in_cyclic_cfg_certifies_safe as fn(),
            ),
            (
                "on_cycle_alloc_inside_loop_stays_non_safe",
                on_cycle_alloc_inside_loop_stays_non_safe as fn(),
            ),
            (
                "mixed_off_cycle_and_on_cycle_allocs_in_same_cfg_stays_non_safe",
                mixed_off_cycle_and_on_cycle_allocs_in_same_cfg_stays_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/jpc_off_cycle_reach.verdicts.lock"));
}

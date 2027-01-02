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

//! Card `W43-INDIRECT-POINTER-VALUE-STORE`:
//! pointer-valued stores through a single indirect access (`s->p = ...`) whose
//! RHS is an owned allocation into a tracked owner, an address of a local stack
//! variable (`s->p = &local_x`), a formal pointer outside rule 70's retention
//! premises (`s->p = formal_q`), or an uncontracted call (`s->p = opaque_ptr()`)
//! must stay refused fail-closed (`!safe()`), while neutral pointer stores
//! (`s->p = 0;`, `s->name = "ok";`) into an untracked formal certify `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. `s->p = &local_x;` (address of a local stack variable) stays non-`Safe`.
//!   2. `s->p = formal_q;` outside rule 70's unrebound-formal-to-formal
//!      retention premises (rebound `formal_q`, rebound `s`, tracked owner `s`,
//!      and released `formal_q`) stays non-`Safe`.
//!   3. `s->p = opaque_ptr();` (uncontracted call) stays non-`Safe`.
//!   4. `struct S *s = q_alloc(); s->p = 0; q_free(s);` (neutral pointer store
//!      into a tracked owner) and storing an owned allocation into a tracked
//!      owner stay non-`Safe`.
//! - Positive control:
//!   5. `s->p = 0;` and `s->name = "ok";` on an untracked formal `struct S *s`
//!   certify `Safe` with certificate recheck.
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

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S {
    void *p;
    const char *name;
    size_t count;
};
void *q_alloc(void);
void q_free(void *p);
void *opaque_ptr(void);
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

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "indirect_pointer_value_store.qcore".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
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
struct CustodyRun {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run_custody(source: &str) -> CustodyRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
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
    CustodyRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed control: address of a local stack variable
// ---------------------------------------------------------------------------

#[test]
fn address_of_local_stack_variable_store_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
void subject(struct S *s) {
    int local_x = 7;
    s->p = &local_x;
}",
    );
    assert!(
        !run.safe(),
        "storing &local_x through s->p must stay non-Safe: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed control: formal pointer outside rule 70 retention
// ---------------------------------------------------------------------------

#[test]
fn formal_pointer_store_without_retention_premises_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Rebound formal RHS (`formal_q` written before `s->p = formal_q;`)
    // falls outside CG10-MEMBER-STORE-RETAINED-BY (rule 70) and stays refused.
    let rebound_rhs = run_custody(
        "\
void subject(struct S *s, void *formal_q) {
    formal_q = s->p;
    s->p = formal_q;
}",
    );
    assert!(
        !rebound_rhs.safe(),
        "rebound formal_q stored into s->p must stay non-Safe: {rebound_rhs:?}"
    );

    // Rebound formal base (`s = t; s->p = formal_q;`) stays refused.
    let rebound_base = run_custody(
        "\
void subject(struct S *s, struct S *t, void *formal_q) {
    s = t;
    s->p = formal_q;
}",
    );
    assert!(
        !rebound_base.safe(),
        "formal_q stored through rebound base s->p must stay non-Safe: {rebound_base:?}"
    );

    // Formal pointer stored into a tracked owner (`struct S *s = q_alloc();`)
    // stays refused.
    let tracked_owner = run_custody(
        "\
void subject(void *formal_q) {
    struct S *s = (struct S *)q_alloc();
    s->p = formal_q;
    q_free(s);
}",
    );
    assert!(
        !tracked_owner.safe(),
        "formal_q stored into tracked owner s->p must stay non-Safe: {tracked_owner:?}"
    );

    // Storing a released formal (`q_free(formal_q); s->p = formal_q;`) stays
    // non-Safe.
    let released_formal = run_custody(
        "\
void subject(struct S *s, void *formal_q) {
    q_free(formal_q);
    s->p = formal_q;
}",
    );
    assert!(
        !released_formal.safe(),
        "released formal_q stored into s->p must stay non-Safe: {released_formal:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed control: uncontracted call RHS
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_call_pointer_store_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
void subject(struct S *s) {
    s->p = opaque_ptr();
}",
    );
    assert!(
        !run.safe(),
        "storing uncontracted opaque_ptr() through s->p must stay non-Safe: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed control: tracked owner neutral/owned stores
// ---------------------------------------------------------------------------

#[test]
fn tracked_owner_pointer_stores_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let neutral_into_released = run_custody(
        "\
void subject(void) {
    struct S *s = (struct S *)q_alloc();
    q_free(s);
    s->p = 0;
}",
    );
    assert!(
        !neutral_into_released.safe(),
        "neutral store s->p = 0 into released tracked owner must stay non-Safe: {neutral_into_released:?}"
    );

    let owned_into_tracked_without_release = run_custody(
        "\
void subject(void) {
    struct S *s = (struct S *)q_alloc();
    void *child = q_alloc();
    s->p = child;
    q_free(s);
}",
    );
    assert!(
        !owned_into_tracked_without_release.safe(),
        "owned allocation stored into tracked owner without child release must stay non-Safe: \
         {owned_into_tracked_without_release:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Positive control: neutral pointer stores into an untracked formal
// ---------------------------------------------------------------------------

#[test]
fn neutral_pointer_stores_into_untracked_formal_certify_safe() {
    if !clang_available() {
        return;
    }
    let run = run_custody(
        "\
void subject(struct S *s) {
    s->p = 0;
    s->name = \"ok\";
}",
    );
    assert!(
        run.safe(),
        "neutral pointer stores s->p = 0 and s->name = \"ok\" into untracked formal must certify \
         Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/indirect_pointer_value_store.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "indirect_pointer_value_store",
        "subject",
        "indirect_pointer_value_store",
        &verdict_lock::canonical_contracts_sha256(&[(
            "indirect_pointer_value_store.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "address_of_local_stack_variable_store_stays_non_safe",
                address_of_local_stack_variable_store_stays_non_safe as fn(),
            ),
            (
                "formal_pointer_store_without_retention_premises_stays_non_safe",
                formal_pointer_store_without_retention_premises_stays_non_safe as fn(),
            ),
            (
                "uncontracted_call_pointer_store_stays_non_safe",
                uncontracted_call_pointer_store_stays_non_safe as fn(),
            ),
            (
                "tracked_owner_pointer_stores_stay_non_safe",
                tracked_owner_pointer_stores_stay_non_safe as fn(),
            ),
            (
                "neutral_pointer_stores_into_untracked_formal_certify_safe",
                neutral_pointer_stores_into_untracked_formal_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/indirect_pointer_value_store.verdicts.lock"
    ));
}

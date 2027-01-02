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

//! Card CG11-UNRESOLVED-OWNER-POINTER-STORES (gateway rule 10v / 11d):
//! identity-free pointer stores (`s->p = 0;`, `s->name = "ok";`,
//! `s->name = s->name + 1;`) whose owner the flow does not resolve as an
//! untracked non-null caller object stay refused fail-closed (`Unknown`,
//! never `Safe`):
//!
//! (a) tracked `q_alloc()` owner;
//! (b) freed owner;
//! (c) pointer loaded through `struct S **pp` (`struct S *s = *pp;`);
//! (d) branch-joined owner between formal and `q_alloc()`.
//!
//! Positive controls confirm that the same identity-free pointer stores on a
//! resolved untracked formal `struct S *s` certify `Safe` with certificate
//! recheck.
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
// Bit-field `bf` forces pointer stores through rule 10v rather than W45's lexical reader.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int a; unsigned bf : 3; void *p; char *name; struct S *self; };
void *q_alloc(void);
void q_free(void *p);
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
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "unresolved_owner_pointer_stores.qcore".to_owned(),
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
// (a) Tracked q_alloc() owner (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn tracked_alloc_owner_refuses_identity_free_pointer_stores() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_alloc(); s->p = 0; q_free(s); }",
        "void subject(void) { struct S *s = q_alloc(); s->name = \"ok\"; q_free(s); }",
        "void subject(void) { struct S *s = q_alloc(); s->name = s->name + 1; q_free(s); }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "tracked q_alloc() owner must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) Freed owner (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn freed_owner_refuses_identity_free_pointer_stores() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *s) { q_free(s); s->p = 0; }",
        "void subject(struct S *s) { q_free(s); s->name = \"ok\"; }",
        "void subject(struct S *s) { q_free(s); s->name = s->name + 1; }",
        "void subject(void) { struct S *s = q_alloc(); q_free(s); s->p = 0; }",
        "void subject(void) { struct S *s = q_alloc(); q_free(s); s->name = \"ok\"; }",
        "void subject(void) { struct S *s = q_alloc(); q_free(s); s->name = s->name + 1; }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "freed owner must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (c) Pointer loaded through struct S **pp (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn double_pointer_load_owner_refuses_identity_free_pointer_stores() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S **pp) { struct S *s = *pp; s->p = 0; }",
        "void subject(struct S **pp) { struct S *s = *pp; s->name = \"ok\"; }",
        "void subject(struct S **pp) { struct S *s = *pp; s->name = s->name + 1; }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "pointer loaded through **pp must stay Unknown: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Branch-joined owner between formal and q_alloc() (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn branch_joined_formal_and_alloc_owner_refuses_identity_free_pointer_stores() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct S *f, int cond) {\n\
         struct S *s;\n\
         if (cond) { s = f; } else { s = q_alloc(); }\n\
         s->p = 0;\n\
         if (!cond) { q_free(s); }\n\
         }",
        "void subject(struct S *f, int cond) {\n\
         struct S *s;\n\
         if (cond) { s = f; } else { s = q_alloc(); }\n\
         s->name = \"ok\";\n\
         if (!cond) { q_free(s); }\n\
         }",
        "void subject(struct S *f, int cond) {\n\
         struct S *s;\n\
         if (cond) { s = f; } else { s = q_alloc(); }\n\
         s->name = s->name + 1;\n\
         if (!cond) { q_free(s); }\n\
         }",
    ] {
        let res = run(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "branch-joined formal/q_alloc() owner must never certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive control: resolved untracked formal certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn resolved_untracked_formal_admits_identity_free_pointer_stores() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct S *s) { s->p = 0; }",
        "void subject(struct S *s) { s->name = \"ok\"; }",
        "void subject(struct S *s) { s->name = s->name + 1; }",
        "void subject(struct S *s) { s->p = 0; s->name = \"ok\"; }",
    ] {
        let res = run(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "resolved untracked formal must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/unresolved_owner_pointer_stores.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "unresolved_owner_pointer_stores",
        "subject",
        "unresolved_owner_pointer_stores",
        &verdict_lock::canonical_contracts_sha256(&[(
            "unresolved_owner_pointer_stores.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "tracked_alloc_owner_refuses_identity_free_pointer_stores",
                tracked_alloc_owner_refuses_identity_free_pointer_stores as fn(),
            ),
            (
                "freed_owner_refuses_identity_free_pointer_stores",
                freed_owner_refuses_identity_free_pointer_stores as fn(),
            ),
            (
                "double_pointer_load_owner_refuses_identity_free_pointer_stores",
                double_pointer_load_owner_refuses_identity_free_pointer_stores as fn(),
            ),
            (
                "branch_joined_formal_and_alloc_owner_refuses_identity_free_pointer_stores",
                branch_joined_formal_and_alloc_owner_refuses_identity_free_pointer_stores as fn(),
            ),
            (
                "resolved_untracked_formal_admits_identity_free_pointer_stores",
                resolved_untracked_formal_admits_identity_free_pointer_stores as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/unresolved_owner_pointer_stores.verdicts.lock"
    ));
}

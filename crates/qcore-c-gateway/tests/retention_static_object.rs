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

//! Card FQ-13 (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`, gateway rule 12t,
//! amended in place): a retained `&G`, matched parentheses erased, whose
//! Clang declaration is a file-scope object of static storage duration the
//! calling function does not shadow, outlives every holder; a thread-local,
//! a local, a block-scope `static` or `extern`, a formal, a member and a cast
//! are decided as before.
//!
//! The declarations are CALLEE-RETENTION-CLASS1's synthetic `r_*` fixtures
//! (`fixtures/contracts/retained_by.qv`): a `Safe` here is `Safe` over them
//! and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const PRELUDE: &str = "\
struct st { const char *base; int n; };
void *r_alloc(__SIZE_TYPE__ n); void r_free(void *p);
int r_keep(struct st *state, const char *src); void r_reset(struct st *state);
void r_global(const char *value);
char G_STATIC;
static char G_INTERNAL;
extern char G_EXTERN;
extern char G_REDECLARED;
char G_REDECLARED;
_Thread_local char G_THREAD;
struct { char c; } S_GLOBAL;
int I_GLOBAL;
";

const SOURCE: &str = "\
void static_global(void) { r_global(&G_STATIC); }
void internal_global_parenthesised(void) { r_global((&G_INTERNAL)); }
void extern_global_inner_parentheses(void) { r_global(&(G_EXTERN)); }
void redeclared_global(void) { r_global(((&G_REDECLARED))); }
int static_in_caller_holder(struct st *state) { return r_keep(state, &G_STATIC); }
void static_in_frame_holder(void) { struct st s; r_keep(&s, &G_STATIC); r_reset(&s); }
void static_in_tracked_holder(void) { struct st *h = r_alloc(16); if (!h) return; r_keep(h, &G_STATIC); r_free(h); }
void thread_global(void) { r_global(&G_THREAD); }
void local_shadow(void) { char G_STATIC = 0; r_global(&G_STATIC); }
void later_block_shadow(void) { r_global(&G_STATIC); { char G_STATIC = 1; (void) G_STATIC; } }
void block_static(void) { static char block_object; r_global(&block_object); }
void block_extern(void) { extern char G_STATIC; r_global(&G_STATIC); }
void formal_shadow(char G_STATIC) { r_global(&G_STATIC); }
void member_global(void) { r_global(&S_GLOBAL.c); }
void cast_global(void) { r_global((const char *) &I_GLOBAL); }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent retention static object test: {reason}");
            false
        }
    }
}

const CONTRACTS: &str = include_str!("fixtures/contracts/retained_by.qv");

fn text() -> String {
    format!("{PRELUDE}\n{SOURCE}\n")
}

/// `(status, unsupported descriptions)` of every row of the fixture unit.
fn rows() -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
    rows_with_keys()
        .into_iter()
        .map(|(name, (status, unsupported, _))| (name, (status, unsupported)))
        .collect()
}

/// `(status, unsupported descriptions, every diagnostic as a lock key)` of
/// every row of the fixture unit.
#[allow(clippy::type_complexity)]
fn rows_with_keys() -> BTreeMap<String, (AnalysisStatus, Vec<String>, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "retained_by.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load");
    let text = text();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "static_global",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            let unsupported = row
                .diagnostics
                .iter()
                .filter_map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                    _ => None,
                })
                .collect();
            let mut keys = row
                .diagnostics
                .iter()
                .map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        format!("unsupported:{description}")
                    }
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>();
            keys.sort();
            keys.dedup();
            (name.clone(), (row.status, unsupported, keys))
        })
        .collect()
}

/// A file-scope object of static storage duration, external or internal,
/// declared `extern` or redeclared, outlives every holder: the `global`
/// holder, a holder the caller supplied, a frame holder and a tracked one.
#[test]
fn a_file_scope_static_object_outlives_every_holder() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "static_global",
        "internal_global_parenthesised",
        "extern_global_inner_parentheses",
        "redeclared_global",
        "static_in_caller_holder",
        "static_in_frame_holder",
        "static_in_tracked_holder",
    ] {
        let (status, leaves) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Safe, "{name}: {leaves:?}");
    }
}

/// Every other `&` actual is decided as before: a thread-local object, a
/// local or formal of the same name anywhere in the function, a block-scope
/// `static` or `extern` and a cast keep their `retention-undecided` refusal
/// in the `global` holder; a member of a file-scope object stays Unknown.
#[test]
fn every_other_address_is_decided_as_before() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "thread_global",
        "local_shadow",
        "later_block_shadow",
        "block_static",
        "block_extern",
        "formal_shadow",
        "cast_global",
    ] {
        let (status, leaves) = &rows[name];
        // Card FQ-41 (rule 12t amended): a row whose only leaves are named
        // retentions is `Pending` for a review, never `Safe`.
        let held = !leaves.is_empty()
            && leaves
                .iter()
                .all(|leaf| qcore_c_gateway::legacy_c::verdict::is_retention_hold(leaf));
        let expected = if held {
            AnalysisStatus::Pending
        } else {
            AnalysisStatus::Unknown
        };
        assert_eq!(*status, expected, "{name}: {leaves:?}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("retention-undecided")),
            "{name}: {leaves:?}"
        );
    }
    // A member of a file-scope object is refused before the retention is
    // read (the access gate's member actual), as before.
    let (status, leaves) = &rows["member_global"];
    assert_eq!(*status, AnalysisStatus::Unknown, "{leaves:?}");
}

/// The fixture rows' verdicts, pinned by
/// `locks/retention_static_object.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("retained_by.qcore", CONTRACTS)]);
    let text = text();
    let mut session = verdict_lock::VerdictLockSession::new("retention_static_object");
    for (name, (status, _, keys)) in rows_with_keys() {
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            name.clone(),
            name,
            "retained_by",
            &contracts_sha,
            &text,
            verdict,
            keys,
        );
    }
    assert_eq!(session.len(), 15);
    session.verify_or_emit(include_str!("locks/retention_static_object.verdicts.lock"));
}

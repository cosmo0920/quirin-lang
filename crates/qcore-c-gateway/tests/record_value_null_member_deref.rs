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

//! Card **RECORD-VALUE-NULL-MEMBER-DEREF**: a dereference through a null or
//! unproved pointer member of a record value (`r.q->n`) or a null intermediate
//! link (`p->q->n`) must never be `Safe`, whether as a C02-P borrowed call
//! actual (return or statement position) or in family S (`return r.q->n + 1;`).
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qv`; `Safe` here is `Safe` over
//! those synthetic trusted test assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep `usize`/`isize` contract
// positions readable on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
struct s { int n; void *buf; struct s *next; struct s *q; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent record-value null member test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

/// The three card spellings plus parenthesised, multi-hop and uninitialised
/// record-value pointer member dereferences must all be `Unknown` (never
/// `Safe`).
#[test]
fn record_value_null_member_deref_is_refused() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "spelling 1: return borrowed call actual",
            "long w(void) { struct s r = {0}; return k_read(r.q->n, 0, 0); }",
        ),
        (
            "spelling 2: statement borrowed call actual",
            "long w(void) { struct s r = {0}; k_read(r.q->n, 0, 0); return 0; }",
        ),
        (
            "spelling 3: family S return expression",
            "long w(void) { struct s r = {0}; return r.q->n + 1; }",
        ),
        (
            "uninitialised record value borrowed actual",
            "long w(void) { struct s r; return k_read(r.q->n, 0, 0); }",
        ),
        (
            "designated null member borrowed actual",
            "long w(void) { struct s r = { .q = 0 }; return k_read(r.q->n, 0, 0); }",
        ),
        (
            "pointer member of record value at borrowed pointer position",
            "long w(void) { struct s r = {0}; return k_read(0, r.q->buf, 0); }",
        ),
        (
            "parenthesised record-value member deref in family S",
            "long w(void) { struct s r = {0}; return (r.q)->n + 1; }",
        ),
        (
            "multi-hop record-value member deref in family S",
            "long w(void) { struct s r = {0}; return r.q->q->n + 1; }",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "{label}: expected Unknown, got {status} {keys:?}\n  {body}"
        );
    }
}

/// An intermediate link `p->q` stored NULL (unconditionally or on one branch)
/// refuses `p->q->n` in borrowed call actuals (return and statement forms) and
/// in family S.
#[test]
fn null_intermediate_link_in_chain_is_refused() {
    if !clang_available() {
        return;
    }
    for (label, body, expected_key) in [
        (
            "p->q = 0 then return borrowed actual p->q->n",
            "long w(struct s *p) { p->q = 0; return k_read(p->q->n, 0, 0); }",
            "unknown_alias:p->q",
        ),
        (
            "p->q = 0 then statement borrowed actual p->q->n",
            "long w(struct s *p) { p->q = 0; k_read(p->q->n, 0, 0); return 0; }",
            "unknown_alias:p->q",
        ),
        (
            "p->q = 0 then family S return p->q->n + 1",
            "long w(struct s *p) { p->q = 0; return p->q->n + 1; }",
            "unknown_alias:p->q",
        ),
        (
            "conditionally null p->q then family S return p->q->n + 1",
            "long w(struct s *p, int c) { if (c) p->q = 0; return p->q->n + 1; }",
            "unknown_alias:p->q",
        ),
        (
            "null root p in p->q->n return borrowed actual",
            "long w(void) { const struct s *p = 0; return k_read(p->q->n, 0, 0); }",
            "unknown_alias:p",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            status, "Unknown",
            "{label}: expected Unknown, got {status} {keys:?}\n  {body}"
        );
        assert!(
            keys.iter().any(|k| k == expected_key),
            "{label}: expected {expected_key} in {keys:?}\n  {body}"
        );
    }
}

/// Positive controls: direct record-value members (no pointer dereference),
/// null-guarded locals loaded from a record-value pointer member, and
/// non-null / overwritten formal chains stay `Safe`.
#[test]
fn direct_record_members_and_guarded_controls_keep_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "direct record value member, return borrowed actual",
            "long w(void) { struct s r = {0}; return k_read(r.n, 0, 0); }",
        ),
        (
            "direct record value member, statement borrowed actual",
            "long w(void) { struct s r = {0}; k_read(r.n, 0, 0); return 0; }",
        ),
        (
            "direct record value member, family S",
            "long w(void) { struct s r = {0}; return r.n + 1; }",
        ),
        (
            "guarded local loaded from record value member, return borrowed actual",
            "long w(void) { struct s r = {0}; struct s *q = r.q; if (!q) return 0; return k_read(q->n, 0, 0); }",
        ),
        (
            "guarded local loaded from record value member, statement borrowed actual",
            "long w(void) { struct s r = {0}; struct s *q = r.q; if (!q) return 0; k_read(q->n, 0, 0); return 0; }",
        ),
        (
            "guarded local loaded from record value member, family S",
            "long w(void) { struct s r = {0}; struct s *q = r.q; if (!q) return 0; return q->n + 1; }",
        ),
        (
            "single-hop formal pointer, return borrowed actual",
            "long w(const struct s *p) { return k_read(p->n, 0, 0); }",
        ),
        (
            "unmodified formal chain, return borrowed actual",
            "long w(const struct s *p) { return k_read(p->q->n, 0, 0); }",
        ),
        (
            "unmodified formal chain, family S",
            "long w(const struct s *p) { return p->q->n + 1; }",
        ),
        (
            "p->q overwritten with formal after null store",
            "long w(struct s *p, struct s *other) { p->q = 0; p->q = other; return k_read(p->q->n, 0, 0); }",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys),
            ("Safe", Vec::<String>::new()),
            "{label}: expected Safe\n  {body}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/record_value_null_member_deref.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "record_value_null_member_deref",
        "w",
        "record_value_null_member_deref",
        &verdict_lock::canonical_contracts_sha256(&[(
            "descriptor_generic.qv",
            include_str!("fixtures/contracts/descriptor_generic.qv"),
        )]),
        &[
            (
                "record_value_null_member_deref_is_refused",
                record_value_null_member_deref_is_refused as fn(),
            ),
            (
                "null_intermediate_link_in_chain_is_refused",
                null_intermediate_link_in_chain_is_refused as fn(),
            ),
            (
                "direct_record_members_and_guarded_controls_keep_safe",
                direct_record_members_and_guarded_controls_keep_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/record_value_null_member_deref.verdicts.lock"
    ));
}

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

//! Card **MAY-ALIAS-RELEASED-HERE**: a release of an object freshly acquired
//! in this body after `q` was last bound (and never copied to `q` or escaped)
//! leaves `q` alone (`Safe`), while any release where `q` could alias the
//! released object stays fail-closed (`Unknown`/`Unsafe`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

const CALLEES: &str = "void k_free(void *p); void k_look(void *p); void *k_new(void);";

const S: &str = "typedef struct s { int n; struct s *next; } S;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "may_alias_released_here.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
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

fn outcome(unit: &str) -> (&'static str, Vec<String>) {
    let source = format!("{CALLEES}\n{unit}");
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
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

#[test]
fn fresh_acquired_release_leaves_older_formal_and_local_safe() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let safe_cases = [
        // Formal `q`, struct tag spelling.
        format!(
            "{S} int w(struct s *q) {{ struct s *p = k_new(); int k = 0; \
             if (!p) {{ return 0; }} k_free(p); k = q->n; return k; }}"
        ),
        // Formal `q`, typedef spelling.
        format!(
            "{S} int w(S *q) {{ S *p = k_new(); int k = 0; \
             if (!p) {{ return 0; }} k_free(p); k = q->n; return k; }}"
        ),
        // Local `q` bound before `p = k_new()`.
        format!(
            "{S} int w(struct s *arg) {{ struct s *q = arg; struct s *p = k_new(); \
             if (!p) {{ return 0; }} k_free(p); return q->n; }}"
        ),
        // Borrowed call on `p` before `k_free(p)` does not escape `p`.
        format!(
            "{S} int w(struct s *q) {{ struct s *p = k_new(); \
             if (!p) {{ return 0; }} k_look(p); k_free(p); return q->n; }}"
        ),
        // Conditional fresh acquire and release on one branch only.
        format!(
            "{S} int w(struct s *q, int c) {{ \
             if (c) {{ struct s *p = k_new(); if (!p) {{ return 0; }} k_free(p); }} \
             return q->n; }}"
        ),
        // Sequential fresh acquire and release twice.
        format!(
            "{S} int w(struct s *q) {{ \
             struct s *p = k_new(); if (!p) {{ return 0; }} k_free(p); \
             p = k_new(); if (!p) {{ return 0; }} k_free(p); \
             return q->n; }}"
        ),
        // Scalar pointer fresh release leaves formal scalar pointer alone.
        "int w(int *q) { int *p = k_new(); if (!p) { return 0; } k_free(p); return *q; }"
            .to_owned(),
    ];
    for source in &safe_cases {
        let (status, keys) = outcome(source);
        assert_eq!(
            status, "Safe",
            "expected Safe for:\n{source}\ngot {status} {keys:?}"
        );
        assert!(
            keys.is_empty(),
            "expected no diagnostics for:\n{source}\ngot {keys:?}"
        );
    }
}

#[test]
fn aliased_or_non_fresh_releases_stay_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let non_safe_cases = [
        // Direct copy `q = p` after acquisition.
        format!(
            "{S} int w(struct s *q) {{ struct s *p = k_new(); \
             if (!p) {{ return 0; }} q = p; k_free(p); return q->n; }}"
        ),
        // Transitive copy `r = p; q = r;` after acquisition.
        format!(
            "{S} int w(struct s *q) {{ struct s *p = k_new(); struct s *r; \
             if (!p) {{ return 0; }} r = p; q = r; k_free(p); return q->n; }}"
        ),
        // Conditional copy `if (c) { q = p; }` after acquisition.
        format!(
            "{S} int w(struct s *q, int c) {{ struct s *p = k_new(); \
             if (!p) {{ return 0; }} if (c) {{ q = p; }} k_free(p); return q->n; }}"
        ),
        // `p` is fresh on one branch and aliases `q` on the other.
        format!(
            "{S} int w(struct s *q, int c) {{ struct s *p; \
             if (c) {{ p = k_new(); if (!p) {{ return 0; }} }} else {{ p = q; }} \
             k_free(p); return q->n; }}"
        ),
        // Non-fresh release on one branch, fresh release on the other.
        format!(
            "{S} int w(struct s *q, struct s *p, int c) {{ \
             if (c) {{ k_free(p); }} else {{ p = k_new(); if (!p) {{ return 0; }} k_free(p); }} \
             return q->n; }}"
        ),
        // Prior non-fresh release followed by a fresh release.
        format!(
            "{S} int w(struct s *q, struct s *p) {{ \
             k_free(p); p = k_new(); if (!p) {{ return 0; }} k_free(p); return q->n; }}"
        ),
        // Plain formal release (baseline soundness control).
        format!("{S} int w(struct s *q, struct s *p) {{ k_free(p); return q->n; }}"),
        // Loop: iteration 1 copies `q = p` and frees `p`; iteration 2 frees fresh `p`.
        format!(
            "{S} int w(struct s *q) {{ int i; int k = 0; \
             for (i = 0; i < 2; i++) {{ \
                 struct s *p = k_new(); if (!p) {{ return 0; }} \
                 if (i == 0) {{ q = p; }} k_free(p); k = q->n; \
             }} return k; }}"
        ),
        // File-scope global `g` stored from `p` before `k_free(p)`: must stay refused.
        format!(
            "{S} struct s *g; int w(void) {{ struct s *p = k_new(); \
             if (!p) {{ return 0; }} g = p; k_free(p); return g->n; }}"
        ),
    ];
    for source in &non_safe_cases {
        let (status, keys) = outcome(source);
        assert_ne!(
            status, "Safe",
            "expected non-Safe (fail-closed) for:\n{source}\ngot {status} {keys:?}"
        );
    }
}

/// Every case above, replayed and pinned by `locks/may_alias_released_here.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "may_alias_released_here",
        "w",
        "may_alias_released_here",
        &verdict_lock::canonical_contracts_sha256(&[("may_alias_released_here.qv", CONTRACTS)]),
        &[
            (
                "fresh_acquired_release_leaves_older_formal_and_local_safe",
                fresh_acquired_release_leaves_older_formal_and_local_safe as fn(),
            ),
            (
                "aliased_or_non_fresh_releases_stay_fail_closed",
                aliased_or_non_fresh_releases_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/may_alias_released_here.verdicts.lock"));
}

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

//! Card **MAY-ALIAS-ONE-LINE-PLACEMENT**: CFG nodes preserve the source byte
//! offset of their statement so two equal calls on the same line are
//! distinguished by source offset instead of conflated by line number.
//!
//! `Safe` here is `Safe` over synthetic trusted declarations and promotes
//! nothing.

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
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

const CALLEES: &str = "void k_free(void *p); void *k_new(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "may_alias_one_line_placement.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent one-line-placement test: {reason}");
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
fn single_line_two_equal_calls_with_provenance_is_safe() {
    if !clang_available() {
        return;
    }
    let multi_line = "\
struct s { int n; struct s *next; };
int w(struct s *q) {
    struct s *p = k_new();
    if (!p) {
        k_free(q);
        return 0;
    }
    k_free(q);
    int k = p->n;
    k_free(p);
    return k;
}";
    assert_eq!(outcome(multi_line), ("Safe", vec![]));

    // Exact card case: same body collapsed onto one line.
    let single_line = "\
struct s { int n; struct s *next; };
int w(struct s *q) { struct s *p = k_new(); if (!p) { k_free(q); return 0; } k_free(q); int k = p->n; k_free(p); return k; }";
    assert_eq!(outcome(single_line), ("Safe", vec![]));

    // Pointer-member test variant on one line.
    let pointer_member = "\
struct s { int n; struct s *next; };
int w(struct s *q) { struct s *p = k_new(); if (!p) { k_free(q); return 0; } k_free(q); int k = p->next != 0; k_free(p); return k; }";
    assert_eq!(outcome(pointer_member), ("Safe", vec![]));

    // Released-place variant on one line (single-line equivalent of
    // `released_place_alias::provenance_discharges_a_released_place`).
    let released_place = "\
struct s { int n; }; struct h { struct s *m; };
int w(struct h *h) { int k; struct s *p = k_new(); if (!p) { return 0; } k_free(h->m); k = p->n; k_free(p); return k; }";
    assert_eq!(outcome(released_place), ("Safe", vec![]));

    // Read between two equal calls on one line: first in a returning block,
    // second strictly after the read.
    let read_between = "\
struct s { int n; };
int w(struct s *p, struct s *q) { if (!p) { k_free(q); return 0; } int k = p->n; k_free(q); return k; }";
    assert_eq!(outcome(read_between), ("Safe", vec![]));

    // `else if` chain on one line with equal calls in different arms.
    let else_if_chain = "\
struct s { int n; };
int w(struct s *q, int c) { struct s *p = k_new(); if (!p) { k_free(q); return 0; } else if (c) { k_free(p); k_free(q); return 1; } k_free(q); int k = p->n; k_free(p); return k; }";
    assert_eq!(outcome(else_if_chain), ("Safe", vec![]));
}

#[test]
fn single_line_unproved_reads_stay_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let assert_aliased = |unit: &str, place: &str, peer: &str| {
        let (status, keys) = outcome(unit);
        let expected = format!("unknown_alias:{place}/{peer}");
        assert_eq!(status, "Unknown", "expected Unknown for:\n{unit}");
        assert!(
            keys.iter().any(|k| k == &expected),
            "expected {expected}, got {keys:?} for:\n{unit}"
        );
    };

    // Parameter `p` has no fresh provenance: reading `p->n` after `k_free(q)`
    // on one line must stay fail-closed Unknown.
    let param_after_release = "\
struct s { int n; };
int w(struct s *p, struct s *q) { if (!p) { k_free(q); return 0; } k_free(q); return p->n; }";
    assert_aliased(param_after_release, "p", "q");

    // Non-returning `if (c) { k_free(q); }` before `p->n` with another
    // `k_free(q)` after `p->n` on one line must stay Unknown with `p/q`.
    let non_returning_if = "\
struct s { int n; };
int w(struct s *p, struct s *q, int c) { if (c) { k_free(q); } int k = p->n; k_free(q); return k; }";
    assert_aliased(non_returning_if, "p", "q");

    // Read inside the `if` branch after `k_free(q)` with a second `k_free(q)`
    // after the `if` on one line must stay Unknown.
    let inside_branch = "\
struct s { int n; };
int w(struct s *p, struct s *q) { if (p) { k_free(q); return p->n; } k_free(q); return 0; }";
    assert_aliased(inside_branch, "p", "q");

    // Released-place control on one line without provenance must stay Unknown.
    let released_place_unproved = "\
struct s { int n; }; struct h { struct s *m; };
int w(struct h *h, struct s *p) { if (!p) { k_free(h->m); return 0; } k_free(h->m); return p->n; }";
    assert_aliased(released_place_unproved, "p", "h->m");

    // Fresh `p` overwritten by parameter `r` before `k_free(q); return p->n;`
    // on one line loses provenance and must stay Unknown.
    let provenance_overwritten = "\
struct s { int n; };
int w(struct s *q, struct s *r) { struct s *p = k_new(); if (!p) { k_free(q); return 0; } k_free(p); p = r; k_free(q); return p->n; }";
    assert_aliased(provenance_overwritten, "p", "q");
}

/// Every case above, replayed and pinned by `locks/may_alias_one_line_placement.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "may_alias_one_line_placement",
        "w",
        "may_alias_one_line_placement",
        &verdict_lock::canonical_contracts_sha256(&[(
            "may_alias_one_line_placement.qv",
            CONTRACTS,
        )]),
        &[
            (
                "single_line_two_equal_calls_with_provenance_is_safe",
                single_line_two_equal_calls_with_provenance_is_safe as fn(),
            ),
            (
                "single_line_unproved_reads_stay_fail_closed_unknown",
                single_line_unproved_reads_stay_fail_closed_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/may_alias_one_line_placement.verdicts.lock"
    ));
}

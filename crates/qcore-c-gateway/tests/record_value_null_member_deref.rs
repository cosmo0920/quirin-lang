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

//! Card **RECORD-VALUE-NULL-MEMBER-DEREF**: a dereference through a null
//! pointer member of a record value (`r.q->n`) or a null intermediate link of
//! a pointer chain (`p->q->n`) must never be `Safe`, whether as a C02-P
//! borrowed call actual (return or statement) or in family S (`return r.q->n + 1;`).
//!
//! All fixtures use `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` (LLP64-safe).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
struct inner { int n; }; \
struct s { int n; int *ip; void *buf; struct inner in; struct s *q; };";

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
            eprintln!("skipping Clang-dependent record-value null-member test: {reason}");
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
    (status, keys)
}

/// All three required spellings from `RECORD-VALUE-NULL-MEMBER-DEREF`, plus
/// related record-value pointer-member dereference spellings, must NEVER be
/// `Safe` when `r.q` / `r.ip` is null.
#[test]
fn record_value_null_member_deref_is_never_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "spelling 1: return borrowed call actual r.q->n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; return k_read(r.q->n, 0, 0); }",
        ),
        (
            "spelling 2: statement borrowed call actual r.q->n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; k_read(r.q->n, 0, 0); return 0; }",
        ),
        (
            "spelling 3: family S return r.q->n + 1",
            "int w(void) { struct s r = {0}; return r.q->n + 1; }",
        ),
        (
            "family S bare return r.q->n",
            "int w(void) { struct s r = {0}; return r.q->n; }",
        ),
        (
            "family S parenthesised (r.q)->n + 1",
            "int w(void) { struct s r = {0}; return (r.q)->n + 1; }",
        ),
        (
            "family S subscript r.q[0].n + 1",
            "int w(void) { struct s r = {0}; return r.q[0].n + 1; }",
        ),
        (
            "family S star *r.ip + 1",
            "int w(void) { struct s r = {0}; return *r.ip + 1; }",
        ),
        (
            "family S parenthesised star *(r.ip) + 1",
            "int w(void) { struct s r = {0}; return *(r.ip) + 1; }",
        ),
        (
            "return B01 call-in-scalar with r.q->n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; return 1 + k_read(r.q->n, 0, 0); }",
        ),
        (
            "assignment position call with r.q->n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; __PTRDIFF_TYPE__ x = k_read(r.q->n, 0, 0); return x; }",
        ),
        (
            "condition position call with r.q->n",
            "int w(void) { struct s r = {0}; if (k_read(r.q->n, 0, 0) < 0) return -1; return 0; }",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_ne!(
            status, "Safe",
            "{label}: `{body}` must not be Safe (keys={keys:?})"
        );
        assert_eq!(
            status, "Unknown",
            "{label}: `{body}` expected Unknown (got {status}, keys={keys:?})"
        );
    }
}

/// Intermediate link of a `p->q->n` chain: when `p->q = 0` is stored (directly
/// or on one branch of a join), dereferencing `p->q->n` in a borrowed call
/// actual or family S must refuse with `unknown_alias:p->q`.
#[test]
fn chain_null_intermediate_link_is_refused() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "return call actual after p->q = 0",
            "__PTRDIFF_TYPE__ w(struct s *p) { p->q = 0; return k_read(p->q->n, 0, 0); }",
        ),
        (
            "statement call actual after p->q = 0",
            "__PTRDIFF_TYPE__ w(struct s *p) { p->q = 0; k_read(p->q->n, 0, 0); return 0; }",
        ),
        (
            "family S return p->q->n + 1 after p->q = 0",
            "int w(struct s *p) { p->q = 0; return p->q->n + 1; }",
        ),
        (
            "conditional null join on p->q in return call actual",
            "__PTRDIFF_TYPE__ w(struct s *p, int c) { if (c) { p->q = 0; } return k_read(p->q->n, 0, 0); }",
        ),
        (
            "conditional null join on p->q in family S",
            "int w(struct s *p, int c) { if (c) { p->q = 0; } return p->q->n + 1; }",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Unknown", &["unknown_alias:p->q".to_owned()][..]),
            "{label}: `{body}`"
        );
    }
}

/// Positive controls: plain non-pointer record-value members (`r.n`,
/// `r.in.n`, `2 * r.n + 1`, `(*p).n + 1`) and unbound formal chains
/// (`p->q->n` without a null store) stay `Safe`.
#[test]
fn plain_record_members_and_formal_chains_stay_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "return call actual plain r.n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; return k_read(r.n, 0, 0); }",
        ),
        (
            "statement call actual plain r.n",
            "__PTRDIFF_TYPE__ w(void) { struct s r = {0}; k_read(r.n, 0, 0); return 0; }",
        ),
        (
            "family S plain r.n + 1",
            "int w(void) { struct s r = {0}; return r.n + 1; }",
        ),
        (
            "family S nested plain r.in.n + 1",
            "int w(void) { struct s r = {0}; return r.in.n + 1; }",
        ),
        (
            "family S binary multiply 2 * r.n + 1",
            "int w(void) { struct s r = {0}; return 2 * r.n + 1; }",
        ),
        (
            "family S (*p).n + 1 on formal",
            "int w(const struct s *p) { return (*p).n + 1; }",
        ),
        (
            "formal chain p->q->n in return call actual",
            "__PTRDIFF_TYPE__ w(const struct s *p) { return k_read(p->q->n, 0, 0); }",
        ),
        (
            "formal chain p->q->n + 1 in family S",
            "int w(const struct s *p) { return p->q->n + 1; }",
        ),
    ] {
        let (status, keys) = outcome(body);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "{label}: `{body}`"
        );
    }
}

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

//! Card FQ-24 (follow-up K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b amended): the
//! never-bound closures read `__builtin_expect(E, K)` with a literal hint as
//! `E` itself, as rule 5h reads the condition. `rd_kafka_timers_next` tests
//! `likely((rtmr = TAILQ_FIRST(&rkts->rkts_timers)) != NULL)`; the closures
//! bound every variable of the builtin's actual, so `rkts` failed rule 5b's
//! return premise and rule 77 did not read `rtmr`. Each admitted body is
//! paired with its bare `if ((E))` reading, which decides it the same way;
//! the near misses keep the call reading (a named, suffixed or effectful
//! hint, `__builtin_expect_with_probability`) or bind the root through an
//! event inside `E` (an uncontracted call, a rebinding, an address) or after
//! it (a release). Every `Safe` rechecks its certificate. The Lean model is
//! `QCore.BuiltinExpectRootClosure`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep `usize`/`isize` contract
// positions readable on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
void k_other(void *p); \
struct t { int n; struct { struct t *tqe_next; struct t **tqe_prev; } link; }; \
struct s { int n; struct { struct t *tqh_first; struct t **tqh_last; } timers; struct s *next; };";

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
            eprintln!("skipping Clang-dependent builtin-expect root closure test: {reason}");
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

/// The status of `w` and its sorted de-duplicated diagnostic keys.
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

struct Rows(Vec<String>);

impl Rows {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn expect(&mut self, label: &str, body: &str, status: &str, vector: &[&str]) {
        let (measured, keys) = outcome(body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.clone()) != (status, vector.to_vec()) {
            self.0.push(format!(
                "{label}: {body}\n  measured {measured} {keys:?}, expected {status} {vector:?}"
            ));
        }
    }

    fn check(self) {
        assert!(
            self.0.is_empty(),
            "{} rows differ:\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

/// Positive controls: a borrowed call actual read through a null untracked
/// root is refused (`Unknown`, `unknown_alias:p`) in statement, return,
/// B01 call-in-scalar, assignment and condition positions, for scalar and
/// pointer members, chains, and null-joined roots.

// Each case: (id, body, verdict, diagnostics).
const CASES: &[(&str, &str, &str, &[&str])] = &[
    // -- Admitted: the wrapper reads as its operand --------------------------
    (
        "admit_01_timers_next_shape",
        "int w(struct s *rkts) { struct t *rtmr; \
         if (__builtin_expect(((rtmr = (&rkts->timers)->tqh_first) != 0), 1)) return rtmr->n; \
         return -1; }",
        "Safe",
        &[],
    ),
    (
        "admit_02_timers_next_bare",
        "int w(struct s *rkts) { struct t *rtmr; \
         if ((rtmr = (&rkts->timers)->tqh_first) != 0) return rtmr->n; return -1; }",
        "Safe",
        &[],
    ),
    (
        "admit_03_unlikely_null_test",
        "int w(struct s *r) { struct s *n; if (__builtin_expect(!!((n = r->next) == 0), 0)) \
         return -1; return n->n; }",
        "Safe",
        &[],
    ),
    (
        "admit_04_parenthesised_hint",
        "int w(struct s *r) { struct s *n; if (__builtin_expect(((n = r->next) != 0), (1))) \
         return n->n; return -1; }",
        "Safe",
        &[],
    ),
    (
        "admit_05_returned_loaded_local",
        "struct t *w(struct s *rkts) { struct t *rtmr; \
         if (__builtin_expect(((rtmr = (&rkts->timers)->tqh_first) != 0), 1)) return rtmr; \
         return 0; }",
        "Safe",
        &[],
    ),
    (
        "admit_06_wrapper_inside_a_borrowed_actual",
        "long w(struct s *r) { struct s *n; if (__builtin_expect(((n = r->next) != 0), 1)) \
         return k_read(n->n, 0, 0); return 0; }",
        "Safe",
        &[],
    ),
    // -- Near misses: the call reading or an event inside `E` binds the root --
    (
        "keep_01_named_hint",
        "int w(struct s *r, long k) { struct s *n; if (__builtin_expect(((n = r->next) != 0), k)) \
         return n->n; return -1; }",
        "Unknown",
        &["unsupported:unmodeled call, aggregate or indirect access in branch condition"],
    ),
    (
        "keep_02_suffixed_hint",
        "int w(struct s *r) { struct s *n; if (__builtin_expect(((n = r->next) != 0), 1L)) \
         return n->n; return -1; }",
        "Unknown",
        &["unsupported:unmodeled call, aggregate or indirect access in branch condition"],
    ),
    (
        "keep_03_effectful_hint",
        "int w(struct s *r) { struct s *n; \
         if (__builtin_expect(((n = r->next) != 0), k_read(0, 0, 0))) return n->n; return -1; }",
        "Unknown",
        &["unsupported:unmodeled call, aggregate or indirect access in branch condition"],
    ),
    (
        "keep_04_with_probability",
        "int w(struct s *r) { struct s *n; \
         if (__builtin_expect_with_probability(((n = r->next) != 0), 1, 0.9)) return n->n; \
         return -1; }",
        "Unknown",
        &["unsupported:unmodeled call, aggregate or indirect access in branch condition"],
    ),
    (
        "keep_05_uncontracted_call_inside",
        "int w(struct s *r) { struct s *n; \
         if (__builtin_expect(((n = r->next) != 0 && (k_other(r), 1)), 1)) return n->n; \
         return -1; }",
        "Unknown",
        &["unsupported:call to uncontracted function `k_other` in branch condition"],
    ),
    (
        "keep_06_root_rebound_inside",
        "int w(struct s *r) { if (__builtin_expect(((r = r->next) != 0), 1)) return r->n; \
         return -1; }",
        "Unknown",
        &["unsupported:unmodeled call, aggregate or indirect access in branch condition"],
    ),
    (
        "keep_07_root_released_after",
        "int w(struct s *r) { struct s *n; if (__builtin_expect(((n = r->next) != 0), 1)) \
         { k_free(r); return n->n; } return -1; }",
        "Unknown",
        &["unknown_alias:n", "unknown_alias:n/r", "unknown_alias:r"],
    ),
    (
        "keep_08_root_handed_on_before",
        "int w(struct s *r) { struct s *n; k_other(r); \
         if (__builtin_expect(((n = r->next) != 0), 1)) return n->n; return -1; }",
        "Unknown",
        &[
            "unknown_alias:n",
            "unknown_alias:r",
            "unsupported:call to uncontracted function `k_other`",
        ],
    ),
];

#[test]
fn the_wrapper_reads_as_its_operand_and_near_misses_keep_their_answer() {
    if !clang_available() {
        return;
    }
    let mut rows = Rows::new();
    for &(id, body, status, vector) in CASES {
        rows.expect(id, body, status, vector);
    }
    rows.check();
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "descriptor_generic.qv",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("k5_builtin_expect_root_closure");
    for &(id, body, _, _) in CASES {
        let full_source = format!("{DECLARATIONS} {body}");
        let (verdict, diagnostics) = outcome(body);
        session.record(
            id,
            "w",
            "descriptor_generic",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/k5_builtin_expect_root_closure.verdicts.lock"
    ));
}

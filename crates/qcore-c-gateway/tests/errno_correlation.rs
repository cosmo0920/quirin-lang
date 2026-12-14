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

//! Card **CB-5** (gateway rule 5h, amendment *uncorrelated observations*): a
//! leak that rests on two `errno` observations disagreeing (`!= K` before
//! the acquisition, `== K` after it) is a refusal, never `Unsafe`.
//!
//! The positive controls are the shape of Fluent Bit's `new_integer`
//! (`plugins/processor_fts/fts_values.c`): `v` is acquired on the `errno !=
//! ERANGE` arm of a ternary, and the error exit re-reads `errno == ERANGE`.
//! At the base `31a4bc13c` each was `Unsafe` with a `leak` leaf. The negative
//! controls keep their leak: an explicit store between the reads, an
//! unguarded acquisition, different literals, and an exit the second
//! observation does not guard. A correct body stays `Safe`.
//!
//! Every fixture runs the real Clang-backed gateway over synthetic `e_*`
//! contracts (trusted test assumptions, not facts about any library) and the
//! shipped `libc/errno.qv` accessor contract. Statements sit on separate
//! lines, as in the C source: the refusal reads the leak's exit line.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = "module contract;

extern fn e_parse(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn e_new(n: i64) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn e_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn e_fail() -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
";

const ERRNO: &str = include_str!("../../../providers/quirin-provider-libc/contracts/libc/errno.qv");

const DECLARATIONS: &str = "\
long long e_parse(const char *s);\n\
void *e_new(long long n);\n\
void e_free(void *p);\n\
int e_fail(void);\n\
int *__errno_location(void);\n\
#define errno (*__errno_location ())\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("errno_correlation.qv".to_owned(), CONTRACTS.to_owned()),
        ("errno.qv".to_owned(), ERRNO.to_owned()),
    ]))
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
            eprintln!("skipping Clang-dependent errno correlation test: {reason}");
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

/// A diagnostic's key with its line numbers left out (no line is pinned:
/// docs/development/windows-types.md), and the acquisition line it names.
fn key(kind: &LegacyDiagnosticKind) -> (String, Option<usize>) {
    match kind {
        LegacyDiagnosticKind::Leak { acquisition_line } => {
            ("leak".to_owned(), Some(*acquisition_line))
        }
        LegacyDiagnosticKind::Unsupported { description } => {
            let line = description
                .strip_prefix("leak of the line ")
                .and_then(|rest| rest.split(' ').next())
                .and_then(|digits| digits.parse::<usize>().ok());
            let text = match line {
                Some(line) => description.replacen(&format!("line {line} "), "line N ", 1),
                None => description.clone(),
            };
            (format!("unsupported:{text}"), line)
        }
        other => (format!("{other:?}"), None),
    }
}

/// The verdict of `w` and its sorted, de-duplicated diagnostic keys.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let (verdict, keys, _) = measured(body);
    (verdict, keys)
}

/// [`outcome`], with the set of acquisition lines the diagnostics name.
fn measured(body: &str) -> (&'static str, Vec<String>, std::collections::BTreeSet<usize>) {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let verdict = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if verdict == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let (mut keys, lines): (Vec<_>, Vec<_>) = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .unzip();
    keys.sort();
    keys.dedup();
    (verdict, keys, lines.into_iter().flatten().collect())
}

/// The refusal key (its acquisition line left out).
fn refused() -> String {
    format!(
        "unsupported:leak of the line N acquisition rests on two uncorrelated \
         `*__errno_location()` observations (`!= 34` before it, `== 34` after it): \
         reachable only if a call between them stores 34, and no write-set of \
         `*__errno_location()` is in force (rule 5h)"
    )
}

const CASES: &[(&str, &str)] = &[
    (
        "refused_01_ternary_new_integer_shape",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "refused_02_if_else_arms",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         if (errno == 34) v = 0;\n\
         else v = e_new(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "refused_03_unequal_spelling",
        "int w(const char *s) {\n\
         void *v = 0;\n\
         long long n;\n\
         n = e_parse(s);\n\
         if (errno != 34) v = e_new(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_01_explicit_store_between",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         errno = 34;\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_02_unguarded_acquisition",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = e_new(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_03_different_literals",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = errno == 4 ? 0 : e_new(n);\n\
         if (errno == 11) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_04_exit_not_reobserved",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         if (n < 0) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_05_refused_beside_a_real_leak",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (n < 0) {\n\
         return -1;\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "safe_01_released_on_the_error_exit",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         if (errno == 34) {\n\
         e_free(v);\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
];

fn case(id: &str) -> &'static str {
    CASES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, body)| *body)
        .expect("a named case")
}

/// Positive controls: the leak is replaced by the named refusal.
#[test]
fn a_leak_between_disagreeing_observations_is_refused() {
    if !clang_available() {
        return;
    }
    for id in [
        "refused_01_ternary_new_integer_shape",
        "refused_02_if_else_arms",
        "refused_03_unequal_spelling",
    ] {
        let (verdict, keys) = outcome(case(id));
        assert_eq!(verdict, "Unknown", "{id}: {keys:?}");
        assert_eq!(keys, vec![refused()], "{id}");
    }
}

/// Negative controls: a leak no hidden store explains keeps its leaf.
#[test]
fn a_leak_the_observations_do_not_explain_is_kept() {
    if !clang_available() {
        return;
    }
    for id in [
        "kept_01_explicit_store_between",
        "kept_02_unguarded_acquisition",
        "kept_03_different_literals",
        "kept_04_exit_not_reobserved",
    ] {
        let (verdict, keys) = outcome(case(id));
        assert_eq!(verdict, "Unsafe", "{id}: {keys:?}");
        assert_eq!(keys, vec!["leak".to_owned()], "{id}");
    }
    // The refusal is per leak: the unguarded exit's leak of the same
    // acquisition stands beside it.
    let (verdict, keys, lines) = measured(case("kept_05_refused_beside_a_real_leak"));
    assert_eq!(verdict, "Unsafe", "{keys:?}");
    assert_eq!(keys, vec!["leak".to_owned(), refused()], "{keys:?}");
    assert_eq!(lines.len(), 1, "one acquisition: {lines:?}");
}

/// A correct body is unchanged.
#[test]
fn a_released_result_stays_safe() {
    if !clang_available() {
        return;
    }
    let (verdict, keys) = outcome(case("safe_01_released_on_the_error_exit"));
    assert_eq!((verdict, keys), ("Safe", Vec::new()));
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("errno_correlation.qv", CONTRACTS),
        ("errno.qv", ERRNO),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("errno_correlation");
    for &(id, body) in CASES {
        let full_source = format!("{DECLARATIONS}{body}\n");
        let (verdict, diagnostics) = outcome(body);
        session.record(
            id,
            "w",
            "errno_correlation",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/errno_correlation.verdicts.lock"));
}

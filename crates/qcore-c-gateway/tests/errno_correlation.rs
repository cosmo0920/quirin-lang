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

use qcore_c_gateway::diagnostic_presentation::DiagnosticSources;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, SourceLineMap, UnrestrictedLegacyResult, analyze_prepared_translation_unit,
    analyze_unrestricted_c11, check_legacy_safety_certificate, prepare_translation_unit,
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

const WRITE_SET_CONTRACTS: &str = "module contract;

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

extern fn e_new_nostore(n: i64) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_errno_no_store_on_success();
};

extern fn e_nostore_helper(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_no_store();
};

extern fn e_may_store_other(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_may_store(12);
};

extern fn e_strtol(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_may_store(22, 34);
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

const WRITE_SET_DECLARATIONS: &str = "\
long long e_parse(const char *s);\n\
void *e_new(long long n);\n\
void e_free(void *p);\n\
int e_fail(void);\n\
void *e_new_nostore(long long n);\n\
long long e_nostore_helper(const char *s);\n\
long long e_may_store_other(const char *s);\n\
long long e_strtol(const char *s);\n\
int *__errno_location(void);\n\
#define errno (*__errno_location ())\n";

fn write_set_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "errno_write_set.qv".to_owned(),
            WRITE_SET_CONTRACTS.to_owned(),
        ),
        ("errno.qv".to_owned(), ERRNO.to_owned()),
    ]))
    .expect("the write-set fixtures load")
}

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

/// [`outcome`] over [`WRITE_SET_DECLARATIONS`] and [`write_set_contracts`].
fn write_set_outcome(body: &str) -> (&'static str, Vec<String>) {
    let (verdict, keys, _) = measured_with(body, WRITE_SET_DECLARATIONS, &write_set_contracts());
    (verdict, keys)
}

/// [`outcome`], with the set of acquisition lines the diagnostics name.
fn measured(body: &str) -> (&'static str, Vec<String>, std::collections::BTreeSet<usize>) {
    measured_with(body, DECLARATIONS, &contracts())
}

fn measured_with(
    body: &str,
    declarations: &str,
    contracts: &ResourceContracts,
) -> (&'static str, Vec<String>, std::collections::BTreeSet<usize>) {
    let source = format!("{declarations}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        contracts,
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
    "unsupported:leak of the line N acquisition rests on two uncorrelated \
     `*__errno_location()` observations (`!= 34` before it, `== 34` after it): \
     reachable only if a call between them stores 34, and no write-set of \
     `*__errno_location()` is in force (rule 5h)"
        .to_owned()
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

const WRITE_SET_CASES: &[(&str, &str)] = &[
    (
        "discharged_01_ternary_no_store_on_success",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "discharged_02_if_else_no_store_on_success",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         if (errno == 34) v = 0;\n\
         else v = e_new_nostore(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "discharged_03_unequal_no_store_on_success",
        "int w(const char *s) {\n\
         void *v = 0;\n\
         long long n;\n\
         n = e_parse(s);\n\
         if (errno != 34) v = e_new_nostore(n);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "discharged_04_intervening_may_store_other",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         n = e_may_store_other(s);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "discharged_05_intervening_no_store",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         n = e_nostore_helper(s);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_06_strtol_may_store_erange_between",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new(n);\n\
         n = e_strtol(s);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "kept_07_strtol_may_store_erange_after_nostore_acq",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         n = e_strtol(s);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "refused_04_intervening_unannotated_after_nostore_acq",
        "int w(const char *s) {\n\
         void *v;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         n = e_parse(s);\n\
         if (errno == 34) {\n\
         return e_fail();\n\
         }\n\
         if (!v) return -1;\n\
         e_free(v);\n\
         return 1;\n\
         }",
    ),
    (
        "refused_05_second_nostore_on_success_call_between",
        "int w(const char *s) {\n\
         void *v;\n\
         void *u;\n\
         long long n;\n\
         errno = 0;\n\
         n = e_parse(s);\n\
         v = errno == 34 ? 0 : e_new_nostore(n);\n\
         u = e_new_nostore(n);\n\
         if (errno == 34) {\n\
         e_free(u);\n\
         return e_fail();\n\
         }\n\
         e_free(u);\n\
         if (!v) return -1;\n\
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

fn write_set_case(id: &str) -> &'static str {
    WRITE_SET_CASES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, body)| *body)
        .expect("a named write-set case")
}

/// Card `CUSTODY-BREAKAGE-ERRNO-WRITE-SET`: under an explicit declared no-store
/// premise (on success for the acquiring call, and `no_store` or `may_store`
/// excluding `K` for any other intervening call), the disagreeing-observation
/// leak path is proved infeasible and discharged to `Safe`.
#[test]
fn declared_no_store_write_set_discharges_infeasible_leak_to_safe() {
    if !clang_available() {
        return;
    }
    for id in [
        "discharged_01_ternary_no_store_on_success",
        "discharged_02_if_else_no_store_on_success",
        "discharged_03_unequal_no_store_on_success",
        "discharged_04_intervening_may_store_other",
        "discharged_05_intervening_no_store",
    ] {
        let (verdict, keys) = write_set_outcome(write_set_case(id));
        assert_eq!(verdict, "Safe", "{id}: {keys:?}");
        assert!(keys.is_empty(), "{id}: {keys:?}");
    }
}

/// Card `CUSTODY-BREAKAGE-ERRNO-WRITE-SET`: an intervening call declared
/// `resource_errno_may_store(K)` (e.g. `strtol` storing `ERANGE = 34`) opens
/// the observation fact so the genuine leak is decided `Unsafe`, while an
/// unannotated intervening call or a second `no_store_on_success` call remains
/// fail-closed `Unknown`.
#[test]
fn declared_may_store_decides_unsafe_and_unproven_stays_refused() {
    if !clang_available() {
        return;
    }
    for id in [
        "kept_06_strtol_may_store_erange_between",
        "kept_07_strtol_may_store_erange_after_nostore_acq",
    ] {
        let (verdict, keys) = write_set_outcome(write_set_case(id));
        assert_eq!(verdict, "Unsafe", "{id}: {keys:?}");
        assert_eq!(keys, vec!["leak".to_owned()], "{id}");
    }
    for id in [
        "refused_04_intervening_unannotated_after_nostore_acq",
        "refused_05_second_nostore_on_success_call_between",
    ] {
        let (verdict, keys) = write_set_outcome(write_set_case(id));
        assert_eq!(verdict, "Unknown", "{id}: {keys:?}");
        assert_eq!(keys, vec![refused()], "{id}");
    }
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

/// Card `CUSTODY-BREAKAGE-ERRNO-REFUSAL-LINE`: when a local header shifts the
/// preprocessed line numbers away from the primary source lines, presenting the
/// rule 5h observation-leak refusal maps its acquisition line back to the
/// original `file:line`, matching how `Leak` presents the same acquisition.
#[test]
fn refusal_presentation_maps_shifted_acquisition_line_to_source() {
    if !clang_available() {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "qcore_errno_refusal_line_{}_{}",
        std::process::id(),
        stamp
    ));
    std::fs::create_dir_all(&dir).expect("create temp include dir");
    // Multi-line synthetic header (no host system headers; LLP64-safe) so the
    // preprocessed line numbers in the primary unit are strictly greater than
    // the original source line numbers.
    let header_contents = format!(
        "/* padding to shift preprocessed lines */\n\
         typedef int qcore_pad_1;\n\
         typedef int qcore_pad_2;\n\
         typedef int qcore_pad_3;\n\
         typedef int qcore_pad_4;\n\
         typedef int qcore_pad_5;\n\
         {DECLARATIONS}"
    );
    std::fs::write(dir.join("errno_decls.h"), &header_contents).expect("write temp header");

    let body = case("kept_05_refused_beside_a_real_leak");
    let source = format!("#include \"errno_decls.h\"\n{body}\n");
    let source_acq_line = source
        .lines()
        .enumerate()
        .find_map(|(idx, line)| line.contains("e_new(n)").then_some(idx + 1))
        .expect("acquisition line in source");
    let source_exit_line = source
        .lines()
        .enumerate()
        .find_map(|(idx, line)| line.contains("return e_fail();").then_some(idx + 1))
        .expect("refused exit line in source");

    let include_path = dir.to_string_lossy().into_owned();
    let prepared = prepare_translation_unit(&C11TranslationUnit {
        source: &source,
        include_paths: vec![include_path],
        ..Default::default()
    });
    let _ = std::fs::remove_dir_all(&dir);

    let preprocessed = prepared
        .preprocessed_source()
        .expect("fixture preprocesses cleanly");
    let result = analyze_prepared_translation_unit(&prepared, "w", &contracts())
        .expect("fixture analysed cleanly");
    let function = program(&result).functions.get("w").expect("w analysed");
    let sources = DiagnosticSources::new(prepared.locations(), prepared.raw_source(), preprocessed);

    let leak_diag = function
        .diagnostics
        .iter()
        .find(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. }))
        .expect("kept real leak beside refusal");
    let refusal_diag = function
        .diagnostics
        .iter()
        .find(|d| matches!(d.kind, LegacyDiagnosticKind::Unsupported { .. }))
        .expect("rule 5h observation-leak refusal");

    let LegacyDiagnosticKind::Leak {
        acquisition_line: preprocessed_acq_line,
    } = leak_diag.kind
    else {
        unreachable!();
    };
    assert!(
        preprocessed_acq_line > source_acq_line,
        "header must shift preprocessed line ({preprocessed_acq_line}) past source line ({source_acq_line})"
    );

    let expected_acq_site = format!("unit.c:{source_acq_line}");
    let expected_exit_site = format!("unit.c:{source_exit_line}");

    let presented_leak = sources.describe(leak_diag, "unit.c");
    let presented_refusal = sources.describe(refusal_diag, "unit.c");

    assert!(
        presented_leak.description.contains(&expected_acq_site),
        "leak should name {expected_acq_site}: {}",
        presented_leak.description
    );
    assert_eq!(presented_refusal.site, expected_exit_site);
    assert!(
        presented_refusal.description.starts_with(&format!(
            "unsupported: leak of the acquisition at {expected_acq_site} rests on two uncorrelated "
        )),
        "refusal should map acquisition to {expected_acq_site}: {}",
        presented_refusal.description
    );
    assert!(
        !presented_refusal
            .description
            .contains(&format!("line {preprocessed_acq_line}")),
        "refusal must not leak preprocessed line {preprocessed_acq_line}: {}",
        presented_refusal.description
    );

    // Negative control: without an established SourceLineMap, presentation
    // fails closed to `preprocessed line <N>` rather than fabricating a source
    // coordinate.
    let unlocated = SourceLineMap::default();
    let unlocated_sources = DiagnosticSources::new(&unlocated, prepared.raw_source(), preprocessed);
    let fallback = unlocated_sources.describe(refusal_diag, "unit.c");
    assert!(
        fallback.description.contains(&format!(
            "acquisition at preprocessed line {preprocessed_acq_line} rests on two uncorrelated "
        )),
        "unlocated refusal should fall back to preprocessed line: {}",
        fallback.description
    );
}

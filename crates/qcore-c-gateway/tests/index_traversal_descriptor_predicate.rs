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

//! Card **W43-INDEX-TRAVERSAL-DESCRIPTOR-PREDICATE**: the traversal scalar-fact
//! join, unbound scalar copy, and target-free scalar return rules must consult
//! the custody-carrying value predicate (`DescriptorNames`) so descriptor-typed
//! `int` variables never bypass descriptor custody checks, while ordinary
//! non-descriptor `int` counters and indices continue to certify `Safe`.
//!
//! Uses `__SIZE_TYPE__` and `__INTPTR_TYPE__` so declarations are identical
//! under LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/descriptor_generic.qv");

/// C declarations matching `descriptor_generic.qv` with LLP64-safe integer
/// spellings (`__SIZE_TYPE__` / `__INTPTR_TYPE__`).
const DECLARATIONS: &str = "\
int k_open(const char *path); \
int k_close(int fd); \
__INTPTR_TYPE__ k_read(int fd, void *buffer, __SIZE_TYPE__ size); \
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p);";

fn contracts(extra: &str) -> ResourceContracts {
    let source = if extra.is_empty() {
        CONTRACTS.to_owned()
    } else {
        format!("{CONTRACTS}\n{extra}")
    };
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_descriptor_predicate.qcore".to_owned(),
        source,
    )]))
    .expect("descriptor predicate fixture contracts load")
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

fn analyze(body: &str, extra_contracts: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(extra_contracts),
        if extra_contracts.is_empty() {
            ""
        } else {
            "added contract: w borrows its descriptor formal"
        },
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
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

fn outcome(body: &str, extra_contracts: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body, extra_contracts);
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
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => {
                "kind_mismatched_release".to_owned()
            }
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_close".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

const OWN_DESCRIPTOR_FORMAL_CONTRACT: &str = "\
extern fn w(fd: i32, flag: i32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(fd, valid);\n\
    ensures normal resource_kind(fd, descriptor);\n\
    ensures normal resource_borrowed(flag);\n\
    ensures normal resource_return_none();\n\
};";

#[test]
fn ordinary_non_descriptor_scalar_counters_and_copies_certify() {
    if !clang_available() {
        return;
    }
    let body = "\
int w(const char *s, int n) {\n\
    int i = 0;\n\
    int last = 0;\n\
    while (i < n && s[i] != ':') {\n\
        last = i;\n\
        i++;\n\
    }\n\
    return last;\n\
}";
    let (status, keys) = outcome(body, "");
    assert_eq!((status, keys.as_slice()), ("Safe", &[] as &[String]));
}

#[test]
fn descriptor_copied_and_joined_across_loop_keeps_obligation() {
    if !clang_available() {
        return;
    }
    let closed = "\
void w(int n) {\n\
    int fd = k_open(\"p\");\n\
    if (fd < 0) return;\n\
    int cur = fd;\n\
    int next = cur;\n\
    int i = 0;\n\
    while (i < n) {\n\
        next = cur;\n\
        cur = next;\n\
        i++;\n\
    }\n\
    k_close(cur);\n\
}";
    let (status, keys) = outcome(closed, "");
    assert_eq!((status, keys.as_slice()), ("Safe", &[] as &[String]));

    let leaked = "\
void w(int n) {\n\
    int fd = k_open(\"p\");\n\
    if (fd < 0) return;\n\
    int cur = fd;\n\
    int i = 0;\n\
    while (i < n) {\n\
        int next = cur;\n\
        cur = next;\n\
        i++;\n\
    }\n\
}";
    let (status, keys) = outcome(leaked, "");
    assert_eq!(
        status, "Unsafe",
        "leaked loop descriptor must be Unsafe: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "leak"),
        "expected leak diagnostic, got {keys:?}"
    );
}

#[test]
fn descriptor_one_sided_target_free_join_and_return_refuses() {
    if !clang_available() {
        return;
    }
    // `copy` is a descriptor name (via `copy = fd` from the declared
    // descriptor formal `fd`). Joining `copy = 0` (target-free) with an
    // unbound path must NOT drop `copy`'s binding via the one-sided scalar
    // join, and returning `copy` must NOT bypass `EscapeIfOwned` via
    // `scalar_fact`.
    let body = "\
int w(int fd, int flag) {\n\
    int copy;\n\
    if (flag) {\n\
        copy = 0;\n\
    }\n\
    if (flag) {\n\
        copy = fd;\n\
        k_close(copy);\n\
        return 0;\n\
    }\n\
    k_close(fd);\n\
    return copy;\n\
}";
    let (status, keys) = outcome(body, OWN_DESCRIPTOR_FORMAL_CONTRACT);
    assert_eq!(
        status, "Unknown",
        "descriptor-carrying `copy` joined with target-free binding must stay Unknown, got {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "unknown_alias:copy"),
        "expected unknown_alias:copy, got {keys:?}"
    );
}

#[test]
fn descriptor_unbound_copy_refuses_scalar_copy_exemption() {
    if !clang_available() {
        return;
    }
    // `a` and `b` are descriptor names (`a = fd`, `b = a`). Copying unbound
    // `a` into `b` on the `!flag` path must NOT use the custody-free scalar
    // copy exemption.
    let body = "\
int w(int fd, int flag) {\n\
    int a;\n\
    int b;\n\
    if (flag) {\n\
        a = fd;\n\
        k_close(a);\n\
        return 0;\n\
    }\n\
    b = a;\n\
    k_close(fd);\n\
    return b;\n\
}";
    let (status, keys) = outcome(body, OWN_DESCRIPTOR_FORMAL_CONTRACT);
    assert_eq!(
        status, "Unknown",
        "unbound copy of descriptor-carrying `a` must stay Unknown, got {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "unknown_alias:a"),
        "expected unknown_alias:a, got {keys:?}"
    );
}

#[test]
fn opened_descriptor_joined_with_sentinel_across_branch_never_certifies_unguarded() {
    if !clang_available() {
        return;
    }
    let joined_sentinel = "\
void w(int flag) {\n\
    int fd = -1;\n\
    if (flag) {\n\
        fd = k_open(\"p\");\n\
        if (fd < 0) return;\n\
    }\n\
    k_close(fd);\n\
}";
    let (status, keys) = outcome(joined_sentinel, "");
    assert_ne!(
        status, "Safe",
        "descriptor joined with -1 and closed unguarded must never certify Safe: {keys:?}"
    );

    let joined_zero = "\
void w(int flag) {\n\
    int fd = 0;\n\
    if (flag) {\n\
        fd = k_open(\"p\");\n\
        if (fd < 0) return;\n\
    }\n\
    k_close(fd);\n\
}";
    let (status, keys) = outcome(joined_zero, "");
    assert_ne!(
        status, "Safe",
        "descriptor joined with 0 and closed unguarded must never certify Safe: {keys:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_descriptor_predicate.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_descriptor_predicate",
        "w",
        "index_traversal_descriptor_predicate",
        &verdict_lock::canonical_contracts_sha256(&[
            ("index_traversal_descriptor_predicate.qcore", CONTRACTS),
            (
                "own_descriptor_formal.qcore",
                OWN_DESCRIPTOR_FORMAL_CONTRACT,
            ),
        ]),
        &[
            (
                "ordinary_non_descriptor_scalar_counters_and_copies_certify",
                ordinary_non_descriptor_scalar_counters_and_copies_certify as fn(),
            ),
            (
                "descriptor_copied_and_joined_across_loop_keeps_obligation",
                descriptor_copied_and_joined_across_loop_keeps_obligation as fn(),
            ),
            (
                "descriptor_one_sided_target_free_join_and_return_refuses",
                descriptor_one_sided_target_free_join_and_return_refuses as fn(),
            ),
            (
                "descriptor_unbound_copy_refuses_scalar_copy_exemption",
                descriptor_unbound_copy_refuses_scalar_copy_exemption as fn(),
            ),
            (
                "opened_descriptor_joined_with_sentinel_across_branch_never_certifies_unguarded",
                opened_descriptor_joined_with_sentinel_across_branch_never_certifies_unguarded
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_descriptor_predicate.verdicts.lock"
    ));
}

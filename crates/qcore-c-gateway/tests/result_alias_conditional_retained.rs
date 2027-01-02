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

//! Card `W43-RESULT-ALIAS-CONDITIONAL-AND-RETAINED`:
//! conditional alias-or-fresh-allocation (`realpath`-shaped) and
//! retained-storage (`pthread_getspecific`-shaped) result boundaries stay
//! fail-closed (`Unknown`, never `Safe`), and freeing a borrowed result-alias
//! never certifies `Safe`, while unconditional borrowed result-alias calls
//! (`strchr`-shaped `resource_return_interior` and `memcpy`-shaped
//! `resource_return_alias`) certify `Safe` with certificate recheck.
//!
//! - Negative fail-closed controls:
//!   1. Uncontracted `realpath`-shaped call with `NULL` (`(char *)0`) stays
//!      `Unknown` with `call to uncontracted function \`q_realpath\``.
//!   2. Uncontracted `realpath`-shaped call with a buffer argument stays
//!      `Unknown` with `call to uncontracted function \`q_realpath\``.
//!   3. Uncontracted `pthread_getspecific`-shaped retained getter stays
//!      `Unknown` with `call to uncontracted function \`q_tls_get\``.
//!   4. A `resource_return_none()` `pthread_getspecific`-shaped getter whose
//!      returned pointer is freed stays `Unknown` (`UnknownAlias`), never `Safe`.
//!   5. Freeing a borrowed exact result-alias (`resource_return_alias`) stays
//!      `Unknown` (`UnknownAlias`), never `Safe`.
//!   6. Freeing a borrowed interior result-alias (`resource_return_interior`,
//!      `strchr`-shaped) is accused as `Unsafe` (`InvalidRelease`), never `Safe`.
//! - Positive controls:
//!   7. Unconditional borrowed interior result-alias (`strchr`-shaped
//!   `resource_return_interior`) used read-only while freeing the owned base
//!   certifies `Safe` with certificate recheck.
//!   8. Unconditional borrowed exact result-alias (`resource_return_alias`)
//!   used read-only while freeing the owned base certifies `Safe` with
//!   certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
char *q_alloc(void);
void q_free(void *p);
void q_inspect(const char *s);
char *q_strchr(const char *s, int c);
char *q_alias_exact(char *dst);
char *q_realpath(const char *path, char *resolved);
void *q_tls_get(unsigned int key);
void *q_tls_get_none(unsigned int key);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn q_inspect(s: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn q_strchr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(c);
    ensures normal resource_return_interior(s, nullable);
};

extern fn q_alias_exact(dst: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_return_alias(dst, nonnull);
};

extern fn q_tls_get_none(key: u32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(key);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "result_alias_conditional_retained.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic resource contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent result-alias-conditional-retained test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_uncontracted_call(&self, callee: &str) -> bool {
        let expected = format!("call to uncontracted function `{callee}`");
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description == &expected)
        })
    }

    fn has_unknown_alias(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::UnknownAlias { .. }))
    }

    fn has_invalid_release(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::InvalidRelease { .. }))
    }
}

fn run_subject(source: &str) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &resource_contracts(),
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_realpath_with_null_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(const char *path) {
    char *resolved = q_realpath(path, (char *)0);
    if (resolved != (char *)0) {
        q_free(resolved);
    }
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted realpath(path, NULL) must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("q_realpath"),
        "uncontracted realpath(path, NULL) must report uncontracted call: {run:?}"
    );
}

#[test]
fn uncontracted_realpath_with_buffer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(const char *path) {
    char *buf = q_alloc();
    char *resolved = q_realpath(path, buf);
    if (resolved != (char *)0) {
        q_inspect(resolved);
    }
    q_free(buf);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted realpath(path, buf) must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("q_realpath"),
        "uncontracted realpath(path, buf) must report uncontracted call: {run:?}"
    );
}

#[test]
fn uncontracted_retained_tls_getter_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(unsigned int key) {
    void *val = q_tls_get(key);
    if (val != (void *)0) {
        q_inspect((const char *)val);
    }
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted retained TLS getter must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("q_tls_get"),
        "uncontracted retained TLS getter must report uncontracted call: {run:?}"
    );
}

#[test]
fn freeing_return_none_retained_tls_getter_result_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(unsigned int key) {
    void *val = q_tls_get_none(key);
    q_free(val);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "freeing a return_none retained getter result must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unknown_alias(),
        "freeing a return_none retained getter result must report UnknownAlias: {run:?}"
    );
}

#[test]
fn freeing_borrowed_exact_result_alias_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    char *p = q_alloc();
    char *a = q_alias_exact(p);
    q_free(a);
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "freeing a borrowed exact result-alias must stay Unknown: {run:?}"
    );
    assert!(
        run.has_unknown_alias(),
        "freeing a borrowed exact result-alias must report UnknownAlias: {run:?}"
    );
}

#[test]
fn freeing_borrowed_interior_result_alias_is_unsafe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    char *p = q_alloc();
    char *hit = q_strchr(p, 65);
    if (hit != (char *)0) {
        q_free(hit);
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "freeing a borrowed interior result-alias must be Unsafe: {run:?}"
    );
    assert!(
        run.has_invalid_release(),
        "freeing a borrowed interior result-alias must report InvalidRelease: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: unconditional borrowed result-alias calls certify Safe
// ---------------------------------------------------------------------------

#[test]
fn unconditional_strchr_interior_alias_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    char *p = q_alloc();
    char *hit = q_strchr(p, 65);
    if (hit != (char *)0) {
        q_inspect(hit);
    }
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "unconditional strchr-shaped interior result-alias must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe strchr-shaped interior result-alias must carry no diagnostics: {run:?}"
    );
}

#[test]
fn unconditional_exact_result_alias_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    char *p = q_alloc();
    char *a = q_alias_exact(p);
    q_inspect(a);
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "unconditional exact result-alias must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe exact result-alias must carry no diagnostics: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/result_alias_conditional_retained.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "result_alias_conditional_retained",
        "subject",
        "result_alias_conditional_retained",
        &verdict_lock::canonical_contracts_sha256(&[(
            "result_alias_conditional_retained.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_realpath_with_null_stays_unknown",
                uncontracted_realpath_with_null_stays_unknown as fn(),
            ),
            (
                "uncontracted_realpath_with_buffer_stays_unknown",
                uncontracted_realpath_with_buffer_stays_unknown as fn(),
            ),
            (
                "uncontracted_retained_tls_getter_stays_unknown",
                uncontracted_retained_tls_getter_stays_unknown as fn(),
            ),
            (
                "freeing_return_none_retained_tls_getter_result_stays_unknown",
                freeing_return_none_retained_tls_getter_result_stays_unknown as fn(),
            ),
            (
                "freeing_borrowed_exact_result_alias_stays_unknown",
                freeing_borrowed_exact_result_alias_stays_unknown as fn(),
            ),
            (
                "freeing_borrowed_interior_result_alias_is_unsafe",
                freeing_borrowed_interior_result_alias_is_unsafe as fn(),
            ),
            (
                "unconditional_strchr_interior_alias_certifies_safe",
                unconditional_strchr_interior_alias_certifies_safe as fn(),
            ),
            (
                "unconditional_exact_result_alias_certifies_safe",
                unconditional_exact_result_alias_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/result_alias_conditional_retained.verdicts.lock"
    ));
}

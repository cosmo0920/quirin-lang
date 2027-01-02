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

//! Card `W44-CALLEE-EXTERNAL-INLINE-DEFINITION`:
//! A C99/C11 non-`static` `inline` function definition (external linkage,
//! C11 §6.7.4p7) may be bypassed for an external definition from another
//! translation unit at link time, so `derive_custody_summaries` must NOT
//! publish a summary from its body unless linkage is internal (`static` /
//! `static inline`, without `extern`) or an explicit contract is declared.
//!
//! - Negative fail-closed controls:
//!   1. Bare `inline` helper (`inline void ext_inline_free(void *p) { q_free(p); }`
//!      and `inline void ext_inline_borrow(void *p) { r_borrow_code(p); }`)
//!      publishes NO summary and leaves its caller fail-closed `Unknown`
//!      (never `Safe`) with `call to uncontracted function`.
//!   2. `extern inline` helper (`extern inline void ext_inline_free(void *p) ...`
//!      and `extern inline void ext_inline_borrow(void *p) ...`) likewise
//!      publishes NO summary and leaves its caller fail-closed `Unknown`.
//!   3. GNU `__inline__` without `static` and a prior file-scope `inline`
//!      declaration paired with a non-`static` definition likewise publish NO
//!      summary and leave their caller fail-closed `Unknown`.
//! - Positive controls:
//!   4. `static inline void internal_helper(void *p) { r_borrow_code(p); }`
//!   and `static inline void internal_free(void *p) { q_free(p); }`
//!   (internal linkage) publish validated summaries and their callers
//!   certify `Safe` with certificate recheck.
//!   5. An explicit contract declared for an `inline` function governs call
//!   sites so its caller certifies `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long`
// at contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
void r_borrow_code(void *p);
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
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_borrow_code(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn ext_contracted_borrow(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn resource_contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "callee_external_inline.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct CustodyRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl CustodyRun {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn has_uncontracted_call(&self, callee: &str) -> bool {
        let expected = format!("call to uncontracted function `{callee}`");
        self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                LegacyDiagnosticKind::Unsupported { description } if description == &expected
            )
        })
    }
}

fn run_custody(source: &str) -> CustodyRun {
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
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    CustodyRun {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: non-`static` `inline` helpers
// ---------------------------------------------------------------------------

#[test]
fn bare_inline_helper_publishes_no_summary_and_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    for (callee, source) in [
        (
            "ext_inline_free",
            "inline void ext_inline_free(void *p) { q_free(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_inline_free(p); }",
        ),
        (
            "ext_inline_borrow",
            "inline void ext_inline_borrow(void *p) { r_borrow_code(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_inline_borrow(p); q_free(p); }",
        ),
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "non-static `inline` callee `{callee}` must leave caller Unknown: {source}\n{res:?}"
        );
        assert!(
            res.has_uncontracted_call(callee),
            "expected uncontracted-call refusal for `{callee}`: {res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: `extern inline` helpers
// ---------------------------------------------------------------------------

#[test]
fn extern_inline_helper_publishes_no_summary_and_caller_stays_unknown() {
    if !clang_available() {
        return;
    }
    for (callee, source) in [
        (
            "ext_inline_free",
            "extern inline void ext_inline_free(void *p) { q_free(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_inline_free(p); }",
        ),
        (
            "ext_inline_borrow",
            "extern inline void ext_inline_borrow(void *p) { r_borrow_code(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_inline_borrow(p); q_free(p); }",
        ),
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "`extern inline` callee `{callee}` must leave caller Unknown: {source}\n{res:?}"
        );
        assert!(
            res.has_uncontracted_call(callee),
            "expected uncontracted-call refusal for `{callee}`: {res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: GNU `__inline__` and prior `inline` decl
// ---------------------------------------------------------------------------

#[test]
fn gnu_inline_and_prior_inline_decl_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (callee, source) in [
        (
            "ext_gnu_inline_borrow",
            "__inline__ void ext_gnu_inline_borrow(void *p) { r_borrow_code(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_gnu_inline_borrow(p); q_free(p); }",
        ),
        (
            "ext_prior_inline_borrow",
            "inline void ext_prior_inline_borrow(void *p);\n\
             void ext_prior_inline_borrow(void *p) { r_borrow_code(p); }\n\
             void subject(void) { void *p = q_alloc(); ext_prior_inline_borrow(p); q_free(p); }",
        ),
    ] {
        let res = run_custody(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "external-linkage inline variant `{callee}` must leave caller Unknown: {source}\n{res:?}"
        );
        assert!(
            res.has_uncontracted_call(callee),
            "expected uncontracted-call refusal for `{callee}`: {res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive controls: `static inline` (internal linkage) and explicit contract
// ---------------------------------------------------------------------------

#[test]
fn static_inline_helper_publishes_summary_and_caller_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run_custody` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "static inline void internal_helper(void *p) { r_borrow_code(p); }\n\
         void subject(void) { void *p = q_alloc(); internal_helper(p); q_free(p); }",
        "static inline void internal_free(void *p) { q_free(p); }\n\
         void subject(void) { void *p = q_alloc(); internal_free(p); }",
        "static __inline__ void internal_gnu_helper(void *p) { r_borrow_code(p); }\n\
         void subject(void) { void *p = q_alloc(); internal_gnu_helper(p); q_free(p); }",
    ] {
        let res = run_custody(source);
        assert!(
            res.safe(),
            "`static inline` internal-linkage helper must publish its summary and certify Safe: {source}\n{res:?}"
        );
    }
}

#[test]
fn explicitly_contracted_external_inline_governs_call_site() {
    if !clang_available() {
        return;
    }
    let source = "\
inline void ext_contracted_borrow(void *p) { r_borrow_code(p); }
void subject(void) { void *p = q_alloc(); ext_contracted_borrow(p); q_free(p); }
";
    let res = run_custody(source);
    assert!(
        res.safe(),
        "explicit contract declared for external inline callee must govern call sites and certify Safe:\n{res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callee_external_inline.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callee_external_inline",
        "subject",
        "callee_external_inline",
        &verdict_lock::canonical_contracts_sha256(&[(
            "callee_external_inline.qcore",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "bare_inline_helper_publishes_no_summary_and_caller_stays_unknown",
                bare_inline_helper_publishes_no_summary_and_caller_stays_unknown as fn(),
            ),
            (
                "extern_inline_helper_publishes_no_summary_and_caller_stays_unknown",
                extern_inline_helper_publishes_no_summary_and_caller_stays_unknown as fn(),
            ),
            (
                "gnu_inline_and_prior_inline_decl_stay_unknown",
                gnu_inline_and_prior_inline_decl_stay_unknown as fn(),
            ),
            (
                "static_inline_helper_publishes_summary_and_caller_certifies_safe",
                static_inline_helper_publishes_summary_and_caller_certifies_safe as fn(),
            ),
            (
                "explicitly_contracted_external_inline_governs_call_site",
                explicitly_contracted_external_inline_governs_call_site as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/callee_external_inline.verdicts.lock"));
}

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

//! Card **K7-CTYPE-TABLE-READS**, end to end through the real gateway:
//! read-only glibc `<ctype.h>` locale-table classification observations
//! (`(*__ctype_b_loc())[expr]`, `(*__ctype_tolower_loc())[expr]`,
//! `(*__ctype_toupper_loc())[expr]`) are custody-neutral scalar observations,
//! while writes, pointer escapes, local definitions, bad prototypes, and
//! uncontracted calls in `expr` stay refused fail-closed, and pointer
//! dereferences inside `expr` keep their liveness and non-null obligations.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
typedef int __int32_t; \
extern const unsigned short int **__ctype_b_loc(void); \
extern const __int32_t **__ctype_tolower_loc(void); \
extern const __int32_t **__ctype_toupper_loc(void); \
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
int ext(int);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qv".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        (
            "derived_result_generic.qv".to_owned(),
            include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
        ),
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
            eprintln!("skipping Clang-dependent K7-CTYPE test: {reason}");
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

fn outcome_raw(source: &str) -> (&'static str, Vec<String>) {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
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
    verdict_lock::record_running_case(source, status, keys.clone());
    (status, keys)
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    outcome_raw(&format!("{DECLARATIONS} {body}"))
}

#[test]
fn read_only_ctype_table_observations_are_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        // isspace in if condition
        "int w(int c) { if ((*__ctype_b_loc())[(int)(c)] & (unsigned short int)8192) return 1; return 0; }",
        // negated isspace over pointer dereference
        "int w(const char *p) { if (!((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192)) return 1; return 0; }",
        // check_indent-style loop
        "int w(const char *p) { while (*p && ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)1)) { p++; } return (int)(unsigned char)*p; }",
        // rtrim-style loop
        "__SIZE_TYPE__ w(const char *s, __SIZE_TYPE__ len) { while (len > 0 && ((*__ctype_b_loc())[(int)((unsigned char)s[len - 1])] & (unsigned short int)8192)) { len--; } return len; }",
        // rd_hexdump-style ternary ?: into local
        "int w(const char *p) { int ch = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)16384) ? (int)(unsigned char)*p : '.'; return ch; }",
        // rd_hexdump-style ternary ?: into output buffer
        "void w(char *out, const char *in, __SIZE_TYPE__ i) { out[i] = ((*__ctype_b_loc())[(int)((unsigned char)in[i])] & (unsigned short int)16384) ? in[i] : '.'; }",
        // scalar declaration and assignment
        "int w(int c) { int ws = ((*__ctype_b_loc())[(int)(c)] & (unsigned short int)8192) != 0; return ws; }",
        // tolower / toupper in statements
        "int w(const char *p) { int lo = (*__ctype_tolower_loc())[(int)((unsigned char)*p)]; int hi = (*__ctype_toupper_loc())[(int)((unsigned char)*p)]; return lo + hi; }",
        // tolower in return
        "int w(const char *p) { return (*__ctype_tolower_loc())[(int)((unsigned char)*p)]; }",
        // masked classification in return
        "int w(int c) { return ((*__ctype_b_loc())[(int)(c)] & (unsigned short int)8192) != 0; }",
        // live checked allocation dereferenced in index
        "int w(void) { char *p = k_alloc(16); if (!p) return 0; int r = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) != 0; k_free(p); return r; }",
    ];
    for case in cases {
        let (status, keys) = outcome(case);
        assert_eq!(
            (status, keys.as_slice()),
            ("Safe", &[][..]),
            "expected Safe for:\n{case}"
        );
    }
}

#[test]
fn pointer_obligations_inside_ctype_index_are_enforced() {
    if !clang_available() {
        return;
    }
    // Use-after-release inside the index expression must be caught as Unsafe.
    let uaf = "\
        int w(void) { \
            char *p = k_alloc(16); \
            if (!p) return 0; \
            k_free(p); \
            if ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) return 1; \
            return 0; \
        }";
    let (status, keys) = outcome(uaf);
    assert_eq!(
        status, "Unsafe",
        "UAF in ctype index must be Unsafe: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "UseAfterRelease"),
        "expected UseAfterRelease diagnostic, got: {keys:?}"
    );

    // Unchecked-null allocation dereferenced inside the index expression must NOT be Safe.
    let unchecked_null = "\
        int w(void) { \
            char *p = k_alloc(16); \
            int r = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) != 0; \
            if (p) k_free(p); \
            return r; \
        }";
    let (status, keys) = outcome(unchecked_null);
    assert_ne!(
        status, "Safe",
        "unchecked-null deref in ctype index must not be Safe: {keys:?}"
    );
}

#[test]
fn writes_escapes_and_bad_declarations_stay_refused() {
    if !clang_available() {
        return;
    }
    let refused_with_default_decls = [
        // Write via cast through __ctype_b_loc()
        "void w(int c) { ((unsigned short *)*__ctype_b_loc())[c] = 0; }",
        // Write via cast through __ctype_tolower_loc()
        "void w(int c) { ((int *)*__ctype_tolower_loc())[c] = 0; }",
        // Pointer escape: saving __ctype_b_loc()
        "int w(void) { const unsigned short **p = __ctype_b_loc(); return p != 0; }",
        // Pointer escape: saving *__ctype_b_loc()
        "int w(int c) { const unsigned short *t = *__ctype_b_loc(); return t[c]; }",
        // Pointer escape: returning __ctype_b_loc()
        "const unsigned short **w(void) { return __ctype_b_loc(); }",
        // Pointer escape: returning *__ctype_b_loc()
        "const unsigned short *w(void) { return *__ctype_b_loc(); }",
        // Taking address of table element
        "int w(int c) { const unsigned short *p = &(*__ctype_b_loc())[c]; return p != 0; }",
        // Uncontracted call inside index expression (condition)
        "int w(int c) { if ((*__ctype_b_loc())[ext(c)] & (unsigned short int)8192) return 1; return 0; }",
        // Uncontracted call inside index expression (statement)
        "int w(int c) { int r = (*__ctype_tolower_loc())[ext(c)]; return r; }",
        // Uncontracted call beside ctype read
        "int w(int c) { if (((*__ctype_b_loc())[c] & 8192) && ext(c)) return 1; return 0; }",
    ];
    for case in refused_with_default_decls {
        let (status, keys) = outcome(case);
        assert_eq!(
            status, "Unknown",
            "expected Unknown (fail-closed) for:\n{case}\ngot keys: {keys:?}"
        );
    }

    // Custom-declaration refusals (local body, non-const, wrong arity, unknown name).
    let refused_custom = [
        // Local definition with body
        "static const unsigned short tbl[1] = {0}; \
         static const unsigned short *ptr = tbl; \
         const unsigned short **__ctype_b_loc(void) { return &ptr; } \
         int w(int c) { if ((*__ctype_b_loc())[c] & 1) return 1; return 0; }",
        // Non-const table pointer (also allows direct write)
        "extern unsigned short **__ctype_b_loc(void); \
         void w(int c) { (*__ctype_b_loc())[c] = 0; }",
        // Non-const table pointer even on read
        "extern unsigned short **__ctype_b_loc(void); \
         int w(int c) { if ((*__ctype_b_loc())[c] & 8192) return 1; return 0; }",
        // Non-zero parameter prototype
        "extern const unsigned short **__ctype_b_loc(int x); \
         int w(int c) { if ((*__ctype_b_loc(0))[c] & 8192) return 1; return 0; }",
        // Unknown accessor with identical signature
        "extern const unsigned short **__other_table_loc(void); \
         int w(int c) { if ((*__other_table_loc())[c] & 8192) return 1; return 0; }",
    ];
    for source in refused_custom {
        let (status, keys) = outcome_raw(source);
        assert_eq!(
            status, "Unknown",
            "expected Unknown (fail-closed) for:\n{source}\ngot keys: {keys:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/k7_ctype_table_reads.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "k7_ctype_table_reads",
        "w",
        "k7_ctype_table_reads",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "descriptor_generic.qv",
                include_str!("fixtures/contracts/descriptor_generic.qv"),
            ),
            (
                "derived_result_generic.qv",
                include_str!("fixtures/contracts/derived_result_generic.qv"),
            ),
        ]),
        &[
            (
                "read_only_ctype_table_observations_are_safe",
                read_only_ctype_table_observations_are_safe as fn(),
            ),
            (
                "pointer_obligations_inside_ctype_index_are_enforced",
                pointer_obligations_inside_ctype_index_are_enforced as fn(),
            ),
            (
                "writes_escapes_and_bad_declarations_stay_refused",
                writes_escapes_and_bad_declarations_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/k7_ctype_table_reads.verdicts.lock"));
}

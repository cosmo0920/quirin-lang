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

//! Card **K7-OWN-ARRAY-ELEMENT-PLACES**, end to end through the real gateway:
//! read-only scalar member accesses (`arr[idx].field`) on a function's own
//! block-scope (automatic or `static`) array of non-union records are admitted
//! when the array is never address-taken, the accessed field is a non-pointer
//! non-volatile non-atomic scalar, and the index is a custody-free scalar
//! expression; writes to static record arrays, pointer-valued element fields,
//! `volatile`/`_Atomic` fields or arrays, union elements, address-taken
//! arrays, and unmodeled/unsafe index expressions stay strictly fail-closed.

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
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
int unknown_call(void); \
void take_ptr(const void *p); \
typedef unsigned int color_t; \
enum color_e { COLOR_A = 1, COLOR_B = 2 };";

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
            eprintln!("skipping Clang-dependent K7-OWN-ARRAY-ELEMENT-PLACES test: {reason}");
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
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

#[test]
fn block_scope_static_and_automatic_record_array_scalar_reads_are_safe() {
    if !clang_available() {
        return;
    }
    let safe_cases = [
        // Block-scope static anonymous struct array in condition and return.
        "int w(int i) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             if (exp[i].in == 1) return exp[i].out; \
             return 0; \
         }",
        // Block-scope static record array in a loop using sizeof(exp) / sizeof(exp[0]).
        "int w(int x) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             __SIZE_TYPE__ i; \
             for (i = 0; i < sizeof(exp) / sizeof(exp[0]); i++) { \
                 if (exp[i].in == x) return exp[i].out; \
             } \
             return 0; \
         }",
        // Block-scope static record array with nested struct member and scalar assignment.
        "int w(int i) { \
             struct inner { int a; int b; }; \
             static const struct { struct inner pair; int out; } exp[] = { {{1, 2}, 3}, {{4, 5}, 6} }; \
             int v = exp[i].pair.a + exp[i].out; \
             return v; \
         }",
        // Block-scope static record array carrying an unused pointer field; reading scalar field only.
        "int w(int i) { \
             static const struct { const char *label; int in; int out; } exp[] = { {\"a\", 1, 2}, {\"b\", 3, 4} }; \
             if (exp[i].in == 3) return exp[i].out; \
             return 0; \
         }",
        // Block-scope automatic record array in condition, scalar assignment, and return.
        "int w(int i) { \
             const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             int x = exp[i].in; \
             if (x == 1) return exp[i].out; \
             return 0; \
         }",
        // Block-scope static record array alongside managed allocation (properly freed).
        "int w(int i) { \
             static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
             void *p = k_alloc(16); \
             if (!p) return 0; \
             if (exp[i].in == 1) { k_free(p); return exp[i].out; } \
             k_free(p); \
             return 0; \
         }",
    ];
    for case in safe_cases {
        assert_eq!(outcome(case), ("Safe", Vec::new()), "{case}");
    }
}

#[test]
fn custody_violations_alongside_own_array_reads_remain_unsafe() {
    if !clang_available() {
        return;
    }
    // Leak is still caught when a block-scope static record array is read.
    let leak_case = "int w(int i) { \
         static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
         void *p = k_alloc(16); \
         if (!p) return 0; \
         if (exp[i].in == 1) return exp[i].out; \
         k_free(p); \
         return 0; \
     }";
    let (status, keys) = outcome(leak_case);
    assert_eq!(status, "Unsafe", "{leak_case}: {keys:?}");
    assert!(keys.iter().any(|k| k == "leak"), "{keys:?}");

    // Use-after-release in the subscript index expression is still caught!
    let uar_index = "int w(void) { \
         static const struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
         int *p = (int *)k_alloc(sizeof(int)); \
         if (!p) return 0; \
         k_free(p); \
         return exp[*p].in; \
     }";
    let (status, keys) = outcome(uar_index);
    assert_eq!(status, "Unsafe", "{uar_index}: {keys:?}");
    assert!(keys.iter().any(|k| k == "UseAfterRelease"), "{keys:?}");
}

#[test]
fn fail_closed_refusals_for_disallowed_shapes() {
    if !clang_available() {
        return;
    }
    let refused_cases = [
        // Pointer-valued element field read (static).
        (
            "static pointer field read",
            "int w(int i) { \
                 static const struct { const char *name; int in; } exp[] = { {\"a\", 1} }; \
                 const char *s = exp[i].name; \
                 return s != 0; \
             }",
        ),
        // Pointer-valued element field read (automatic).
        (
            "automatic pointer field read",
            "int w(int i) { \
                 const struct { const char *name; int in; } exp[] = { {\"a\", 1} }; \
                 const char *s = exp[i].name; \
                 return s != 0; \
             }",
        ),
        // Write to static block-scope record array.
        (
            "static record array write",
            "int w(int i) { \
                 static struct { int in; int out; } exp[] = { {1, 2}, {3, 4} }; \
                 exp[i].in = 9; \
                 return 0; \
             }",
        ),
        // Volatile field in static record array.
        (
            "volatile field",
            "int w(int i) { \
                 static struct { volatile int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        // Volatile array of records.
        (
            "volatile array",
            "int w(int i) { \
                 static volatile struct { int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        // _Atomic field in static record array.
        (
            "atomic field",
            "int w(int i) { \
                 static struct { _Atomic int in; int out; } exp[] = { {1, 2} }; \
                 return exp[i].in; \
             }",
        ),
        // Union element array (static).
        (
            "static union array",
            "int w(int i) { \
                 static const union { int in; int *p; } exp[] = { {1} }; \
                 return exp[i].in; \
             }",
        ),
        // Union element array (automatic).
        (
            "automatic union array",
            "int w(int i) { \
                 const union { int in; int *p; } exp[] = { {1} }; \
                 return exp[i].in; \
             }",
        ),
        // Struct containing a union member (static).
        (
            "struct with union member",
            "int w(int i) { \
                 static const struct { union { int in; int *p; } u; } exp[] = { {{1}} }; \
                 return exp[i].u.in; \
             }",
        ),
        // Address-taken static array via &exp[0].
        (
            "static address taken &exp[0]",
            "int w(int i) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 const void *p = &exp[0]; \
                 if (p) return exp[i].in; \
                 return 0; \
             }",
        ),
        // Address-taken automatic array via &exp[0].
        (
            "automatic address taken &exp[0]",
            "int w(int i) { \
                 const struct { int in; int out; } exp[] = { {1, 2} }; \
                 const void *p = &exp[0]; \
                 if (p) return exp[i].in; \
                 return 0; \
             }",
        ),
        // Address-taken static array via call decay take_ptr(exp).
        (
            "static call decay take_ptr(exp)",
            "int w(int i) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 take_ptr(exp); \
                 return exp[i].in; \
             }",
        ),
        // Address-taken automatic array via contracted borrowed call decay d_len((const char *)exp).
        (
            "automatic contracted call decay",
            "int w(int i) { \
                 const struct { int in; int out; } exp[] = { {1, 2} }; \
                 __SIZE_TYPE__ n = d_len((const char *)exp); \
                 if (n > 0) return exp[i].in; \
                 return 0; \
             }",
        ),
        // Unmodeled call in subscript index.
        (
            "call in subscript index",
            "int w(void) { \
                 static const struct { int in; int out; } exp[] = { {1, 2} }; \
                 return exp[unknown_call()].in; \
             }",
        ),
        // Thread-local block-scope record array stays refused.
        (
            "thread-local record array",
            "int w(int i) { \
                 static _Thread_local struct { int in; int out; } exp[2]; \
                 return exp[i].in; \
             }",
        ),
    ];
    for (label, case) in refused_cases {
        let (status, keys) = outcome(case);
        assert_eq!(
            status, "Unknown",
            "{label}: expected Unknown, got {status} ({keys:?})\n{case}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/k7_own_array_element_places.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "k7_own_array_element_places",
        "w",
        "k7_own_array_element_places",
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
                "block_scope_static_and_automatic_record_array_scalar_reads_are_safe",
                block_scope_static_and_automatic_record_array_scalar_reads_are_safe as fn(),
            ),
            (
                "custody_violations_alongside_own_array_reads_remain_unsafe",
                custody_violations_alongside_own_array_reads_remain_unsafe as fn(),
            ),
            (
                "fail_closed_refusals_for_disallowed_shapes",
                fail_closed_refusals_for_disallowed_shapes as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/k7_own_array_element_places.verdicts.lock"
    ));
}

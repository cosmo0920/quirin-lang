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

//! Card **W44-TAIL-NAME-ACTUALS**: focused Windows LLP64-safe integration tests
//! for plain-name tracked pointer actuals in declared variadic tails (`printf`,
//! `fprintf`, `snprintf`, `mk_print`), reproducing Monkey's
//! `cb_debug_chunk_complete` shape and verifying ownership preservation,
//! liveness checking (`UseAfterClose` for closed streams / non-`Safe` refusal
//! for released heap pointers), and fail-closed refusal for non-borrowed-tail
//! and uncontracted variadic callees.

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/text.rs"]
mod text;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;
use text::normalize_newlines;

const STDIO: &str = include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdio.qv");
const MONKEY_LOGGING: &str =
    include_str!("../../../providers/qcore-provider-libevent/contracts/monkey/logging.qv");

/// LLP64-safe declarations: `__SIZE_TYPE__` keeps `size_t` identical to Clang's
/// target model on both LP64 Linux and LLP64 Windows MSVC.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef struct _IO_FILE FILE;
extern FILE *stderr;
void *mk_mem_alloc(size_t size);
void mk_mem_free(void *ptr);
FILE *fopen(const char *path, const char *mode);
int fclose(FILE *stream);
int printf(const char *format, ...);
int fprintf(FILE *stream, const char *format, ...);
int snprintf(char *s, size_t maxlen, const char *format, ...);
int sprintf(char *s, const char *format, ...);
void mk_print(int level, const char *format, ...);
int uncontracted_log(const char *format, ...);
";

const MK_MEM_CONTRACTS: &str = "\
module contract;

extern fn mk_mem_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn mk_mem_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};
";

fn contract_texts() -> std::collections::BTreeMap<String, String> {
    let mut sources = clang_gap::contract_sources();
    sources.insert("libc/stdio.qv".to_owned(), normalize_newlines(STDIO));
    sources.insert(
        "monkey/logging.qv".to_owned(),
        normalize_newlines(MONKEY_LOGGING),
    );
    sources.insert("mk_mem.qcore".to_owned(), MK_MEM_CONTRACTS.to_owned());
    sources
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&contract_texts()).expect("contracts load")
}

fn analyze(source: &str, function: &str) -> LegacyFunctionSummary {
    let full = format!("{DECLARATIONS}\n{source}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &full,
            ..Default::default()
        },
        function,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{full}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate).expect("a Safe certificate rechecks");
    }
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            certificate.summary.functions[function].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary.functions[function].clone(),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[function].clone(),
        other => panic!("no summary for `{function}`: {other:?}"),
    };
    verdict_lock::record_running_case(
        &full,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect::<Vec<_>>(),
    );
    summary
}

/// Reproduces Monkey's `cb_debug_chunk_complete` shape: a live `mk_mem_alloc`
/// buffer passed by plain name to `printf`, `fprintf`, `snprintf`, and
/// `mk_print`, then released with `mk_mem_free` -> `Safe`.
#[test]
fn live_tracked_allocation_in_declared_tail_discharges_when_freed() {
    if !clang_available() {
        return;
    }
    for (name, call) in [
        ("printf", "printf(\"len=%zu buf='%s'\\n\", in_len, buf);"),
        (
            "fprintf",
            "fprintf(stderr, \"len=%zu buf='%s'\\n\", in_len, buf);",
        ),
        (
            "snprintf",
            "snprintf(out, sizeof(out), \"len=%zu buf='%s'\", in_len, buf);",
        ),
        (
            "mk_print",
            "mk_print(1, \"len=%zu buf='%s'\", in_len, buf);",
        ),
    ] {
        let body = format!(
            "int cb_debug_chunk_complete(size_t in_len) {{ \
               char out[64]; \
               char *buf = mk_mem_alloc(in_len + 1); \
               if (!buf) {{ return -1; }} \
               {call} \
               mk_mem_free(buf); \
               return 0; \
             }}"
        );
        let summary = analyze(&body, "cb_debug_chunk_complete");
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "{name}: expected Safe, got {:?}",
            summary.diagnostics
        );
    }
}

/// Ownership preservation: passing a live tracked allocation in a declared
/// variadic tail and NOT freeing it must still accuse `Leak` (`Unsafe`),
/// proving the tail read neither releases nor escapes the allocation.
#[test]
fn live_tracked_allocation_in_declared_tail_without_free_reports_leak() {
    if !clang_available() {
        return;
    }
    for (name, call) in [
        ("printf", "printf(\"%s\", buf);"),
        ("fprintf", "fprintf(stderr, \"%s\", buf);"),
        ("snprintf", "snprintf(out, sizeof(out), \"%s\", buf);"),
        ("mk_print", "mk_print(1, \"%s\", buf);"),
    ] {
        let body = format!(
            "void subject(size_t n) {{ \
               char out[64]; \
               char *buf = mk_mem_alloc(n); \
               if (!buf) {{ return; }} \
               {call} \
             }}"
        );
        let summary = analyze(&body, "subject");
        assert_eq!(
            summary.status,
            AnalysisStatus::Unsafe,
            "{name}: expected Unsafe(Leak), got {:?}",
            summary.diagnostics
        );
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
            "{name}: expected Leak diagnostic, got {:?}",
            summary.diagnostics
        );
    }
}

/// Liveness checking: a closed `FILE *` stream passed in a declared variadic
/// tail accuses `UseAfterClose` (`Unsafe`), and a freed heap allocation passed
/// in the tail is refused (never `Safe`).
#[test]
fn released_tracked_resource_in_declared_tail_is_rejected() {
    if !clang_available() {
        return;
    }
    for (name, call) in [
        ("printf", "printf(\"%p\", f);"),
        ("fprintf", "fprintf(stderr, \"%p\", f);"),
        ("snprintf", "snprintf(out, sizeof(out), \"%p\", f);"),
        ("mk_print", "mk_print(1, \"%p\", f);"),
    ] {
        let body = format!(
            "void subject(const char *path) {{ \
               char out[64]; \
               FILE *f = fopen(path, \"r\"); \
               if (!f) {{ return; }} \
               fclose(f); \
               {call} \
             }}"
        );
        let summary = analyze(&body, "subject");
        assert_eq!(
            summary.status,
            AnalysisStatus::Unsafe,
            "{name}: expected Unsafe(UseAfterClose), got {:?}",
            summary.diagnostics
        );
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterClose { .. })),
            "{name}: expected UseAfterClose diagnostic, got {:?}",
            summary.diagnostics
        );
    }

    // Freed heap allocation in a declared borrowed tail is never Safe.
    let heap_body = "\
        void subject(size_t n) { \
          char *buf = mk_mem_alloc(n); \
          if (!buf) { return; } \
          mk_mem_free(buf); \
          printf(\"%s\", buf); \
        }";
    let heap_summary = analyze(heap_body, "subject");
    assert_ne!(
        heap_summary.status,
        AnalysisStatus::Safe,
        "released heap allocation in tail must not be Safe: {:?}",
        heap_summary.diagnostics
    );
}

/// Fail-closed boundary: both an uncontracted variadic callee and a
/// data-only-tail callee (`sprintf`, which declares `resource_variadic_data_tail()`
/// without `resource_variadic_borrowed_tail()`) must refuse a tracked pointer
/// in the tail as `Unknown`.
#[test]
fn uncontracted_and_data_only_tail_callees_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    let uncontracted = analyze(
        "void subject(size_t n) { \
           char *buf = mk_mem_alloc(n); \
           if (!buf) { return; } \
           uncontracted_log(\"%s\", buf); \
           mk_mem_free(buf); \
         }",
        "subject",
    );
    assert_eq!(
        uncontracted.status,
        AnalysisStatus::Unknown,
        "uncontracted variadic call must be Unknown: {:?}",
        uncontracted.diagnostics
    );

    let data_only = analyze(
        "void subject(size_t n) { \
           char out[64]; \
           char *buf = mk_mem_alloc(n); \
           if (!buf) { return; } \
           sprintf(out, \"%s\", buf); \
           mk_mem_free(buf); \
         }",
        "subject",
    );
    assert_eq!(
        data_only.status,
        AnalysisStatus::Unknown,
        "data-only variadic tail must refuse tracked pointer fail-closed: {:?}",
        data_only.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/w44_tail_name_actuals.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "w44_tail_name_actuals",
        "per-case",
        "w44_tail_name_actuals",
        &{
            let sources = contract_texts();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "live_tracked_allocation_in_declared_tail_discharges_when_freed",
                live_tracked_allocation_in_declared_tail_discharges_when_freed as fn(),
            ),
            (
                "live_tracked_allocation_in_declared_tail_without_free_reports_leak",
                live_tracked_allocation_in_declared_tail_without_free_reports_leak as fn(),
            ),
            (
                "released_tracked_resource_in_declared_tail_is_rejected",
                released_tracked_resource_in_declared_tail_is_rejected as fn(),
            ),
            (
                "uncontracted_and_data_only_tail_callees_refuse_fail_closed",
                uncontracted_and_data_only_tail_callees_refuse_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/w44_tail_name_actuals.verdicts.lock"));
}

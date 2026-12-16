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

//! Card **FQ-58** (follow-up CG22-CALLBACK-OPEN-ACTUALS): the callback actuals
//! rule 11p's resolution left open, over the production declarations.
//!
//! * **A declared null default.** `rd_kafka_topic_partition_list_sort`
//!   (`qcore-provider-librdkafka` `topic_partition.qv`) now states
//!   `resource_callback_invoked_or_default(cmp, _, _, opaque)`, citing the
//!   body's own default comparator: a null pointer constant comparator
//!   invokes no caller function (rule 57's null default). A non-null
//!   comparator, a local that may hold null and a formal are decided as
//!   before; the declaration without the default keeps the null refusal.
//! * **A compatible-function-type `BitCast`.** `pthread_once`
//!   (`quirin-provider-libc` `threads.qv`) over a K&R definition
//!   `static void f() {…}`: Clang's implicit `BitCast` from `void (*)()` to
//!   `void (*)(void)` is read as `f` only when the unit defines `f` and every
//!   declaration of it is `void ()` or `void (void)` (rule 11p amended,
//!   `QCore.CompatibleFunctionCast`). No definition, a later definition with
//!   a parameter, and an explicit cast keep `callback-undecided`.
//! * **A formal** stays an open set (`callback-undecided`).
//!
//! Every case is pinned by `locks/cg22_callback_open_actuals.verdicts.lock`.
//! Prototypes spell sizes as `__SIZE_TYPE__` (the LLP64 notice,
//! `docs/development/windows-types.md`); there are no enumerations.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const SORT_CONTRACT: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/topic_partition.qv"
);
const THREADS_CONTRACT: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/threads.qv");

/// The same declaration without the null default: the negative control.
const SORT_WITHOUT_DEFAULT: &str = "\
module contract;
extern fn rd_kafka_topic_partition_list_sort(rktparlist: ptr<mut, u8>, cmp: fnptr, opaque: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rktparlist);
    ensures normal resource_borrowed(cmp);
    ensures normal resource_borrowed(opaque);
    ensures normal resource_callback_invoked(cmp, _, _, opaque);
    ensures normal resource_return_none();
};
";

fn contracts(sources: &[(&str, &str)]) -> ResourceContracts {
    load_resource_contract_sources(
        &sources
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect(),
    )
    .expect("the contracts load")
}

const SORT_PRELUDE: &str = "\
#include <stddef.h>
typedef struct rd_kafka_topic_partition_list_s { int cnt; int size; void *elems; } rd_kafka_topic_partition_list_t;
void rd_kafka_topic_partition_list_sort(rd_kafka_topic_partition_list_t *rktparlist, int (*cmp)(const void *, const void *, void *), void *opaque);
int ext_cmp(const void *a, const void *b, void *opaque);
";

const SORT_FIXTURE: &str = "\
static int cmp_identity(const void *a, const void *b, void *opaque) { return *(const int *)a - *(const int *)b; }
void sort_null(rd_kafka_topic_partition_list_t *l) { rd_kafka_topic_partition_list_sort(l, NULL, NULL); }
void sort_zero(rd_kafka_topic_partition_list_t *l) { rd_kafka_topic_partition_list_sort(l, 0, NULL); }
void sort_identity(rd_kafka_topic_partition_list_t *l) { rd_kafka_topic_partition_list_sort(l, cmp_identity, NULL); }
void sort_external(rd_kafka_topic_partition_list_t *l) { rd_kafka_topic_partition_list_sort(l, ext_cmp, NULL); }
void sort_formal(rd_kafka_topic_partition_list_t *l, int (*f)(const void *, const void *, void *)) { rd_kafka_topic_partition_list_sort(l, f, NULL); }
void sort_null_local(rd_kafka_topic_partition_list_t *l) { int (*f)(const void *, const void *, void *) = NULL; rd_kafka_topic_partition_list_sort(l, f, NULL); }
";

const ONCE_PRELUDE: &str = "\
typedef int pthread_once_t;
int pthread_once(pthread_once_t *once_control, void (*init_routine)(void));
void ext_knr();
";

const ONCE_FIXTURE: &str = "\
static pthread_once_t once_control;
static int counter;
static void knr_identity() { counter = 1; }
static void proto_identity(void) { counter = 1; }
static void knr_redeclared();
static void knr_redeclared() { counter = 2; }
static void knr_prototyped();
static void knr_prototyped(void) { counter = 3; }
static void knr_late();
int once_knr(void) { return pthread_once(&once_control, knr_identity); }
int once_knr_address(void) { return pthread_once(&once_control, &knr_identity); }
int once_proto(void) { return pthread_once(&once_control, proto_identity); }
int once_redeclared(void) { return pthread_once(&once_control, knr_redeclared); }
int once_prototyped(void) { return pthread_once(&once_control, knr_prototyped); }
int once_external(void) { return pthread_once(&once_control, ext_knr); }
int once_late(void) { return pthread_once(&once_control, knr_late); }
int once_cast(void) { return pthread_once(&once_control, (void (*)(void))knr_identity); }
int once_formal(void (*f)(void)) { return pthread_once(&once_control, f); }
int call_local(void) { void (*f)(void) = knr_identity; f(); return counter; }
static void knr_late(int a) { counter = a; }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent FQ-58 test: {reason}");
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn verdict(status: AnalysisStatus) -> &'static str {
    match status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Pending => "Pending",
        AnalysisStatus::Unknown => "Unknown",
    }
}

/// Each function's verdict and complete, sorted diagnostic vector.
fn rows(
    text: &str,
    entry: &str,
    environment: &ResourceContracts,
) -> BTreeMap<String, (&'static str, Vec<String>)> {
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: text,
            ..Default::default()
        },
        entry,
        environment,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            let mut diagnostics: Vec<String> = row
                .diagnostics
                .iter()
                .map(|d| match &d.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        format!("unsupported:{description}")
                    }
                    other => format!("{other:?}"),
                })
                .collect();
            diagnostics.sort();
            diagnostics.dedup();
            (name.clone(), (verdict(row.status), diagnostics))
        })
        .collect()
}

fn sort_text() -> String {
    format!("{SORT_PRELUDE}\n{SORT_FIXTURE}\n")
}

fn once_text() -> String {
    format!("{ONCE_PRELUDE}\n{ONCE_FIXTURE}\n")
}

fn sort_rows() -> BTreeMap<String, (&'static str, Vec<String>)> {
    rows(
        &sort_text(),
        "sort_null",
        &contracts(&[("librdkafka/topic_partition.qv", SORT_CONTRACT)]),
    )
}

fn sort_rows_without_default() -> BTreeMap<String, (&'static str, Vec<String>)> {
    rows(
        &sort_text(),
        "sort_null",
        &contracts(&[("sort_without_default.qv", SORT_WITHOUT_DEFAULT)]),
    )
}

fn once_rows() -> BTreeMap<String, (&'static str, Vec<String>)> {
    rows(
        &once_text(),
        "once_knr",
        &contracts(&[("libc/threads.qv", THREADS_CONTRACT)]),
    )
}

fn refused_with(row: &(&'static str, Vec<String>), key: &str) -> bool {
    row.0 != "Safe" && row.1.iter().any(|d| d.contains(key))
}

#[test]
fn a_null_comparator_reads_as_the_declared_default() {
    if !clang_available() {
        return;
    }
    let rows = sort_rows();
    for name in ["sort_null", "sort_zero", "sort_identity"] {
        assert_eq!(rows[name].0, "Safe", "{name}: {:?}", rows[name]);
    }
    // Only a null pointer constant is the default: a local that may hold
    // null, and a formal, stay open sets; an external comparator has no
    // contract in force.
    assert!(
        refused_with(&rows["sort_null_local"], "callback-undecided"),
        "{:?}",
        rows["sort_null_local"]
    );
    assert!(
        refused_with(&rows["sort_formal"], "callback-undecided"),
        "{:?}",
        rows["sort_formal"]
    );
    assert!(
        refused_with(&rows["sort_external"], "callback-uncontracted"),
        "{:?}",
        rows["sort_external"]
    );
}

#[test]
fn without_the_default_a_null_comparator_stays_open() {
    if !clang_available() {
        return;
    }
    let rows = sort_rows_without_default();
    for name in ["sort_null", "sort_zero", "sort_null_local", "sort_formal"] {
        assert!(
            refused_with(&rows[name], "callback-undecided"),
            "{name}: {:?}",
            rows[name]
        );
    }
    assert_eq!(
        rows["sort_identity"].0, "Safe",
        "{:?}",
        rows["sort_identity"]
    );
}

#[test]
fn a_compatible_unprototyped_designator_is_its_function() {
    if !clang_available() {
        return;
    }
    let rows = once_rows();
    for name in [
        "knr_identity",
        "proto_identity",
        "once_knr",
        "once_knr_address",
        "once_proto",
        "once_redeclared",
        "once_prototyped",
    ] {
        assert_eq!(rows[name].0, "Safe", "{name}: {:?}", rows[name]);
    }
}

#[test]
fn an_unproved_cast_or_a_formal_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    let rows = once_rows();
    // No definition in the unit, a definition with a parameter after the
    // call, a formal.
    for name in ["once_external", "once_late", "once_formal"] {
        assert!(
            refused_with(&rows[name], "callback-undecided"),
            "{name}: {:?}",
            rows[name]
        );
    }
    // An explicit cast is refused before the callback is read (the return
    // expression's own gate); it is never `Safe`.
    assert_eq!(rows["once_cast"].0, "Unknown", "{:?}", rows["once_cast"]);
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("cg22_callback_open_actuals");
    let mut record = |prefix: &str,
                      entry: &str,
                      label: &str,
                      contract_sources: &[(&str, &str)],
                      text: &str,
                      rows: BTreeMap<String, (&'static str, Vec<String>)>| {
        let sha = verdict_lock::canonical_contracts_sha256(contract_sources);
        for (name, (verdict, diagnostics)) in rows {
            session.record(
                format!("{prefix}/{name}"),
                entry,
                label,
                &sha,
                text,
                verdict,
                diagnostics,
            );
        }
    };
    record(
        "sort_default",
        "sort_null",
        "librdkafka_topic_partition",
        &[("librdkafka/topic_partition.qv", SORT_CONTRACT)],
        &sort_text(),
        sort_rows(),
    );
    record(
        "sort_without_default",
        "sort_null",
        "sort_without_default",
        &[("sort_without_default.qv", SORT_WITHOUT_DEFAULT)],
        &sort_text(),
        sort_rows_without_default(),
    );
    record(
        "once",
        "once_knr",
        "libc_threads",
        &[("libc/threads.qv", THREADS_CONTRACT)],
        &once_text(),
        once_rows(),
    );
    session.verify_or_emit(include_str!(
        "locks/cg22_callback_open_actuals.verdicts.lock"
    ));
}

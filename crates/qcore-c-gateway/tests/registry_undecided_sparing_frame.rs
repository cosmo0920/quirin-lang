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

//! Card `REGISTRY-UNDECIDED-CALL-POISONS-EVERY-BINDING` (gateway rule 10a
//! sparing frame for a `ContractCall` refused at transfer, including
//! `callback-registry-undecided` under rule 13w).
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long` at contract positions) so
//! they read identically on LP64 Linux and LLP64 Windows.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
extern fn c_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn c_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
};

extern fn c_list_new(size: i32, free_cb: fnptr) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(free_cb);
    ensures normal resource_callback_registered(free_cb, result);
    ensures normal resource_return_owned(nonnull);
};

extern fn c_list_new_with_ctx(ctx: ptr<mut, u8>, free_cb: fnptr) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(free_cb);
    ensures normal resource_callback_registered(free_cb, result);
    ensures normal resource_return_owned(nonnull);
};
"#;

// Self-contained declarations using `__SIZE_TYPE__` (Windows LLP64 safe).
const PRELUDE: &str = "\
struct list { void **elems; int cnt; void (*free_cb)(void *); };
void *c_alloc(__SIZE_TYPE__ n);
void c_free(void *p);
struct list *c_list_new(int size, void (*free_cb)(void *));
struct list *c_list_new_with_ctx(void *ctx, void (*free_cb)(void *));
void opaque_take(void **slot);
";

fn environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "registry_sparing.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent REGISTRY-UNDECIDED-CALL-POISONS-EVERY-BINDING test: {reason}"
            );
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

#[derive(Debug)]
struct SubjectOutcome {
    status: AnalysisStatus,
    unsupported: Vec<String>,
    unknown_aliases: Vec<String>,
}

fn run_subject(source: &str) -> SubjectOutcome {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &environment(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let row = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("missing subject row in {summary:?}"));
    let mut unsupported = Vec::new();
    let mut unknown_aliases = Vec::new();
    for diag in &row.diagnostics {
        match &diag.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                unsupported.push(description.clone());
            }
            LegacyDiagnosticKind::UnknownAlias { variable } => {
                unknown_aliases.push(variable.clone());
            }
            _ => {}
        }
    }
    SubjectOutcome {
        status: row.status,
        unsupported,
        unknown_aliases,
    }
}

/// The `rd_kafka_cgrp_consumer_assignment_with_metadata` shape:
/// `*missing_topic_ids = c_list_new(1, c_free);` inside a loop refuses as
/// `callback-registry-undecided` (and unsanctioned owned store), keeping the
/// function `Unknown`, while sparing the unrelated non-address-taken local
/// `assignment_with_metadata` so `return assignment_with_metadata;` picks up
/// no spurious `UnknownAlias` or `NullableUse`.
#[test]
fn unrelated_local_is_spared_across_registry_undecided_call_in_loop() {
    if !clang_available() {
        return;
    }
    let out = run_subject(
        "void *subject(struct list **missing_topic_ids, int n) {\n\
           void *assignment_with_metadata = c_alloc(16);\n\
           int i;\n\
           for (i = 0; i < n; i++) {\n\
             if (!*missing_topic_ids) {\n\
               *missing_topic_ids = c_list_new(1, c_free);\n\
             }\n\
           }\n\
           return assignment_with_metadata;\n\
         }",
    );
    assert_eq!(out.status, AnalysisStatus::Unknown, "{out:?}");
    assert!(
        out.unsupported
            .iter()
            .any(|d| d.contains("callback-registry-undecided")),
        "expected callback-registry-undecided refusal: {out:?}"
    );
    assert!(
        !out.unknown_aliases
            .iter()
            .any(|v| v == "assignment_with_metadata"),
        "unrelated non-address-taken local must not get spurious UnknownAlias: {out:?}"
    );
    assert!(
        !out.unsupported
            .iter()
            .any(|d| d.contains("assignment_with_metadata")),
        "unrelated non-address-taken local must not get spurious nullable/unsupported leaf: {out:?}"
    );
}

/// Straight-line release of an unrelated non-address-taken local after a
/// `callback-registry-undecided` call: the unrelated local is spared (no
/// `UnknownAlias`), while the function strictly stays `Unknown` (never `Safe`)
/// because the `callback-registry-undecided` refusal stands.
#[test]
fn unrelated_local_released_after_registry_undecided_call_keeps_unknown() {
    if !clang_available() {
        return;
    }
    let out = run_subject(
        "void subject(struct list **missing_topic_ids) {\n\
           void *unrelated = c_alloc(8);\n\
           *missing_topic_ids = c_list_new(1, c_free);\n\
           c_free(unrelated);\n\
         }",
    );
    assert_eq!(out.status, AnalysisStatus::Unknown, "{out:?}");
    assert!(
        out.unsupported
            .iter()
            .any(|d| d.contains("callback-registry-undecided")),
        "expected callback-registry-undecided refusal: {out:?}"
    );
    assert!(
        !out.unknown_aliases.iter().any(|v| v == "unrelated"),
        "unrelated local must be spared: {out:?}"
    );
}

/// Fail-closed: a local whose address is taken anywhere in the function is NOT
/// in `frame_protected_locals`, so it MUST still be poisoned across the
/// refused `callback-registry-undecided` call.
#[test]
fn address_taken_local_is_still_poisoned_across_registry_undecided_call() {
    if !clang_available() {
        return;
    }
    let out = run_subject(
        "void *subject(struct list **missing_topic_ids, int flag) {\n\
           void *escaped = c_alloc(8);\n\
           if (flag) { opaque_take(&escaped); }\n\
           *missing_topic_ids = c_list_new(1, c_free);\n\
           return escaped;\n\
         }",
    );
    assert_eq!(out.status, AnalysisStatus::Unknown, "{out:?}");
    assert!(
        out.unsupported
            .iter()
            .any(|d| d.contains("callback-registry-undecided")),
        "expected callback-registry-undecided refusal: {out:?}"
    );
    assert!(
        out.unknown_aliases.iter().any(|v| v == "escaped"),
        "address-taken local must remain poisoned (UnknownAlias): {out:?}"
    );
}

/// Fail-closed: a local passed as an argument to the refused
/// `callback-registry-undecided` call MUST still be poisoned.
#[test]
fn argument_of_registry_undecided_call_is_still_poisoned() {
    if !clang_available() {
        return;
    }
    let out = run_subject(
        "void *subject(struct list **missing_topic_ids) {\n\
           void *ctx = c_alloc(8);\n\
           *missing_topic_ids = c_list_new_with_ctx(ctx, c_free);\n\
           return ctx;\n\
         }",
    );
    assert_eq!(out.status, AnalysisStatus::Unknown, "{out:?}");
    assert!(
        out.unsupported
            .iter()
            .any(|d| d.contains("callback-registry-undecided")),
        "expected callback-registry-undecided refusal: {out:?}"
    );
    assert!(
        out.unknown_aliases.iter().any(|v| v == "ctx"),
        "argument of refused call must remain poisoned (UnknownAlias): {out:?}"
    );
}

/// Fail-closed: a local that is the destination root of the refused
/// `callback-registry-undecided` call MUST still be poisoned.
#[test]
fn destination_root_of_registry_undecided_call_is_still_poisoned() {
    if !clang_available() {
        return;
    }
    let out = run_subject(
        "void *subject(void) {\n\
           struct list **slot = (struct list **)c_alloc(8);\n\
           *slot = c_list_new(1, c_free);\n\
           return (void *)slot;\n\
         }",
    );
    assert_eq!(out.status, AnalysisStatus::Unknown, "{out:?}");
    assert!(
        out.unsupported
            .iter()
            .any(|d| d.contains("callback-registry-undecided")),
        "expected callback-registry-undecided refusal: {out:?}"
    );
    assert!(
        out.unknown_aliases.iter().any(|v| v == "slot"),
        "destination root of refused call must remain poisoned (UnknownAlias): {out:?}"
    );
}

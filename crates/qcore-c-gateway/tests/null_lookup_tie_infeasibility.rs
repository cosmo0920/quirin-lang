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

//! Card NULL-LOOKUP-TIE-INFEASIBILITY: fail-closed boundary controls for
//! dereferencing a nullable lookup result under an unproved tie or flag
//! condition (stays non-`Safe`, never promoted to rule 15t `infeasible`)
//! versus a direct non-null guard on the returned pointer (certifies `Safe`).
//!
//! All C fixtures avoid LP64-only types (`long`, `unsigned long`, `typedef
//! enum`) so they read identically on Linux (LP64) and Windows (LLP64).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::NullFunctionRow;
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

/// Runs the null consumer, and reports each analysed function to the lock replay.
fn analyze_null_c11(
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
) -> Result<qcore_c_gateway::null_deref::NullUnitReport, String> {
    let report = qcore_c_gateway::null_deref::analyze_null_c11(unit, functions, resource, bounds)?;
    for row in &report.functions {
        verdict_lock::record_running_case(
            &format!(
                "// function: {}\n// contracts: {resource:?} {bounds:?}\n{}",
                row.function, unit.source
            ),
            row.verdict,
            row.checks
                .iter()
                .map(|check| check.outcome.to_string())
                .collect(),
        );
    }
    Ok(report)
}

const DECLARATIONS: &str = "\
struct entry { int val; struct entry *next; };
struct queue { struct entry *first; int cnt; };
static inline struct entry *q_first(const struct queue *q) { return q->first; }
struct entry *q_lookup(struct queue *q, int key);
";

const RESOURCE: &str = "module contract;
extern fn q_first(q: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_return_borrowed_from(q, nullable);
};
extern fn q_lookup(q: ptr<mut, u8>, key: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_borrowed(key);
    ensures normal resource_return_borrowed_from(q, nullable);
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "null_lookup_tie_infeasibility.qv".to_owned(),
        RESOURCE.to_owned(),
    )]))
    .expect("the fixture resource contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn subject(source: &str) -> NullFunctionRow {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    analyze_null_c11(
        &unit,
        &["subject".to_owned()],
        &resource(),
        &BoundsContracts::default(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
    .functions
    .remove(0)
}

fn statuses(row: &NullFunctionRow) -> Vec<(&str, Option<&str>)> {
    row.triage.iter().map(|t| (t.status, t.class)).collect()
}

fn single_reason(row: &NullFunctionRow) -> &str {
    assert_eq!(row.triage.len(), 1, "{row:#?}");
    &row.triage[0].reason
}

/// Negative control: dereferencing a nullable lookup result under an unproved
/// boolean flag (`if (has_entry)`) without `if (!p)` stays non-`Safe`.
#[test]
fn unproved_flag_guard_without_null_check_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q, int key, int has_entry) {\n\
         if (has_entry) {\n\
             struct entry *p = q_lookup(q, key);\n\
             return p->val;\n\
         }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unsafe", "{row:#?}");
    assert!(row.triage.iter().any(|t| t.status == "finding"), "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|c| c.outcome == "candidate" || c.outcome == "finding"),
        "{row:#?}"
    );
}

/// Negative control: dereferencing a nullable lookup result under a correlated
/// queue-count check (`if (q->cnt > 0)`) without `if (!p)` refuses the witness
/// under rule 39 and stays fail-closed `Unknown` (never `Safe`).
#[test]
fn correlated_count_guard_without_null_check_stays_unknown() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q, int key) {\n\
         if (q->cnt > 0) {\n\
             struct entry *p = q_lookup(q, key);\n\
             return p->val;\n\
         }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        single_reason(&row).contains("it reads the state of `q`: the path tested `q->cnt`"),
        "{row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.outcome == "candidate" || c.outcome == "finding"),
        "{row:#?}"
    );
}

/// Negative control (the card's exact boundary): when the path fixes the
/// body-tied place (`q->first`) non-null before calling `q_first(q)`, without
/// a direct `if (!p)` guard the tie refuses the witness under rule 39 and
/// never concludes rule 15t `infeasible`, so the candidate remains `Unknown`
/// (never falsely certified `Safe`).
#[test]
fn tied_place_non_null_guard_without_direct_check_stays_unknown() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q) {\n\
         if (q->first == 0) { return 0; }\n\
         else {\n\
             struct entry *p = q_first(q);\n\
             return p->val;\n\
         }\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let reason = single_reason(&row);
    assert!(reason.contains("rule 39"), "{reason}");
    assert!(
        reason.contains("its body returns `q->first`, which the path already fixed non-null"),
        "{reason}"
    );
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .any(|c| c.outcome == "candidate" || c.outcome == "finding"),
        "{row:#?}"
    );
}

/// Negative control: when the path fixes the tied place NULL (`q->first == 0`)
/// and dereferences `q_first(q)` without `if (!p)`, the miss is named and
/// stays `Unsafe` (non-`Safe`).
#[test]
fn tied_place_null_arm_without_direct_check_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q) {\n\
         if (q->first == 0) {\n\
             struct entry *p = q_first(q);\n\
             return p->val;\n\
         }\n\
         return 1;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(
        statuses(&row),
        vec![("finding", Some("null-on-normal-path"))],
        "{row:#?}"
    );
    assert_eq!(row.verdict, "Unsafe", "{row:#?}");
}

/// Positive control: a direct `if (!p) return 0;` guard on an untied nullable
/// lookup result certifies `Safe`.
#[test]
fn direct_null_guard_on_untied_lookup_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q, int key, int has_entry) {\n\
         if (has_entry) {\n\
             struct entry *p = q_lookup(q, key);\n\
             if (!p) { return 0; }\n\
             return p->val;\n\
         }\n\
         return 0;\n\
         }",
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(row.triage.is_empty(), "{row:#?}");
    assert!(row.checks.iter().all(|c| c.outcome == "proved"), "{row:#?}");
}

/// Positive control: a direct `if (!p) return 0;` guard on a tied nullable
/// lookup result certifies `Safe`.
#[test]
fn direct_null_guard_on_tied_lookup_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct queue *q) {\n\
         if (!q) { return 0; }\n\
         if (q->first == 0) { return 0; }\n\
         struct entry *p = q_first(q);\n\
         if (!p) { return 0; }\n\
         return p->val;\n\
         }",
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(row.triage.is_empty(), "{row:#?}");
    assert!(row.checks.iter().all(|c| c.outcome == "proved"), "{row:#?}");
}

/// Every case above, replayed and pinned by
/// `locks/null_lookup_tie_infeasibility.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_lookup_tie_infeasibility",
        "per-case",
        "null_lookup_tie_infeasibility",
        &verdict_lock::canonical_contracts_sha256(&[(
            "null_lookup_tie_infeasibility.qv",
            RESOURCE,
        )]),
        &[
            (
                "unproved_flag_guard_without_null_check_stays_non_safe",
                unproved_flag_guard_without_null_check_stays_non_safe as fn(),
            ),
            (
                "correlated_count_guard_without_null_check_stays_unknown",
                correlated_count_guard_without_null_check_stays_unknown as fn(),
            ),
            (
                "tied_place_non_null_guard_without_direct_check_stays_unknown",
                tied_place_non_null_guard_without_direct_check_stays_unknown as fn(),
            ),
            (
                "tied_place_null_arm_without_direct_check_stays_unsafe",
                tied_place_null_arm_without_direct_check_stays_unsafe as fn(),
            ),
            (
                "direct_null_guard_on_untied_lookup_certifies_safe",
                direct_null_guard_on_untied_lookup_certifies_safe as fn(),
            ),
            (
                "direct_null_guard_on_tied_lookup_certifies_safe",
                direct_null_guard_on_tied_lookup_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_lookup_tie_infeasibility.verdicts.lock"
    ));
}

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

//! Card NULL-LOOKUP-STATE-INVARIANTS: dereferencing a nullable lookup guarded
//! only by an unstated data-structure state invariant (such as `s->count > 0`,
//! `s->state == 1`, a copied local count, or local arena sizing) stays
//! fail-closed (`Unknown`, never `Safe`), while an explicit null check on the
//! lookup result (`if (!item) return 0;`) certifies `Safe`.
//!
//! Each control runs on a real Clang AST; fixture contracts are trusted test
//! assumptions.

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

// Use `__SIZE_TYPE__` at `usize` contract positions so the fixture reads the
// same on Windows LLP64 as on Linux LP64.
const DECLARATIONS: &str = "\
struct item { int val; struct item *next; };
struct store { struct item *head; unsigned int count; int state; };
struct arena { __SIZE_TYPE__ size; __SIZE_TYPE__ of; char *buf; int failed; };
struct item *find_item(struct store *s);
static inline struct item *first_item(const struct store *s) { return s->head; }
static void arena_init(struct arena *a, __SIZE_TYPE__ n) {
    a->size = n;
    a->of = 0;
    a->buf = 0;
    a->failed = 0;
}
static void *arena_alloc(struct arena *a, __SIZE_TYPE__ n) {
    void *p;
    if (a->failed) return 0;
    if (a->of + n > a->size) return 0;
    p = a->buf + a->of;
    a->of += n;
    return p;
}
";

const RESOURCE: &str = "module contract;
extern fn find_item(s: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_borrowed_from(s, nullable);
};
extern fn first_item(s: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_borrowed_from(s, nullable);
};
extern fn arena_alloc(a: ptr<mut, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_borrowed_from(a, nullable);
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "null_lookup_state_invariants.qv".to_owned(),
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

fn reason(row: &NullFunctionRow) -> &str {
    assert_eq!(row.triage.len(), 1, "{row:#?}");
    &row.triage[0].reason
}

/// Negative fail-closed control: dereferencing a nullable lookup guarded only
/// by `s->count > 0` relies on an unstated count/non-empty invariant and must
/// stay non-`Safe` (`Unknown`, refused under rule 39).
#[test]
fn count_guard_unstated_invariant_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         if (!s) return 0;\n\
         if (s->count > 0) { return find_item(s)->val; }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks.iter().any(|c| c.outcome == "candidate"),
        "{row:#?}"
    );
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let r = reason(&row);
    assert!(r.contains("rule 39") && r.contains("s->count"), "{r}");
}

/// Negative fail-closed control: dereferencing a nullable lookup guarded only
/// by a state flag `s->state == 1` relies on an unstated state invariant and
/// must stay non-`Safe` (`Unknown`, refused under rule 39).
#[test]
fn state_flag_guard_unstated_invariant_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         if (!s) return 0;\n\
         if (s->state == 1) { return find_item(s)->val; }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks.iter().any(|c| c.outcome == "candidate"),
        "{row:#?}"
    );
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let r = reason(&row);
    assert!(r.contains("rule 39") && r.contains("s->state"), "{r}");
}

/// Negative fail-closed control: copying `s->count` into a local unsigned
/// counter before testing `cnt > 0` still relies on an unstated invariant and
/// must stay non-`Safe` (`Unknown`, refused under rule 39).
#[test]
fn copied_local_count_guard_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         unsigned int cnt;\n\
         if (!s) return 0;\n\
         cnt = s->count;\n\
         if (cnt > 0) { return find_item(s)->val; }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks.iter().any(|c| c.outcome == "candidate"),
        "{row:#?}"
    );
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let r = reason(&row);
    assert!(r.contains("rule 39"), "{r}");
}

/// Negative fail-closed control: an in-unit one-read accessor (`return s->head;`,
/// the shape of `rd_kafka_msgq_first`) guarded only by `s->count > 0` must stay
/// non-`Safe` (`Unknown`, refused under rule 39).
#[test]
fn tied_accessor_under_count_guard_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         if (!s) return 0;\n\
         if (s->count > 0) { return first_item(s)->val; }\n\
         return 0;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks.iter().any(|c| c.outcome == "candidate"),
        "{row:#?}"
    );
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let r = reason(&row);
    assert!(r.contains("rule 39"), "{r}");
}

/// Negative fail-closed control: a local arena initialised and sized on the
/// path (`rd_tmpabuf_alloc0` shape) without a checked arena invariant stays
/// non-`Safe` (`Unknown`, refused under rule 39).
#[test]
fn local_arena_unstated_sizing_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(void) {\n\
         struct arena a;\n\
         struct item *it;\n\
         arena_init(&a, sizeof(struct item));\n\
         it = arena_alloc(&a, sizeof *it);\n\
         return it->val;\n\
         }",
    );
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert!(
        row.checks.iter().any(|c| c.outcome == "candidate"),
        "{row:#?}"
    );
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    let r = reason(&row);
    assert!(r.contains("rule 39"), "{r}");
}

/// Positive control: an explicit null check on the lookup result
/// (`if (!item) return 0;`) before `item->val` certifies `Safe`.
#[test]
fn explicit_null_check_before_deref_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         struct item *item = find_item(s);\n\
         if (!item) return 0;\n\
         return item->val;\n\
         }",
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(row.triage.is_empty(), "{row:#?}");
    assert!(row.checks.iter().all(|c| c.outcome == "proved"), "{row:#?}");
}

/// Positive control: an explicit null check on the lookup result inside a
/// state-guarded block also certifies `Safe`.
#[test]
fn explicit_null_check_under_state_guard_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(
        "int subject(struct store *s) {\n\
         if (!s) return 0;\n\
         if (s->count > 0) {\n\
             struct item *item = find_item(s);\n\
             if (!item) return 0;\n\
             return item->val;\n\
         }\n\
         return 0;\n\
         }",
    );
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(row.triage.is_empty(), "{row:#?}");
    assert!(row.checks.iter().all(|c| c.outcome == "proved"), "{row:#?}");
}

/// Every case above, replayed and pinned by
/// `locks/null_lookup_state_invariants.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_lookup_state_invariants",
        "per-case",
        "null_lookup_state_invariants",
        &verdict_lock::canonical_contracts_sha256(&[("null_lookup_state_invariants.qv", RESOURCE)]),
        &[
            (
                "count_guard_unstated_invariant_stays_non_safe",
                count_guard_unstated_invariant_stays_non_safe as fn(),
            ),
            (
                "state_flag_guard_unstated_invariant_stays_non_safe",
                state_flag_guard_unstated_invariant_stays_non_safe as fn(),
            ),
            (
                "copied_local_count_guard_stays_non_safe",
                copied_local_count_guard_stays_non_safe as fn(),
            ),
            (
                "tied_accessor_under_count_guard_stays_non_safe",
                tied_accessor_under_count_guard_stays_non_safe as fn(),
            ),
            (
                "local_arena_unstated_sizing_stays_non_safe",
                local_arena_unstated_sizing_stays_non_safe as fn(),
            ),
            (
                "explicit_null_check_before_deref_certifies_safe",
                explicit_null_check_before_deref_certifies_safe as fn(),
            ),
            (
                "explicit_null_check_under_state_guard_certifies_safe",
                explicit_null_check_under_state_guard_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_lookup_state_invariants.verdicts.lock"
    ));
}

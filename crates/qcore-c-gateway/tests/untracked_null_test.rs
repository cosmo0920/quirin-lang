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

//! Card CG10-BOUND-ROOT-NULLABLE-OR-TRACKED (gateway rule 77a): the null test
//! of an automatic pointer local whose binding has no target is decided where
//! no path reaching it was refused or tracks custody, so the accesses the test
//! dominates are read as non-null. Each control names what it breaks: the
//! access is then read only under rule 14n's recorded `null-deref` premise
//! (never as proved non-null) or refused.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p); void q_transfer(void *p);
void q_observe(void *p); void q_mutate(void *p); void q_consume(void *p);
void q_store(void *owner, void *item); void q_make(void **d);
void *bu_get(void *p); void *bu_interior(void *p); int bu_name(const char *p);
void bu_opaque(void *p);
struct S { int a; struct I { void *p; int x; } in; int arr[4]; char *name; struct S *next; };
";

fn contracts() -> ResourceContracts {
    let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    load_resource_contract_sources(&BTreeMap::from([
        file("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
        file(
            "q_rich_modes.qcore",
            include_str!("fixtures/contracts/q_rich_modes.qv"),
        ),
        file(
            "q_container_store.qcore",
            include_str!("fixtures/contracts/q_container_store.qv"),
        ),
        file(
            "bound_untracked.qcore",
            include_str!("fixtures/contracts/bound_untracked.qv"),
        ),
    ]))
    .expect("the fixture contracts load")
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

#[derive(Debug)]
struct Run {
    premises: Vec<String>,
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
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
    Run {
        premises: result
            .null_premises
            .iter()
            .map(|premise| premise.variable.clone())
            .collect(),
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

/// The verdict and the names read under rule 14n's null premise.
fn decide(body: &str) -> (AnalysisStatus, Vec<String>, BTreeSet<String>) {
    let run = run(body);
    let aliases = run
        .diagnostics
        .iter()
        .filter_map(|kind| match kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => Some(variable.clone()),
            _ => None,
        })
        .collect();
    (run.status, run.premises, aliases)
}

/// Safe, and no null premise is needed at any access.
fn admitted(body: &str) {
    let (status, premises, _) = decide(body);
    assert_eq!(status, AnalysisStatus::Safe, "{body}");
    assert!(premises.is_empty(), "{body}: {premises:?}");
}

/// Safe only with the access to `r` listed as an assumed non-null read.
fn assumed(body: &str) {
    let (status, premises, _) = decide(body);
    assert_eq!(status, AnalysisStatus::Safe, "{body}");
    assert_eq!(premises, ["r"], "{body}");
}

fn refused(body: &str, alias: &str) {
    let (status, _, aliases) = decide(body);
    assert_eq!(status, AnalysisStatus::Unknown, "{body}");
    assert!(aliases.contains(alias), "{body}: {aliases:?}");
}

/// `q_observe(o)` keeps `o` from being a rule-77 root, so each body was
/// `Unknown` on `r` at the null test before this rule.
#[test]
fn a_dominating_null_test_reads_the_alias_non_null() {
    if !clang_available() {
        return;
    }
    for body in [
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r->a; }",
        "int subject(struct S *o) { int x = 0; struct S *r = o->next; q_observe(o); if (r != 0) x = r->a; return x; }",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (r && k) return r->a; return 0; }",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; r->a = 1; return 0; }",
        // A pointer read out of a contracted borrowed or derived result.
        "int subject(struct S *o) { struct S *t = bu_get(o); struct S *r; if (!t) return 0; r = t->next; if (!r) return 0; return r->a; }",
        "int subject(struct S *o) { struct S *t = bu_interior(o); struct S *r; if (!t) return 0; r = t->next; if (!r) return 0; return r->a; }",
        // Rule 14b's interior alias.
        "int subject(struct S *o) { struct I *r = &o->in; if (!r) return 0; return r->x; }",
        // The loop condition is itself the dominating test of each round.
        "int subject(struct S *o) { struct S *r; q_observe(o); r = o->next; while (r) { if (r->a) return 1; r = r->next; } return 0; }",
        // Rebinding the source moves nothing the alias already holds.
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; o = o->next; return r->a; }",
        // An object acquired after the test is distinct from the alias.
        "int subject(struct S *o) { struct S *r = o->next; struct S *t; int x; q_observe(o); if (!r) return 0; t = q_alloc(); x = r->a; q_free(t); return x; }",
    ] {
        admitted(body);
    }
}

/// Where the test does not dominate the access the alias is possibly null
/// again: the read stands only on the named premise.
#[test]
fn an_undominated_access_is_never_read_as_proved_non_null() {
    if !clang_available() {
        return;
    }
    for body in [
        // One arm tests, the other does not.
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (k) { if (!r) return 0; } return r->a; }",
        // A goto around the test.
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (k) goto use; if (!r) return 0; use: return r->a; }",
        // The alias rebound between the test and the access.
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; r = r->next; return r->a; }",
        // The alias rebound on the back edge of a loop the test precedes.
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (!r) return 0; while (k--) { if (r->a) return 1; r = r->next; } return 0; }",
    ] {
        assumed(body);
    }
    // `||`: the access is reached on the null edge too, a known null there.
    refused(
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (r || k) return r->a; return 0; }",
        "r",
    );
    // An early return on the wrong edge leaves only the null path.
    refused(
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (r) return 0; return r->a; }",
        "r",
    );
}

/// A call between the test and the access that may release or rewrite the
/// owner refuses there.
#[test]
fn a_custody_call_between_test_and_access_refuses() {
    if !clang_available() {
        return;
    }
    for call in ["q_free(o);", "q_consume(o);", "q_mutate(o);"] {
        refused(
            &format!(
                "int subject(struct S *o) {{ struct S *r = o->next; q_observe(o); if (!r) return 0; {call} return r->a; }}"
            ),
            "o",
        );
    }
    let (status, _, _) = decide(
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; bu_opaque(o); return r->a; }",
    );
    assert_eq!(status, AnalysisStatus::Unknown);
    // Before the test the refused path keeps the test itself refused.
    for call in ["q_free(o);", "bu_opaque(o);"] {
        refused(
            &format!(
                "int subject(struct S *o) {{ struct S *r = o->next; {call} if (!r) return 0; return r->a; }}"
            ),
            "r",
        );
    }
}

/// The names and bindings the premise refuses: rule 10b's arm stands.
#[test]
fn an_ineligible_or_possibly_tracked_alias_keeps_its_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        // Address taken; static storage.
        "int subject(struct S *o) { struct S *r = o->next; struct S **s = &r; q_observe(o); if (!r) return 0; return r->a; }",
        "int subject(struct S *o) { static struct S *r; q_observe(o); r = o->next; if (!r) return 0; return r->a; }",
        // Shadowed.
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; { struct S *r = o->next; if (r) return 1; } return r->a; }",
        // A read through a tracked owner, and any custody tracked beside it.
        "int subject(void) { struct S *t = q_alloc(); struct S *r; int x = 0; r = t->next; if (r) x = r->a; q_free(t); return x; }",
        "int subject(struct S *o) { struct S *t = q_alloc(); struct S *r = o->next; int x = 0; if (r) x = r->a; q_free(t); q_observe(o); return x; }",
        // A linked child, released before the test.
        "int subject(void) { struct S *t = q_alloc(); struct S *c = q_alloc(); struct S *r; int x; t->next = c; r = t->next; q_free(c); if (!r) return 0; x = r->a; q_free(t); return x; }",
        // Every custody use of the alias itself.
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_free(r); return 1; }",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_consume(r); return 1; }",
        "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r; }",
    ] {
        refused(body, "r");
    }
}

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

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p); void q_transfer(void *p);
void q_observe(void *p); void q_mutate(void *p); void q_consume(void *p);
void q_store(void *owner, void *item); void q_make(void **d);
void *bu_get(void *p); void *bu_interior(void *p); int bu_name(const char *p);
void bu_opaque(void *p);
struct S { int a; struct I { void *p; int x; } in; int arr[4]; char *name; struct S *next; };
";

const MODULES: [(&str, &str); 4] = [
    ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
    (
        "q_rich_modes.qcore",
        include_str!("fixtures/contracts/q_rich_modes.qv"),
    ),
    (
        "q_container_store.qcore",
        include_str!("fixtures/contracts/q_container_store.qv"),
    ),
    (
        "bound_untracked.qcore",
        include_str!("fixtures/contracts/bound_untracked.qv"),
    ),
];

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from(
        MODULES.map(|(name, text)| (name.to_owned(), text.to_owned())),
    ))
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

fn full(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn run(source: &str) -> Run {
    let text = full(source);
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

/// `(id, body)`: Safe with no null premise. `q_observe(o)` keeps `o` from being
/// a rule-77 root, so each body was `Unknown` on `r` at the null test before
/// this rule.
const ADMITTED: &[(&str, &str)] = &[
    (
        "early-return",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r->a; }",
    ),
    (
        "guarded-arm",
        "int subject(struct S *o) { int x = 0; struct S *r = o->next; q_observe(o); if (r != 0) x = r->a; return x; }",
    ),
    (
        "conjunction",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (r && k) return r->a; return 0; }",
    ),
    (
        "scalar-store",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; r->a = 1; return 0; }",
    ),
    // A pointer read out of a contracted borrowed or derived result.
    (
        "load-from-a-borrowed-result",
        "int subject(struct S *o) { struct S *t = bu_get(o); struct S *r; if (!t) return 0; r = t->next; if (!r) return 0; return r->a; }",
    ),
    (
        "load-from-a-derived-result",
        "int subject(struct S *o) { struct S *t = bu_interior(o); struct S *r; if (!t) return 0; r = t->next; if (!r) return 0; return r->a; }",
    ),
    // Rule 14b's interior alias.
    (
        "interior-alias",
        "int subject(struct S *o) { struct I *r = &o->in; if (!r) return 0; return r->x; }",
    ),
    // The loop condition is itself the dominating test of each round.
    (
        "loop-condition",
        "int subject(struct S *o) { struct S *r; q_observe(o); r = o->next; while (r) { if (r->a) return 1; r = r->next; } return 0; }",
    ),
    // Rebinding the source moves nothing the alias already holds.
    (
        "source-rebound-after",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; o = o->next; return r->a; }",
    ),
    // An object acquired after the test is distinct from the alias.
    (
        "acquired-after",
        "int subject(struct S *o) { struct S *r = o->next; struct S *t; int x; q_observe(o); if (!r) return 0; t = q_alloc(); x = r->a; q_free(t); return x; }",
    ),
    // Card CG10-UNTRACKED-ALIAS-RETURN: returning a null-tested untracked
    // alias under rule 77a's conditions (nothing tracked, nothing refused,
    // no owned-return custody contract) escapes nothing.
    (
        "return-of-the-alias",
        "struct S * subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r; }",
    ),
];

/// `(id, body)`: the test does not dominate the access, so the alias is
/// possibly null again and the read is listed as an assumed one.
const ASSUMED: &[(&str, &str)] = &[
    // One arm tests, the other does not.
    (
        "one-arm-tests",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (k) { if (!r) return 0; } return r->a; }",
    ),
    // A goto around the test.
    (
        "goto-around",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (k) goto use; if (!r) return 0; use: return r->a; }",
    ),
    // The alias rebound between the test and the access.
    (
        "rebound-between",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; r = r->next; return r->a; }",
    ),
    // The alias rebound on the back edge of a loop the test precedes.
    (
        "back-edge",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (!r) return 0; while (k--) { if (r->a) return 1; r = r->next; } return 0; }",
    ),
];

/// `(id, unresolved name, body)`: refused.
const REFUSED: &[(&str, &str, &str)] = &[
    // `||` reaches the access on the null edge too, a known null there.
    (
        "disjunction",
        "r",
        "int subject(struct S *o, int k) { struct S *r = o->next; q_observe(o); if (r || k) return r->a; return 0; }",
    ),
    // The early return leaves only the null path.
    (
        "wrong-edge",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (r) return 0; return r->a; }",
    ),
    // A call that may release or rewrite the owner, between test and access.
    (
        "free-owner-between",
        "o",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_free(o); return r->a; }",
    ),
    (
        "consume-owner-between",
        "o",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_consume(o); return r->a; }",
    ),
    (
        "mutate-owner-between",
        "o",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_mutate(o); return r->a; }",
    ),
    // A refused path keeps the test refused.
    (
        "free-owner-before",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_free(o); if (!r) return 0; return r->a; }",
    ),
    (
        "opaque-before",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; bu_opaque(o); if (!r) return 0; return r->a; }",
    ),
    // Address taken, before the test or after it: a callee may rebind it.
    (
        "address-taken-before",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(&r); if (!r) return 0; return r->a; }",
    ),
    (
        "address-taken-after",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_observe(&r); return r->a; }",
    ),
    // Static storage; a formal; a shadowed name.
    (
        "static-local",
        "r",
        "int subject(struct S *o) { static struct S *r; q_observe(o); r = o->next; if (!r) return 0; return r->a; }",
    ),
    (
        "formal",
        "r",
        "int subject(struct S *o, struct S *r) { q_observe(o); r = o->next; if (!r) return 0; return r->a; }",
    ),
    (
        "shadowed",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; { struct S *r = o->next; if (r) return 1; } return r->a; }",
    ),
    // A read through a tracked owner, and any custody tracked beside it.
    (
        "load-through-a-tracked-owner",
        "r",
        "int subject(void) { struct S *t = q_alloc(); struct S *r; int x = 0; r = t->next; if (r) x = r->a; q_free(t); return x; }",
    ),
    (
        "custody-tracked-beside",
        "r",
        "int subject(struct S *o) { struct S *t = q_alloc(); struct S *r = o->next; int x = 0; if (r) x = r->a; q_free(t); q_observe(o); return x; }",
    ),
    // A linked child, released before the test.
    (
        "linked-child-released",
        "r",
        "int subject(void) { struct S *t = q_alloc(); struct S *c = q_alloc(); struct S *r; int x; t->next = c; r = t->next; q_free(c); if (!r) return 0; x = r->a; q_free(t); return x; }",
    ),
    // Every custody use of the alias itself.
    (
        "release-of-the-alias",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_free(r); return 1; }",
    ),
    (
        "consume-of-the-alias",
        "r",
        "int subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; q_consume(r); return 1; }",
    ),
];

#[test]
fn a_dominating_null_test_reads_the_alias_non_null() {
    if !clang_available() {
        return;
    }
    for (id, body) in ADMITTED {
        let run = run(body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{id}: {run:?}");
        assert!(run.premises.is_empty(), "{id}: {run:?}");
    }
}

#[test]
fn an_undominated_access_is_never_read_as_proved_non_null() {
    if !clang_available() {
        return;
    }
    for (id, body) in ASSUMED {
        let run = run(body);
        assert_eq!(run.status, AnalysisStatus::Safe, "{id}: {run:?}");
        assert_eq!(run.premises, ["r"], "{id}: {run:?}");
    }
}

#[test]
fn an_ineligible_refused_or_possibly_tracked_alias_keeps_its_refusal() {
    if !clang_available() {
        return;
    }
    for (id, name, body) in REFUSED {
        let run = run(body);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{id}: {run:?}");
        assert!(
            run.diagnostics.iter().any(|kind| matches!(
                kind,
                LegacyDiagnosticKind::UnknownAlias { variable } if variable == name
            )),
            "{id}: {run:?}"
        );
    }
}

/// Every row's verdict, pinned by `locks/untracked_null_test.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&MODULES);
    let mut session = verdict_lock::VerdictLockSession::new("untracked_null_test");
    let refused = REFUSED.iter().map(|(id, _, body)| (id, body));
    for (id, body) in ADMITTED
        .iter()
        .chain(ASSUMED)
        .map(|(id, body)| (id, body))
        .chain(refused)
    {
        let run = run(body);
        session.record(
            *id,
            "subject",
            "q_base+q_rich_modes+q_container_store+bound_untracked",
            &contracts_sha,
            &full(body),
            format!("{:?}", run.status),
            run.diagnostics
                .iter()
                .map(|kind| format!("{kind:?}"))
                .collect(),
        );
    }
    session.verify_or_emit(include_str!("locks/untracked_null_test.verdicts.lock"));
}

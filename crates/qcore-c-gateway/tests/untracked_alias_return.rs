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

//! Card CG10-UNTRACKED-ALIAS-RETURN: returning an eligible automatic pointer
//! local whose binding has no target escapes nothing under rule 77a's
//! conditions (no rooted place, no path refused, nothing tracked) when the
//! function does not have an owned-return custody contract.
//!
//! Controls:
//! 1. A value read out of a tracked owner (or with custody tracked beside)
//!    must stay refused.
//! 2. A contract or caller taking the result as owned must stay refused.
//! 3. Rule 77a's other boundary conditions (refused path, address-taken,
//!    static local, formal, shadowed local) must stay refused.
//! 4. A value that is no load (an interior address, pointer arithmetic, a
//!    load rooted at a static or thread-local object) must stay refused.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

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

fn contracts_with(extra: Option<(&str, &str)>) -> ResourceContracts {
    let mut map: BTreeMap<String, String> = MODULES
        .into_iter()
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
        .collect();
    if let Some((name, text)) = extra {
        map.insert(name.to_owned(), text.to_owned());
    }
    load_resource_contract_sources(&map).expect("the fixture contracts load")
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

fn run_entry(source: &str, entry: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        contracts,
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
        .and_then(|summary| summary.functions.get(entry))
        .unwrap_or_else(|| panic!("`{entry}` projected: {outcome:?}"));
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{text}"),
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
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

const ADMITTED: &[(&str, &str)] = &[
    (
        "return-after-null-test",
        "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r; }",
    ),
    (
        "context-get-head-shape",
        "struct S *subject(struct S *o) { struct S *cur = o->next; q_observe(o); while (cur) { if (cur->a) return cur; cur = cur->next; } return 0; }",
    ),
    (
        "return-without-null-test",
        "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(o); return r; }",
    ),
    (
        "return-load-from-borrowed-result",
        "struct S *subject(struct S *o) { struct S *t = bu_get(o); struct S *r; if (!t) return 0; r = t->next; if (!r) return 0; return r; }",
    ),
];

/// Control (4): a value that is no load, though nothing is tracked. The first
/// three are what rules 5j, 77 and 54 refuse; must stay refused.
const NOT_LOADED: &[(&str, &str, &str)] = &[
    (
        "return-interior-alias",
        "r",
        "struct I *subject(struct S *o) { struct I *r = &o->in; if (!r) return 0; return r; }",
    ),
    (
        "return-element-address",
        "r",
        "struct S *subject(struct S *o) { struct S *r = &o->next[0]; return r; }",
    ),
    (
        "return-arithmetic-cursor",
        "r",
        "struct S *subject(struct S *o) { struct S *r = o->next; while (r) { if (r->a) return r; r = r->next + 0; } return 0; }",
    ),
    (
        "return-thread-local-member",
        "r",
        "__thread struct S t_rec; struct S *subject(void) { struct S *r; r = t_rec.next; return r; }",
    ),
    (
        "return-static-member",
        "r",
        "static struct S g_rec; struct S *subject(void) { struct S *r; r = g_rec.next; return r; }",
    ),
    (
        "return-one-arm-interior",
        "r",
        "struct S *subject(struct S *o, int c) { struct S *r = o->next; if (c) r = &o->next[1]; return r; }",
    ),
    (
        "return-copy-of-interior",
        "r",
        "struct S *subject(struct S *o) { struct S *t = &o->next[1]; struct S *r = t; return r; }",
    ),
];

/// Control (1) & rule 77a boundary controls: must stay refused.
const REFUSED: &[(&str, &str, &str)] = &[
    // Control (1): value read out of a tracked owner.
    (
        "return-from-tracked-owner",
        "r",
        "struct S *subject(void) { struct S *t = q_alloc(); struct S *r = t->next; if (!r) { q_free(t); return 0; } q_free(t); return r; }",
    ),
    // Control (1): custody tracked beside the returned alias.
    (
        "return-with-custody-tracked-beside",
        "r",
        "struct S *subject(struct S *o) { struct S *t = q_alloc(); struct S *r = o->next; q_observe(o); q_free(t); if (!r) return 0; return r; }",
    ),
    // Control (1): linked child released before return.
    (
        "return-linked-child-released",
        "r",
        "struct S *subject(void) { struct S *t = q_alloc(); struct S *c = q_alloc(); struct S *r; t->next = c; r = t->next; q_free(c); q_free(t); if (!r) return 0; return r; }",
    ),
    // Refused path reaching the return.
    (
        "return-after-refused-path",
        "r",
        "struct S *subject(struct S *o) { struct S *r = o->next; bu_opaque(o); if (!r) return 0; return r; }",
    ),
    // Address-taken local.
    (
        "return-address-taken",
        "r",
        "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(&r); if (!r) return 0; return r; }",
    ),
    // Static local.
    (
        "return-static-local",
        "r",
        "struct S *subject(struct S *o) { static struct S *r; q_observe(o); r = o->next; if (!r) return 0; return r; }",
    ),
    // Shadowed local.
    (
        "return-shadowed",
        "r",
        "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; { struct S *r = o->next; if (r) return r; } return r; }",
    ),
];

#[test]
fn returning_an_untracked_alias_is_admitted_under_rule_77a_conditions() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with(None);
    for (id, body) in ADMITTED {
        let run = run_entry(body, "subject", &contracts);
        assert_eq!(run.status, AnalysisStatus::Safe, "{id}: {run:?}");
        assert!(run.premises.is_empty(), "{id}: {run:?}");
    }
}

#[test]
fn tracked_owner_and_rule_77a_boundary_controls_stay_refused() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with(None);
    for (id, name, body) in REFUSED.iter().chain(NOT_LOADED) {
        let run = run_entry(body, "subject", &contracts);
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

/// Control (2a): when `subject` has a declared owned-return custody contract
/// (nullable or non-nullable), returning an untracked alias stays refused.
#[test]
fn owned_return_custody_contract_refuses_untracked_alias_return() {
    if !clang_available() {
        return;
    }
    let body = "struct S *subject(struct S *o) { struct S *r = o->next; q_observe(o); if (!r) return 0; return r; }";
    for (label, nullability) in [("nullable", "nullable"), ("nonnull", "nonnull")] {
        let contract_src = format!(
            "module contract;\n\
             extern fn subject(o: ptr<mut, u8>) -> ptr<mut, u8>\n\
             contract {{\n\
                 requires resource_contract_v1;\n\
                 ensures normal resource_borrowed(o);\n\
                 ensures normal resource_return_owned({nullability});\n\
             }};\n"
        );
        let contracts = contracts_with(Some(("subject_owned.qcore", &contract_src)));
        let run = run_entry(body, "subject", &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "owned-return ({label}): {run:?}"
        );
        assert!(
            run.diagnostics.iter().any(|kind| matches!(
                kind,
                LegacyDiagnosticKind::UnknownAlias { variable } if variable == "r"
            )),
            "owned-return ({label}): {run:?}"
        );
    }
}

/// Control (2b): a caller taking the result of an uncontracted helper that
/// returns an untracked alias as owned (by freeing it) stays refused — W4
/// does not synthesize an owned-return summary for the helper.
#[test]
fn caller_taking_untracked_alias_result_as_owned_stays_refused() {
    if !clang_available() {
        return;
    }
    let unit = "\
struct S *helper(struct S *o) {
    struct S *r = o->next;
    q_observe(o);
    if (!r) return 0;
    return r;
}
void caller(struct S *o) {
    struct S *p = helper(o);
    if (p) q_free(p);
}
";
    let contracts = contracts_with(None);
    let helper_run = run_entry(unit, "helper", &contracts);
    assert_eq!(helper_run.status, AnalysisStatus::Safe, "{helper_run:?}");

    let caller_run = run_entry(unit, "caller", &contracts);
    assert_eq!(caller_run.status, AnalysisStatus::Unknown, "{caller_run:?}");
}

/// Every case above, replayed and pinned by `locks/untracked_alias_return.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "untracked_alias_return",
        "subject",
        "q_base+q_rich_modes+q_container_store+bound_untracked",
        &verdict_lock::canonical_contracts_sha256(&MODULES),
        &[
            (
                "returning_an_untracked_alias_is_admitted_under_rule_77a_conditions",
                returning_an_untracked_alias_is_admitted_under_rule_77a_conditions as fn(),
            ),
            (
                "tracked_owner_and_rule_77a_boundary_controls_stay_refused",
                tracked_owner_and_rule_77a_boundary_controls_stay_refused as fn(),
            ),
            (
                "owned_return_custody_contract_refuses_untracked_alias_return",
                owned_return_custody_contract_refuses_untracked_alias_return as fn(),
            ),
            (
                "caller_taking_untracked_alias_result_as_owned_stays_refused",
                caller_taking_untracked_alias_result_as_owned_stays_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/untracked_alias_return.verdicts.lock"));
}

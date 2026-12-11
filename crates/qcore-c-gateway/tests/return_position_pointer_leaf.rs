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

//! Card C-GATEWAY-RETURN-POSITION: the pointer-valued F4 chain leaf in a
//! `return` expression, end to end through the real gateway.
//!
//! Card REACH-GATE admitted a pointer-valued access-chain leaf only where the
//! position discards the value into a control-flow decision
//! (`ExpressionRole::Decides`), refusing it in a `return` on the ground that
//! `legacy_c`'s `EscapeIfOwned` models only a *canonical place*. This card
//! supplies that argument's missing answer rather than loosening it: the F4
//! base premise is `!FunctionTypes::may_bind(base)`, and every tracked `->`
//! place the projection holds is rooted at a body-acquired name, which
//! `may_bind` reports bound by construction. So no place along an admitted
//! chain is a place the projection binds, the pointer it produces is not a
//! tracked identity of this body, and the exit has nothing to escape.
//!
//! # What this file is evidence for, and what it is not
//!
//! The admission is answered with `returned_place: None`, so the node is a
//! `NoOp`. Two directions therefore need held-out evidence and both are driven
//! here:
//!
//! * the **admitting** direction — the refusal is withdrawn for exactly the
//!   shapes the premises cover, and for no other;
//! * the **discharging** direction — an admitted return escapes *nothing*, so a
//!   live obligation at that exit is reported rather than laundered through the
//!   returned chain. That is the arm invariant 1 constrains, and it is pinned
//!   on bodies that carry an obligation the widening could have discharged.
//!
//! Every refusal below is additionally shown **non-vacuous**: the same
//! expression is measured in a condition position, where it is admitted. A
//! refusal that held for an unrelated reason would refuse there too, so the
//! pairing is what makes each row evidence about *this* rule rather than about
//! the fixture.
//!
//! Nothing here promotes a corpus verdict. `Safe` in this family is `Safe` for
//! a synthetic declared custody projection under the premises this file names.
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// The same record family card REACH-GATE uses, so the two files' admissions
/// and refusals are comparable shape for shape.
const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); void q_transfer(void *); \
struct z_leaf { int size; void *opaque; }; \
struct z_node { int flag; struct z_leaf *leaf; struct z_node *next; }; \
struct z_view { int kind; struct z_node *head; struct z_node *tail; \
                struct z_node *ring[2]; int *count; }; \
typedef struct z_opaque { int id; } z_opaque_t; \
typedef struct z_getter z_getter_t; \
struct z_getter { z_opaque_t *value; }; \
void z_hold(struct z_node *n); \
int z_unknown(int n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[
            (
                "q_base.qcore".to_owned(),
                include_str!("fixtures/contracts/q_base.qv").to_owned(),
            ),
            (
                "z_reach.qcore".to_owned(),
                include_str!("fixtures/contracts/z_reach.qv").to_owned(),
            ),
        ]
        .into_iter()
        .collect(),
    )
    .unwrap()
}

struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe certificate must recheck independently");
            certificate.summary.clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.expect("these fixtures always project partially")
        }
    };
    let function = summary
        .functions
        .get("subject")
        .expect("the entry is projected");
    Run {
        status: function.status,
        diagnostics: function
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent return-position test: {reason}");
            false
        }
    }
}

// Inline verdict assertions retired after side-by-side parity (card TA-5;
// docs/reports/test-arch-pilot-parity/README.md). Every case's verdict,
// complete diagnostic vector, source digest and contract digest is pinned
// exclusively by `locks/return_position_pointer_leaf.verdicts.lock`.

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
        (
            "z_reach.qcore",
            include_str!("fixtures/contracts/z_reach.qv"),
        ),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("return_position_pointer_leaf");

    let cases: &[(&str, &str)] = &[
        (
            "pointer_leaf_depth_1",
            "struct z_node *subject(struct z_view *view) { return view->head; }",
        ),
        (
            "pointer_leaf_depth_2",
            "struct z_node *subject(struct z_view *view) { return view->head->next; }",
        ),
        (
            "pointer_leaf_depth_3",
            "struct z_node *subject(struct z_view *view) { return view->head->next->next; }",
        ),
        (
            "admitted_return_reports_live_obligation",
            "struct z_node *subject(struct z_view *view) { void *p; p = q_alloc(); \
             return view->head->next; }",
        ),
        (
            "admitted_return_discharged_obligation_safe",
            "struct z_node *subject(struct z_view *view) { void *p; p = q_alloc(); \
             q_free(p); return view->head->next; }",
        ),
        (
            "bound_base_written_return",
            "struct z_node *subject(int c, struct z_view *view, struct z_view *other) { \
             if (c) { view = other; } return view->head->next; }",
        ),
        (
            "bound_base_condition_control",
            "void subject(struct z_view *view) { void *p; p = q_alloc(); \
             if (view->head->next) { q_free(p); return; } q_free(p); }",
        ),
        (
            "bound_base_addressed_return",
            "struct z_node *subject(struct z_view *view) { \
             struct z_view **alias; alias = &view; return view->head->next; }",
        ),
        (
            "bound_base_call_arg_return",
            "struct z_node *subject(struct z_view *view) { \
             z_hold(view->head); return view->head->next->next; }",
        ),
        (
            "bound_base_3hop_condition_control",
            "void subject(struct z_view *view) { void *p; p = q_alloc(); \
             if (view->head->next->next) { q_free(p); return; } q_free(p); }",
        ),
        (
            "acquired_base_return_refused",
            "struct z_node *subject(void) { struct z_view *view; \
             view = q_alloc(); return view->head->next; }",
        ),
        (
            "released_base_return_refused",
            "struct z_node *subject(void) { struct z_node *n; n = q_alloc(); \
             if (!n) { return n; } q_free(n); return n->next; }",
        ),
        (
            "untracked_opaque_getter_safe",
            "z_opaque_t *subject(const z_getter_t *getter) { return getter->value; }",
        ),
        (
            "protected_opaque_getter_refused",
            "z_opaque_t *subject(z_getter_t *getter) { q_free(getter); return getter->value; }",
        ),
        (
            "bound_opaque_getter_refused",
            "z_opaque_t *subject(void) { z_getter_t *getter; getter = q_alloc(); return getter->value; }",
        ),
        (
            "conditional_opaque_pointer_result_safe",
            "z_opaque_t *subject(const z_getter_t *getter, int flag) { \
             return flag ? getter->value : (z_opaque_t *)0; }",
        ),
        (
            "adversarial_address_of_return_refused",
            "struct z_node **subject(struct z_view *view) { return &view->head; }",
        ),
        (
            "adversarial_explicit_deref_return_refused",
            "struct z_node *subject(struct z_view *view) { return *view->ring; }",
        ),
        (
            "adversarial_subscript_return_safe",
            "struct z_node *subject(struct z_view *view) { return view->ring[0]; }",
        ),
        (
            "adversarial_void_ptr_member_return_safe",
            "void *subject(struct z_view *view) { return view->head->leaf->opaque; }",
        ),
        (
            "adversarial_past_bound_chain_return_safe",
            "struct z_node *subject(struct z_view *view) { \
             return view->head->next->next->next->next; }",
        ),
        (
            "adversarial_uncontracted_call_return_refused",
            "int subject(struct z_view *view) { return z_unknown(view->kind); }",
        ),
        (
            "plain_canonical_place_escapes_safe",
            "void *subject(void) { void *p; p = q_alloc(); return p; }",
        ),
        (
            "plain_canonical_place_not_returned_leaks",
            "int subject(void) { void *p; p = q_alloc(); return 0; }",
        ),
        (
            "scalar_leaf_return_unchanged_safe",
            "int subject(struct z_view *view) { return view->head->leaf->size; }",
        ),
    ];

    for (id, body) in cases {
        let full_source = format!("{DECLARATIONS}\n{body}\n");
        let measured = run(body);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        let diags = measured
            .diagnostics
            .iter()
            .map(|kind| match kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect();
        session.record(
            *id,
            "subject",
            "q_base+z_reach",
            &contracts_sha,
            &full_source,
            verdict,
            diags,
        );
    }

    assert_eq!(session.len(), 25);
    session.verify_or_emit(include_str!(
        "locks/return_position_pointer_leaf.verdicts.lock"
    ));
}

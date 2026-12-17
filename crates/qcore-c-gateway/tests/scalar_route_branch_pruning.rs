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
//! Card FQ-77 (`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`): the value route's
//! `if`-arm pruning and its premise, end to end through the real gateway.
//!
//! `refine_pointer_null` prunes an `if` arm through exactly two arms: a binding
//! with no target (`T *p = 0;`, `int flag = 0;`) on its non-null edge, and a
//! known non-null binding on its null edge
//! (`QCore.ScalarRouteBranchPruning.infeasible_iff`). The pruning is sound
//! when the binding's fact is true of every concrete state reaching the test
//! (`AbstractionSound`, `safe_is_sound_under_the_premise`). That premise rests
//! on two things:
//!
//! * no asynchronous modification of an object the gateway holds a value fact
//!   about. Rule 11h states this as `AOM-POISON-NO-UB`'s premise for
//!   non-`volatile` objects and never binds a `volatile` one; and
//! * every write to the tested name reaching the state as a modelled value,
//!   a forget or a poison (constraint 10a's frame premise for the spared
//!   case).
//!
//! The first group pins that each pruning arm is still taken where the
//! premise holds: each fixture's pruned arm holds a double release, and the
//! function is `Safe`. The other groups drive each half of the premise and
//! assert that the arm is then explored: the function is not `Safe`. Every
//! assertion reads the verdict and the diagnostics, not a proxy.
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *); \
void *q_maybe_alloc(void); void q_nullable_free(void *); \
int z_unknown(int n); void z_set(int *out);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[
            (
                "q_base.qcore".to_owned(),
                include_str!("fixtures/contracts/q_base.qv").to_owned(),
            ),
            (
                "q_nullable.qcore".to_owned(),
                include_str!("fixtures/contracts/q_nullable.qv").to_owned(),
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

impl Run {
    fn double_releases(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. }))
            .count()
    }
}

fn full_source(body: &str) -> String {
    format!("{DECLARATIONS}\nvoid subject(void) {{ {body} }}\n")
}

fn run(body: &str) -> Run {
    let source = full_source(body);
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
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary.clone(),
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
    qcore_c_gateway::clang_command().is_ok()
}

/// Every pruning arm, where the premise holds. `known_non_null` on the null
/// edge: `q_alloc`'s contract result is non-null, so the fact comes from the
/// contract (a trusted premise) and the first test only restates it.
/// `empty_targets` on the non-null edge: a pointer and an integer flag.
const PRUNED_UNDER_THE_PREMISE: &[&str] = &[
    "void *p = q_alloc(); if (!p) return; \
     if (!p) { q_free(p); q_free(p); return; } q_free(p);",
    "void *p = q_alloc(); if (p == 0) return; \
     if (p == 0) { q_free(p); q_free(p); return; } q_free(p);",
    "void *p = 0; void *q = q_alloc(); if (p) { q_free(q); } q_free(q);",
    "int flag = 0; (void)flag; void *q = q_alloc(); if (flag) { q_free(q); } q_free(q);",
    "int flag = 0; (void)flag; void *q = q_alloc(); if (flag != 0) { q_free(q); } q_free(q);",
];

/// The same shapes without the must-fact. `p` may be null (`nullable_single`,
/// a nullable contract result), so both edges are kept and the null arm
/// double-releases `q`; and a flag from an uncontracted call.
const WITHOUT_THE_MUST_FACT: &[&str] = &[
    "void *q = q_alloc(); void *p = q_maybe_alloc(); \
     if (!p) { q_free(q); q_free(q); return; } q_nullable_free(p); q_free(q);",
    "int flag = z_unknown(1); void *q = q_alloc(); if (flag) { q_free(q); } q_free(q);",
];

const VOLATILE_DECLARATIONS: &[&str] = &["volatile int flag = 0;", "static volatile int flag = 0;"];

const WRITES: &[&str] = &[
    "flag = 1;",
    "flag = z_unknown(1);",
    "flag++;",
    "z_set(&flag);",
    "{ int *fp = &flag; *fp = 1; }",
    "flag += 1;",
    "flag |= z_unknown(1);",
    "z_unknown(flag = 1);",
    "{ int other = 0; flag = other = 1; }",
    "if (z_unknown(1) && (flag = 1)) { }",
    "if (z_unknown(1)) { flag = 1; }",
    "switch (z_unknown(1)) { case 1: flag = 1; break; default: break; }",
    "for (int i = 0; i < z_unknown(1); i++) { flag = 1; }",
];

const SAME_FACT: &str = "int flag = 1; (void)flag; flag = 0; void *q = q_alloc(); \
                         if (flag) { q_free(q); } q_free(q);";

const NON_NULL_BINDINGS: &[&str] = &[
    "static char buf[4]; char *p = buf;",
    "char local[4]; char *p = local;",
    "char local[4]; char *p = &local[0];",
    "int x = 0; int *p = &x;",
    "const char *p = \"abc\";",
];

fn volatile_body(declaration: &str) -> String {
    format!("{declaration} void *q = q_alloc(); if (flag) {{ q_free(q); }} q_free(q);")
}

fn write_body(write: &str) -> String {
    format!("int flag = 0; {write} void *q = q_alloc(); if (flag) {{ q_free(q); }} q_free(q);")
}

fn non_null_body(binding: &str) -> String {
    format!("{binding} void *q = q_alloc(); if (p) {{ q_free(q); }} q_free(q);")
}

/// Every case of this file, by a stable id.
fn all_cases() -> Vec<(String, String)> {
    let owned = |bodies: &[&str]| bodies.iter().map(|body| (*body).to_owned()).collect();
    let groups: [(&str, Vec<String>); 6] = [
        ("pruned", owned(PRUNED_UNDER_THE_PREMISE)),
        ("must_fact_removed", owned(WITHOUT_THE_MUST_FACT)),
        (
            "volatile",
            VOLATILE_DECLARATIONS
                .iter()
                .map(|d| volatile_body(d))
                .collect(),
        ),
        ("write", WRITES.iter().map(|w| write_body(w)).collect()),
        ("same_fact", vec![SAME_FACT.to_owned()]),
        (
            "non_null_address",
            NON_NULL_BINDINGS.iter().map(|b| non_null_body(b)).collect(),
        ),
    ];
    let mut cases = Vec::new();
    for (group, bodies) in groups {
        for (index, body) in bodies.into_iter().enumerate() {
            cases.push((format!("{group}_{:02}", index + 1), body));
        }
    }
    cases
}

/// The diagnostic's kind name, the lock's diagnostic key.
fn key(kind: &LegacyDiagnosticKind) -> String {
    let text = format!("{kind:?}");
    text.split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Every case decides as locked: 28 cases.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("q_base.qv", include_str!("fixtures/contracts/q_base.qv")),
        (
            "q_nullable.qv",
            include_str!("fixtures/contracts/q_nullable.qv"),
        ),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("scalar_route_branch_pruning");
    for (id, body) in all_cases() {
        let run = run(&body);
        let mut keys: Vec<String> = run.diagnostics.iter().map(key).collect();
        keys.sort();
        keys.dedup();
        session.record(
            id,
            "subject",
            "q_base+q_nullable",
            &contracts_sha,
            &full_source(&body),
            format!("{:?}", run.status),
            keys,
        );
    }
    assert_eq!(session.len(), 28);
    session.verify_or_emit(include_str!(
        "locks/scalar_route_branch_pruning.verdicts.lock"
    ));
}

/// Every pruning arm under the premise: the arm with the double release is
/// one the C never takes, and the function is `Safe`.
#[test]
fn a_pruned_arm_under_the_premise_is_safe() {
    if !clang_available() {
        return;
    }
    for body in PRUNED_UNDER_THE_PREMISE {
        let run = run(body);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "`{body}`: the pruned arm is unreachable in the C: {:?}",
            run.diagnostics
        );
    }
}

/// Without the must-fact the double release is reachable and reported: the
/// `Safe` above is owed to the pruning, not to the arm being invisible.
#[test]
fn without_the_must_fact_the_arm_is_explored() {
    if !clang_available() {
        return;
    }
    for body in WITHOUT_THE_MUST_FACT {
        let run = run(body);
        assert_ne!(
            run.status,
            AnalysisStatus::Safe,
            "`{body}`: {:?}",
            run.diagnostics
        );
    }
}

/// Premise (i): a `volatile` object. C11 5.1.2.3 lets it change outside the
/// program, so `if (flag)` on a `volatile` zero can take its true arm. Rule
/// 11h never binds a `volatile` object, so the test prunes nothing
/// (`a_volatile_test_prunes_nothing`) and the function is not `Safe`.
#[test]
fn a_volatile_test_prunes_no_arm() {
    if !clang_available() {
        return;
    }
    for declaration in VOLATILE_DECLARATIONS {
        let run = run(&volatile_body(declaration));
        assert_ne!(
            run.status,
            AnalysisStatus::Safe,
            "`{declaration}` then `if (flag)`: {:?}",
            run.diagnostics
        );
    }
}

/// Premise (ii): every write to the tested name reaches the state. A modelled
/// write replaces the fact, an increment or compound assignment forgets it,
/// and a write through the address, an uncontracted call that receives the
/// address, or a write the statement walker refuses poisons it. In each case
/// the arm is explored and the function is not `Safe`.
#[test]
fn a_write_between_the_fact_and_the_test_reaches_the_test() {
    if !clang_available() {
        return;
    }
    for write in WRITES {
        let run = run(&write_body(write));
        assert_ne!(
            run.status,
            AnalysisStatus::Safe,
            "`{write}` before `if (flag)`: {:?}",
            run.diagnostics
        );
    }
}

/// A write that restores the same fact keeps the pruning: after `flag = 0;`
/// the true arm is still unreachable, so the write rows above fail for the
/// right reason.
#[test]
fn a_write_of_the_same_fact_keeps_the_pruning() {
    if !clang_available() {
        return;
    }
    let run = run(SAME_FACT);
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.double_releases(), 0, "{:?}", run.diagnostics);
}

/// The `empty_targets` arm reads "no target, not unknown" as "null". A pointer
/// to an object with no tracked identity (a static or automatic array, a local
/// scalar's address, a string literal) is not null, so it must never reach the
/// state as that binding: each test keeps its non-null arm.
#[test]
fn a_non_null_address_is_never_a_no_target_binding() {
    if !clang_available() {
        return;
    }
    for binding in NON_NULL_BINDINGS {
        let run = run(&non_null_body(binding));
        assert_ne!(
            run.status,
            AnalysisStatus::Safe,
            "`{binding}` then `if (p)`: {:?}",
            run.diagnostics
        );
        assert!(
            run.double_releases() >= 1,
            "`{binding}`: {:?}",
            run.diagnostics
        );
    }
}

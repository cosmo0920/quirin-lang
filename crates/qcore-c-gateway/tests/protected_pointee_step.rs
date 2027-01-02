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

//! Card **W43-INDIRECT-PROTECTED-FORMAL-INCREMENT** (gateway rule 41
//! amended): a `for` clause that steps only what a protected name designates.
//!
//! `(*n)++` and `p->count++` write the pointee, not the name. Rule 10s reads
//! them in a statement, condition, `return` or value; a `for` clause kept the
//! formal-mutation refusal until this card. Every admitted form stands beside
//! the forms that change an identity (`*n++`, `(n)++`, `p->next++`, a hidden
//! macro step, a pointer-to-pointer pointee), which keep the refusal, and an
//! aliased or released base, which the flow decides. `Safe` here is `Safe`
//! over synthetic trusted declarations and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; typedef int x_i32; typedef unsigned int x_u32; \
char *x_fresh(x_size n); void x_free(void *p); \
struct x_rec { int count; unsigned long total; struct x_rec *next; }; \
struct x_pair { int a; long b; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "protected_pointee_step.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent protected-pointee-step test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

/// The status and sorted diagnostic keys of `w`; reports each case to
/// `verdict_lock_matches`'s replay (a no-op elsewhere).
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let measured = outcome_unrecorded(body);
    verdict_lock::record_running_case(
        &format!("{DECLARATIONS}\n{body}"),
        measured.0,
        measured.1.clone(),
    );
    measured
}

fn outcome_unrecorded(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    if !clang_available() {
        return;
    }
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

const MUTATE: &str = "unsupported:unmodeled expression may mutate a formal resource identity";
const SHADOW: &str = "unsupported:local declaration may shadow a formal resource identity";

#[test]
fn a_step_of_the_pointee_is_read_in_every_spelling() {
    expect(
        "`(*n)++`",
        "int w(int *n, int k) { for (; k < 3; (*n)++) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        "`(*n)--`",
        "int w(int *n, int k) { for (; k < 3; (*n)--) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        "`++*n`",
        "int w(int *n, int k) { for (; k < 3; ++*n) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        "`--(*n)`",
        "int w(int *n, int k) { for (; k < 3; --(*n)) { k = 4; } return k; }",
        "Safe",
        &[],
    );
}

#[test]
fn a_step_of_an_arrow_member_is_read_in_every_spelling() {
    expect(
        "`p->count++`",
        "int w(struct x_rec *p, int k) { for (; k < 3; p->count++) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "`p->count--`",
        "int w(struct x_rec *p, int k) { for (; k < 3; p->count--) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "`++p->count`",
        "int w(struct x_rec *p, int k) { for (; k < 3; ++p->count) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "`--p->total`",
        "int w(struct x_rec *p, int k) { for (; k < 3; --p->total) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "`(p)->count++`",
        "int w(struct x_rec *p, int k) { for (; k < 3; (p)->count++) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
}

#[test]
fn an_init_clause_and_a_comma_are_read_in_order() {
    expect(
        "an init clause",
        "int w(struct x_rec *p, int k) { for (p->count++; k < 3; k++) { } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "`k++, --p->count`",
        "int w(struct x_rec *p, int k) { for (; k < 3; k++, --p->count) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "two protected names",
        "int w(struct x_rec *p, int *n, int k) { for (; k < 3; (*n)++, p->total--) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
}

#[test]
fn a_macro_is_read_as_its_expansion() {
    expect(
        "the macro steps the pointee",
        "#define X_STEP(x) (x)++\nint w(int *n, int k) { for (; k < 3; X_STEP(*n)) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        "the macro hides a step of the name",
        "#define X_STEP(x) (x)++\nint w(int *n, int k) { for (; k < 3; X_STEP(n)) { *n = 1; k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "the macro hides `n++` under a dereference",
        "#define X_NEXT(x) *(x)++\nint w(int *n, int k) { for (; k < 3; X_NEXT(n)) { *n = 1; k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
}

#[test]
fn precedence_decides_which_object_a_step_writes() {
    expect(
        "`*n++` steps the pointer",
        "int w(int *n, int k) { for (; k < 3; *n++) { k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "`p++->count++` steps both",
        "int w(struct x_rec *p, int k) { for (; k < 3; p++->count++) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
}

#[test]
fn a_write_of_the_name_itself_keeps_its_refusal() {
    expect(
        "`(n)++`",
        "int w(int *n, int k) { for (; k < 3; (n)++) { *n = 1; k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "`((p))--`",
        "int w(struct x_rec *p, int k) { for (; k < 3; ((p))--) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "`n++` beside `(*n)++`",
        "int w(int *n, int k) { for (; k < 3; n++, (*n)++) { k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "`(p) = q` beside `p->count++`",
        "int w(struct x_rec *p, struct x_rec *q, int k) { for (; k < 3; p->count++, (p) = q) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        // Read in order by card CG02-FOR-CLAUSE-SEQUENCES: the rebinding itself
        // is now the refusal.
        &["unknown_alias:p", "unknown_alias:q"],
    );
}

#[test]
fn a_pointer_typed_place_keeps_its_refusal() {
    expect(
        "`p->next++` changes an identity",
        "int w(struct x_rec *p, int k) { for (; k < 3; p->next++) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    // Discharged by card FORMAL-MUTATION-POINTER-TO-POINTER-STEP: `n` is a
    // non-owned `int **` cursor slot formal whose pointee is only stepped.
    expect(
        "`(*n)++` over `int **`",
        "int w(int **n, int k) { for (; k < 3; (*n)++) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        "`(**n)++` is a longer path",
        "int w(int **n, int k) { for (; k < 3; (**n)++) { k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
}

#[test]
fn every_other_shape_keeps_its_refusal() {
    expect(
        "a `volatile` pointee",
        "int w(volatile int *n, int k) { for (; k < 3; (*n)++) { k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "a longer member path",
        "int w(struct x_rec *p, int k) { for (; k < 3; p->next->count++) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        // Deliberate pin update, card CG02-FOR-CLAUSE-SEQUENCES: each operand
        // is decided as it is alone.
        "a compound assignment in a comma",
        "int w(int *n, int k) { for (; k < 3; *n += 1, k++) { k = 4; } return k; }",
        "Safe",
        &[],
    );
    expect(
        // Deliberate pin update, card CG02-FOR-CLAUSE-SEQUENCES.
        "a protected name as a value",
        "int w(int *n, int k) { int c = 0; for (; k < 3; c = *n, (*n)++) { k = 4; } return c; }",
        "Safe",
        &[],
    );
    expect(
        "a discarded cast",
        "int w(int *n, int k) { for (; k < 3; (void) (*n)++) { k = 4; } return k; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "`--(p)->count`: the group reader takes `--(p` for a write of `p`",
        "int w(struct x_rec *p, int k) { for (; k < 3; --(p)->count) { k = 4; } x_record_free(p); return k; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "a member spelled like a protected name",
        "int w(int *total, struct x_rec *q, int k) { for (; k < 3; k++, q->total++) { } *total = 1; return k; }",
        "Unknown",
        &[MUTATE],
    );
}

#[test]
fn an_aliased_or_released_base_is_the_flows() {
    expect(
        "a live alias",
        "int w(struct x_rec *p, int k) { struct x_rec *q = p; for (; k < 3; p->count++) { k = 4; } x_record_free(q); return k; }",
        "Safe",
        &[],
    );
    expect(
        "released through an alias",
        "int w(struct x_rec *p, int k) { struct x_rec *q = p; x_record_free(q); for (; k < 3; p->count++) { k = 4; } return k; }",
        "Unknown",
        &["unknown_alias:p", "unknown_alias:p/q", "unknown_alias:q"],
    );
    expect(
        "released before the loop",
        "int w(struct x_rec *p, int k) { x_record_free(p); for (; k < 3; p->count++) { k = 4; } return k; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "released in the body, before the step",
        "int w(struct x_rec *p, int k) { for (; k < 3; p->count++) { x_record_free(p); k = 4; } return k; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "this body's own live object",
        "int w(int k) { struct x_rec *p = x_record(); for (; k < 3; p->count++) { k = 4; } x_record_free(p); return k; }",
        "Safe",
        &[],
    );
    expect(
        "this body's own released object",
        "int w(int k) { struct x_rec *p = x_record(); x_record_free(p); for (; k < 3; p->count++) { k = 4; } return k; }",
        "Unsafe",
        &["UseAfterRelease", "unknown_alias:p"],
    );
    expect(
        "this body's own leaked object",
        "int w(int k) { struct x_rec *p = x_record(); for (; k < 3; p->count++) { k = 4; } return k; }",
        "Unsafe",
        &["Leak"],
    );
}

#[test]
fn a_name_declared_twice_keeps_its_refusal() {
    expect(
        "an inner `n`",
        "int w(int *n, int k) { { int *n = &k; for (; k < 3; (*n)++) { } } return *n; }",
        "Unknown",
        &[
            SHADOW,
            "unsupported:local declaration may shadow a formal resource identity: `n` is not one declaration",
            MUTATE,
        ],
    );
}

#[test]
fn a_statement_keeps_rule_10s() {
    expect(
        "statements",
        "int w(struct x_rec *p, int *n) { (*n)++; ++*n; p->count++; --p->count; x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "`p->next++` as a statement",
        "int w(struct x_rec *p) { p->next++; x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("protected_pointee_step.qcore", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "protected_pointee_step",
        "w",
        "protected_pointee_step",
        &contracts_sha,
        &[
            (
                "a_step_of_the_pointee_is_read_in_every_spelling",
                a_step_of_the_pointee_is_read_in_every_spelling,
            ),
            (
                "a_step_of_an_arrow_member_is_read_in_every_spelling",
                a_step_of_an_arrow_member_is_read_in_every_spelling,
            ),
            (
                "an_init_clause_and_a_comma_are_read_in_order",
                an_init_clause_and_a_comma_are_read_in_order,
            ),
            (
                "a_macro_is_read_as_its_expansion",
                a_macro_is_read_as_its_expansion,
            ),
            (
                "precedence_decides_which_object_a_step_writes",
                precedence_decides_which_object_a_step_writes,
            ),
            (
                "a_write_of_the_name_itself_keeps_its_refusal",
                a_write_of_the_name_itself_keeps_its_refusal,
            ),
            (
                "a_pointer_typed_place_keeps_its_refusal",
                a_pointer_typed_place_keeps_its_refusal,
            ),
            (
                "every_other_shape_keeps_its_refusal",
                every_other_shape_keeps_its_refusal,
            ),
            (
                "an_aliased_or_released_base_is_the_flows",
                an_aliased_or_released_base_is_the_flows,
            ),
            (
                "a_name_declared_twice_keeps_its_refusal",
                a_name_declared_twice_keeps_its_refusal,
            ),
            ("a_statement_keeps_rule_10s", a_statement_keeps_rule_10s),
        ],
    );
    assert_eq!(session.len(), 41);
    session.verify_or_emit(include_str!("locks/protected_pointee_step.verdicts.lock"));
}

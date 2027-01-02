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

//! Card **FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE** (gateway rule 41
//! amended): `((p)->f = v);`, the expansion of a setter macro, is the
//! statement `(p)->f = v;`.
//!
//! The formal-mutation gate took the `=` inside parentheses for a write of
//! `p`. Beside each admitted form stand the forms that write the name, a
//! pointer member or another place, which keep the refusal, and an assignment
//! used as a value, whose answer (rule 10s) is unchanged. A released or
//! aliased base is the flow's. `Safe` here is `Safe`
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
           ensures normal resource_return_none(); };\n\
extern fn x_count(r: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(r);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; typedef int x_i32; typedef unsigned int x_prio; \
enum { X_LOW, X_FLASH = 7 }; \
char *x_fresh(x_size n); void x_free(void *p); \
struct x_rec { x_prio prio; int count; x_size len; double ratio; volatile int flag; \
struct x_rec *next; void *data; int cells[4]; struct { int a; } in; }; \
struct x_rec *x_record(void); void x_record_free(struct x_rec *r); int x_count(struct x_rec *r); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c);\n\
#define X_SET_PRIO(o, v) ((o)->prio = v)\n\
#define X_SET(o, f, v) ((o)->f = (v))\n\
#define X_NAME(o, v) ((o) = v)";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "parenthesised_member_write.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent parenthesised-member-write test: {reason}");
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

#[test]
fn the_macro_write_of_a_member_is_read() {
    expect(
        "the macro, an enumerator",
        "int w(struct x_rec *p) { X_SET_PRIO(p, X_FLASH); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "the macro, a formal value",
        "int w(struct x_rec *p, x_prio v) { X_SET_PRIO(p, v); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "`(p->prio = v)`",
        "int w(struct x_rec *p, x_prio v) { (p->prio = v); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "`(((p)->prio = v))`",
        "int w(struct x_rec *p, x_prio v) { (((p)->prio = v)); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "an `x_size` member",
        "int w(struct x_rec *p, x_size n) { X_SET(p, len, n + 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a floating member",
        "int w(struct x_rec *p) { X_SET(p, ratio, 0.5); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a value read through the same name",
        "int w(struct x_rec *p) { X_SET(p, count, p->count + 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a value read through another name",
        "int w(struct x_rec *p, struct x_rec *q) { X_SET(p, count, q->count); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a call value",
        "int w(struct x_rec *p) { X_SET(p, count, x_count(p)); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "under `if`",
        "int w(struct x_rec *p, int k) { if (k) X_SET_PRIO(p, X_LOW); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "in a loop",
        "int w(struct x_rec *p, int k) { while (k < 3) { X_SET(p, count, k); k++; } x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
}

#[test]
fn the_unparenthesised_statement_has_the_same_answer() {
    expect(
        "`(p)->prio = v`",
        "int w(struct x_rec *p, x_prio v) { (p)->prio = v; x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a call value",
        "int w(struct x_rec *p) { (p)->count = (x_count(p)); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a released base",
        "int w(struct x_rec *p) { x_record_free(p); p->count = 1; return 0; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "this body's own released object",
        "int w(void) { struct x_rec *p = x_record(); x_record_free(p); p->count = 1; return 0; }",
        "Unsafe",
        &["UseAfterRelease", "unknown_alias:p"],
    );
    expect(
        "the name's address in the value's call",
        "int w(struct x_rec *p) { (p)->count = x_count((struct x_rec *) &p); x_record_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unsupported:indirect memory access is outside the resource projection",
        ],
    );
    expect(
        "the same in parentheses",
        "int w(struct x_rec *p) { X_SET(p, count, x_count((struct x_rec *) &p)); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
}

#[test]
fn a_write_of_the_name_keeps_its_refusal() {
    expect(
        "`((p) = q)`",
        "int w(struct x_rec *p, struct x_rec *q) { ((p) = q); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "`(p = q)`",
        "int w(struct x_rec *p, struct x_rec *q) { (p = q); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "the macro hides a write of the name",
        "int w(struct x_rec *p, struct x_rec *q) { X_NAME(p, q); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "the value hides a write of the name",
        "int w(struct x_rec *p, struct x_rec *q) { X_SET(p, count, ((p) = q)->count); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "the value hides a write in a comma",
        "int w(struct x_rec *p, struct x_rec *q) { X_SET(p, count, (p = q, 1)); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "the value steps the name",
        "int w(struct x_rec *p) { X_SET(p, count, p++->count); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "the place steps the name",
        "int w(struct x_rec *p) { X_SET(p++, count, 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
}

#[test]
fn a_pointer_typed_member_keeps_its_refusal() {
    expect(
        "`(p->next = q)`",
        "int w(struct x_rec *p, struct x_rec *q) { (p->next = q); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "`(p->data = q)`",
        "int w(struct x_rec *p, void *q) { X_SET(p, data, q); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "`(p->next = 0)`",
        "int w(struct x_rec *p) { X_SET(p, next, 0); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
}

#[test]
fn an_assignment_used_as_a_value_keeps_its_answer() {
    expect(
        "the value of a declaration",
        "int w(struct x_rec *p) { int c = (p->count = 1); x_record_free(p); return c; }",
        "Safe",
        &[],
    );
    expect(
        "the value of an assignment",
        "int w(struct x_rec *p, int c) { c = (p->count = 1); x_record_free(p); return c; }",
        "Safe",
        &[],
    );
    expect(
        "a chained assignment",
        "int w(struct x_rec *p, struct x_rec *q) { X_SET(p, count, q->count = 1); x_record_free(q); x_record_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unknown_alias:p/q",
            "unknown_alias:q",
            MUTATE,
        ],
    );
    expect(
        "an operand of `+`",
        "int w(struct x_rec *p) { ((p->count = 1) + 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "an operand of a comma",
        // Deliberate pin update, card W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED:
        // both operands are typed scalar-member stores.
        "int w(struct x_rec *p) { ((p->count = 1), (p->len = 2)); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a cast to `void`",
        "int w(struct x_rec *p) { (void) (p->count = 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a condition",
        "int w(struct x_rec *p) { if ((p->count = 1)) { } x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a `for` clause",
        "int w(struct x_rec *p, int k) { for (; k < 3; (p->count = 1)) { k = 4; } x_record_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            // Read from its original spelling (W45-FOR-CLAUSE-ORIGINAL-SPELLING).
            "unsupported:unmodeled expression may mutate a formal resource identity",
        ],
    );
}

#[test]
fn every_other_statement_keeps_its_answer() {
    expect(
        "a `volatile` member",
        "int w(struct x_rec *p) { X_SET(p, flag, 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "a longer path",
        "int w(struct x_rec *p) { X_SET(p, next->count, 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "a nested record's member",
        "int w(struct x_rec *p) { X_SET(p, in.a, 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "an element of an array member",
        "int w(struct x_rec *p) { X_SET(p, cells[1], 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "`(*n = 1)`",
        "int w(int *n) { (*n = 1); return 0; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "a cast base",
        "int w(struct x_rec *p) { (((struct x_rec *) p)->count = 1); x_record_free(p); return 0; }",
        "Unknown",
        &["unknown_alias:p", MUTATE],
    );
    expect(
        "a compound assignment",
        "int w(struct x_rec *p) { (p->count += 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "a name declared twice",
        "int w(struct x_rec *p, struct x_rec *q) { { struct x_rec *p = q; X_SET(p, count, 1); } x_record_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unsupported:local declaration may shadow a formal resource identity",
            "unsupported:local declaration may shadow a formal resource identity: `p` is not one declaration",
            MUTATE,
        ],
    );
}

#[test]
fn a_declared_counter_or_cell_is_never_hidden() {
    expect(
        "the counter, no parentheses on the base",
        "int w(struct x_task *t) { (t->users = 5); x_free(t); return 0; }",
        "Unknown",
        &[
            "unsupported:counted users undecided: an exit no clause covers, for `t`: a direct counter write `t -> users =`",
        ],
    );
    expect(
        "the counter, a macro's base",
        "int w(struct x_task *t) { X_SET(t, users, 5); x_free(t); return 0; }",
        "Unknown",
        &[
            "unsupported:counted users undecided: an exit no clause covers, for `t`: a direct counter write `( t ) -> users =`",
        ],
    );
    expect(
        "another member of the counted record",
        "int w(struct x_task *t) { X_SET(t, other, 5); x_free(t); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "the guard `p->on = 1`",
        "int w(struct x_chan *p) { p->on = 1; x_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unsupported:descriptor cell `p->on` is not decided (descriptor-cell-protocol-broken)",
        ],
    );
    expect(
        "the guard `(p->on = 1)`",
        "int w(struct x_chan *p) { (p->on = 1); x_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unsupported:descriptor cell `p->on` is not decided (descriptor-cell-protocol-broken)",
        ],
    );
    expect(
        "the guard, a macro's base",
        "int w(struct x_chan *p) { X_SET(p, on, 1); x_free(p); return 0; }",
        "Unknown",
        &[
            "unknown_alias:p",
            "unsupported:descriptor cell `p->on` is not decided (descriptor-cell-protocol-broken)",
        ],
    );
    expect(
        "another member of the cell's record",
        "int w(struct x_chan *p) { X_SET(p, other, 1); x_free(p); return 0; }",
        "Safe",
        &[],
    );
}

#[test]
fn an_aliased_or_released_base_is_the_flows() {
    expect(
        "a live alias",
        "int w(struct x_rec *p) { struct x_rec *q = p; X_SET(p, count, 1); x_record_free(q); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "released before the write",
        "int w(struct x_rec *p) { x_record_free(p); X_SET(p, count, 1); return 0; }",
        "Unknown",
        &["unknown_alias:p"],
    );
    expect(
        "released through an alias",
        "int w(struct x_rec *p) { struct x_rec *q = p; x_record_free(q); X_SET(p, count, 1); return 0; }",
        "Unknown",
        &["unknown_alias:p", "unknown_alias:p/q", "unknown_alias:q"],
    );
    expect(
        "released by the value's call",
        "int w(struct x_rec *p) { X_SET(p, count, (x_record_free(p), 1)); return 0; }",
        "Unknown",
        &[MUTATE],
    );
    expect(
        "this body's own live object",
        "int w(void) { struct x_rec *p = x_record(); X_SET(p, count, 1); x_record_free(p); return 0; }",
        "Safe",
        &[],
    );
    expect(
        "this body's own released object",
        "int w(void) { struct x_rec *p = x_record(); x_record_free(p); X_SET(p, count, 1); return 0; }",
        "Unsafe",
        &["UseAfterRelease", "unknown_alias:p"],
    );
    expect(
        "this body's own leaked object",
        "int w(int k) { struct x_rec *p = x_record(); X_SET(p, count, 1); if (k) x_record_free(p); return 0; }",
        "Unsafe",
        &["Leak"],
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "parenthesised_member_write.qcore",
        CONTRACTS,
    )]);
    let session = verdict_lock::replay_suite(
        "parenthesised_member_write",
        "w",
        "parenthesised_member_write",
        &contracts_sha,
        &[
            (
                "the_macro_write_of_a_member_is_read",
                the_macro_write_of_a_member_is_read,
            ),
            (
                "the_unparenthesised_statement_has_the_same_answer",
                the_unparenthesised_statement_has_the_same_answer,
            ),
            (
                "a_write_of_the_name_keeps_its_refusal",
                a_write_of_the_name_keeps_its_refusal,
            ),
            (
                "a_pointer_typed_member_keeps_its_refusal",
                a_pointer_typed_member_keeps_its_refusal,
            ),
            (
                "an_assignment_used_as_a_value_keeps_its_answer",
                an_assignment_used_as_a_value_keeps_its_answer,
            ),
            (
                "every_other_statement_keeps_its_answer",
                every_other_statement_keeps_its_answer,
            ),
            (
                "a_declared_counter_or_cell_is_never_hidden",
                a_declared_counter_or_cell_is_never_hidden,
            ),
            (
                "an_aliased_or_released_base_is_the_flows",
                an_aliased_or_released_base_is_the_flows,
            ),
        ],
    );
    assert_eq!(session.len(), 57);
    session.verify_or_emit(include_str!(
        "locks/parenthesised_member_write.verdicts.lock"
    ));
}

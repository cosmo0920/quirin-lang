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

//! Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 3 (gateway rule 67).
//!
//! * 67: a scalar statement whose value holds several sibling calls (none
//!   inside another's actuals), each to a callee whose contract has a `None`
//!   result and every position `Borrowed`, is each call alone (with rule
//!   W44's reads), in source order, then the statement's typed reads. It
//!   lifts rule 14a's one-call limit.
//! * 68: a record member declared through a pointer typedef every
//!   declaration of which is `typedef SPEC * A;` is the single pointer member
//!   `SPEC * NAME` (AG1-POINTER-TYPEDEF-MEMBER).
//! * 12h (amended, round 3): an identity-preserving pointer view of a
//!   member-chain place at a call actual is removed by hook H-U like a
//!   view of a plain name, and the uncast statement is lowered as before.
//!
//! Every admission has a control that keeps the gate's refusal (or another
//! refusal) and never `Safe`. The fixture contracts are the CG00 harness's
//! `q_*` assumptions, `indirect_sole.qv` and `residual_r2.qv`: trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p);
int is_cmp(const char *a, const char *b); char *is_dup(const char *p);
int is_count(const char *p); int is_unknown(const char *p);
__INT64_TYPE__ rr_load(__INT64_TYPE__ *p); int rr_release_count(void *p);
struct S { int a; char *name; struct S *next; __INT64_TYPE__ *counts; __INT64_TYPE__ arr[4]; char *names[4]; };
typedef char *ps_t; typedef void *vh_t;
struct P { ps_t name; vh_t handle; ps_t *names; int n; };
";

const INDIRECT: &str = "indirect memory access is outside the resource projection";

fn contracts() -> ResourceContracts {
    let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    load_resource_contract_sources(&BTreeMap::from([
        file("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
        file(
            "indirect_sole.qcore",
            include_str!("fixtures/contracts/indirect_sole.qv"),
        ),
        file(
            "residual_r2.qcore",
            include_str!("fixtures/contracts/residual_r2.qv"),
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
    status: AnalysisStatus,
    descriptions: Vec<String>,
}

/// Card FL-05: the analysis helper every case of this suite goes through; it
/// reports each case to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn run(source: &str) -> Run {
    let measured = run_unrecorded(source, &contracts());
    let verdict = match measured.status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    };
    verdict_lock::record_running_case(
        &format!("{DECLARATIONS}\n{source}\n"),
        verdict,
        measured.descriptions.clone(),
    );
    measured
}

fn run_unrecorded(source: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        descriptions: result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

fn assert_safe(source: &str) {
    let run = run(source);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}\n{run:?}");
}

/// The function is not `Safe` and keeps the gate's refusal.
fn assert_keeps_the_gate(source: &str) {
    let run = run(source);
    assert_ne!(run.status, AnalysisStatus::Safe, "{source}\n{run:?}");
    assert!(
        run.descriptions
            .iter()
            .any(|description| description == INDIRECT),
        "{source}\n{run:?}"
    );
}

/// The function is not `Safe`.
fn assert_not_safe(source: &str) {
    let run = run(source);
    assert_ne!(run.status, AnalysisStatus::Safe, "{source}\n{run:?}");
}

#[test]
fn rule_67_reads_several_sibling_borrowed_calls() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "void subject(struct S *a) { a->a = is_count(a->name) + is_count(a->next->name); }",
    );
    assert_safe(
        "int subject(struct S *a, struct S *b) { int n = is_count(a->name) + is_count(b->name) + 2; return n; }",
    );
    assert_safe(
        "__INT64_TYPE__ subject(struct S *a, int i) { __INT64_TYPE__ v = rr_load(&a->arr[i]) - rr_load(&a->counts[i]) + is_cmp(a->name, a->next->name); return v; }",
    );
}

#[test]
fn rule_67_keeps_the_refusal_when_any_call_takes_custody_or_nests() {
    if !clang_available() {
        return;
    }
    // A releasing sibling: the order C leaves open would decide the other
    // operand's read differently.
    assert_not_safe(
        "void subject(struct S *a) { a->a = is_count(a->name) + rr_release_count(a->name); }",
    );
    // An owned result beside a borrowed call.
    assert_not_safe(
        "void subject(struct S *a) { a->a = is_count(a->name) + (is_dup(a->name) != 0); }",
    );
    // An uncontracted sibling.
    assert_not_safe(
        "void subject(struct S *a) { a->a = is_count(a->name) + is_unknown(a->next->name); }",
    );
    // A nested call (one call's value is another's actual) is not read by rule
    // 67. Card AG1-TWO-BORROWED-CALLS (rule 14a) reads it when both calls only
    // borrow; the null obligation of each root is kept, and a releasing, owned
    // or uncontracted inner call keeps the refusal.
    assert_safe(
        "__INT64_TYPE__ subject(struct S *a) { __INT64_TYPE__ v = rr_load(&a->arr[is_count(a->name)]); return v; }",
    );
    for body in [
        "__INT64_TYPE__ subject(void) { struct S *a = 0; __INT64_TYPE__ v = rr_load(&a->arr[is_count(a->name)]); return v; }",
        "__INT64_TYPE__ subject(struct S *a) { struct S *b = 0; __INT64_TYPE__ v = rr_load(&a->arr[is_count(b->name)]); return v; }",
        "__INT64_TYPE__ subject(struct S *a) { __INT64_TYPE__ v = rr_load(&a->arr[rr_release_count(a->name)]); return v; }",
        "__INT64_TYPE__ subject(struct S *a) { __INT64_TYPE__ v = rr_load(&a->arr[is_dup(a->name) != 0]); return v; }",
        "__INT64_TYPE__ subject(struct S *a) { __INT64_TYPE__ v = rr_load(&a->arr[is_unknown(a->name)]); return v; }",
    ] {
        assert_not_safe(body);
    }
}

#[test]
fn rule_68_reads_a_member_through_a_pointer_typedef() {
    if !clang_available() {
        return;
    }
    // `ps_t name;` is `char *name;`: an owned result stored into it on a
    // record this body allocated is O04-B08's field link, as for the `char *`
    // spelling.
    assert_safe(
        "struct P *subject(const char *s) { struct P *p = q_alloc(); if (p == 0) return 0; p->n = 0; p->name = is_dup(s); return p; }",
    );
}

#[test]
fn rule_68_keeps_the_refusal_for_other_typedef_members() {
    if !clang_available() {
        return;
    }
    // A pointer to the alias is a pointer to a pointer: no member class.
    assert_not_safe(
        "struct P *subject(const char *s) { struct P *p = q_alloc(); if (p == 0) return 0; p->n = 0; *p->names = is_dup(s); return p; }",
    );
    // A `void *` typedef names no pointee: no single-pointer member.
    assert_keeps_the_gate(
        "struct P *subject(const char *s) { struct P *p = q_alloc(); if (p == 0) return 0; p->n = 0; p->handle = is_dup(s); return p; }",
    );
}

#[test]
fn rule_12h_round_3_reads_a_pointer_view_of_a_member_at_an_actual() {
    if !clang_available() {
        return;
    }
    assert_safe("int subject(struct S *a) { int n = is_count((const char *)a->name); return n; }");
    assert_safe(
        "void subject(struct S *a) { int n; n = is_count((const char *)a->name); (void)n; }",
    );
    assert_safe(
        "int subject(struct S *a, struct S *b) { int n = is_cmp((const char *)a->name, (char *)b->name); return n; }",
    );
}

#[test]
fn rule_12h_round_3_keeps_every_other_cast_refused() {
    if !clang_available() {
        return;
    }
    // A cast from an integer: no place's identity.
    assert_keeps_the_gate(
        "int subject(struct S *a) { int n = is_count((const char *)(long)a->a); return n; }",
    );
    // A cast of a decayed array member is not a member-chain place view.
    assert_keeps_the_gate(
        "typedef unsigned int u32_t; struct H { u32_t tab[8]; int n; }; __INT64_TYPE__ subject(struct H *h) { __INT64_TYPE__ v = rr_load((__INT64_TYPE__ *)h->tab); return v; }",
    );
    // A cast of an offset stays rule 14d's refusal.
    assert_keeps_the_gate("int subject(struct S *a) { return is_count((char *)a->next + a->a); }");
    // Pin flipped deliberately by card FL-05 (W44-CALL-ARGUMENT-UNTYPED-ACTUAL,
    // amending rule 10k): `StatementIndex::argument` now reads the non-punned
    // qualifier view `(const char *)a->name` directly on Clang's AST node, so
    // rule 14a's Clang-matched typed member destination `a->a = ...` matches
    // without token-level uncasting. BEFORE: `assert_keeps_the_gate`.
    assert_safe("void subject(struct S *a) { a->a = is_count((const char *)a->name); }");
    // The return position: card CG10-READER-GAPS (rule 71a) placed the
    // removal at rule 12i's placement (pin flipped deliberately; its own
    // controls are in `reader_gaps.rs`). Card FL-05
    // (W44-CALL-ARGUMENT-UNTYPED-ACTUAL, amending rule 10k) reads a
    // non-punned identity-preserving pointer view directly in
    // `StatementIndex::argument`, flipping the scalar-expression return row
    // deliberately too (BEFORE: `assert_not_safe`).
    assert_safe("int subject(struct S *a) { return is_count((const char *)a->name); }");
    assert_safe("int subject(struct S *a) { return 1 + is_count((const char *)a->name); }");
    // A releasing position: the view hands the callee the same identity the
    // uncast place would, which no reading here discharges.
    assert_not_safe("void subject(struct S *a) { q_free((void *)a->name); }");
}

/// Rule 78a's record: two pointers into one buffer, and an integer member.
const SPAN: &str = "void q_transfer(void *p); struct R { char *start; char *end; __INT64_TYPE__ n; struct R *next; char buf[8]; }; void is_unknown2(struct R **p);";

fn span(body: &str) -> String {
    format!("{SPAN} {body}")
}

#[test]
fn rule_78a_reads_an_integer_of_two_pointer_loads() {
    if !clang_available() {
        return;
    }
    for body in [
        // `LZ4HC_init_internal` (lz4hc.c:102).
        "__INT64_TYPE__ subject(struct R *r) { __SIZE_TYPE__ const d = (__SIZE_TYPE__)(r->end - r->start); return (__INT64_TYPE__)d; }",
        // `cio_file_resize` (cio_file.c:1593).
        "int subject(struct R *r) { int d = (r->end != ((void *)0)); return d; }",
        "int subject(struct R *r) { int d; d = r->end == r->start; return d; }",
        "int subject(struct R *r) { int d = r->end > r->start; return d; }",
        "int subject(struct R *r) { int d = !r->end; return d; }",
        "void subject(struct R *r) { r->n = r->end - r->start; }",
        "void subject(struct R *r) { r->n = (r->start + r->n) - r->end; }",
        // A live tracked base, read before its release.
        "int subject(void) { struct R *r = q_alloc(); int d = r->end != 0; q_free(r); return d; }",
        // An escaping base still live: the integer member's read of the same
        // object (older rules) and the pair's.
        "__INT64_TYPE__ subject(struct R **o) { struct R *r = q_alloc(); *o = r; __INT64_TYPE__ d = r->n; return d; }",
        "__INT64_TYPE__ subject(struct R **o) { struct R *r = q_alloc(); *o = r; __INT64_TYPE__ d = r->end - r->start; return d; }",
    ] {
        assert_safe(&span(body));
    }
}

#[test]
fn rule_78a_decides_a_released_aliased_escaping_or_address_taken_base() {
    if !clang_available() {
        return;
    }
    for body in [
        // Released, and released through an alias.
        "__INT64_TYPE__ subject(void) { struct R *r = q_alloc(); q_free(r); __INT64_TYPE__ d = r->end - r->start; return d; }",
        "int subject(void) { struct R *r = q_alloc(); q_free(r); int d = r->end != 0; return d; }",
        "__INT64_TYPE__ subject(void) { struct R *r = q_alloc(); struct R *t = r; q_free(t); __INT64_TYPE__ d = r->end - r->start; return d; }",
        "__INT64_TYPE__ subject(struct R *r) { q_free(r); __INT64_TYPE__ d = r->end - r->start; return d; }",
        // Custody handed away.
        "void subject(void) { struct R *r = q_alloc(); q_transfer(r); __INT64_TYPE__ d = r->end - r->start; (void)d; }",
        // The base's address taken: a callee or an alias may rebind it.
        "__INT64_TYPE__ subject(struct R *r) { is_unknown2(&r); __INT64_TYPE__ d = r->end - r->start; return d; }",
        "__INT64_TYPE__ subject(struct R *r) { struct R **a = &r; q_free(*a); __INT64_TYPE__ d = r->end - r->start; return d; }",
        // The read neither releases nor keeps the base: the leak stands.
        "void subject(void) { struct R *r = q_alloc(); __INT64_TYPE__ d = r->end - r->start; (void)d; }",
        // Escaped, then released here, through the place it escaped to, or
        // maybe by an unread callee.
        "__INT64_TYPE__ subject(struct R **o) { struct R *r = q_alloc(); *o = r; q_free(r); __INT64_TYPE__ d = r->end - r->start; return d; }",
        "__INT64_TYPE__ subject(struct R **o) { struct R *r = q_alloc(); *o = r; q_free(*o); __INT64_TYPE__ d = r->end - r->start; return d; }",
        "__INT64_TYPE__ subject(struct R **o) { struct R *r = q_alloc(); *o = r; is_unknown2(o); __INT64_TYPE__ d = r->end - r->start; return d; }",
    ] {
        assert_not_safe(&span(body));
    }
}

#[test]
fn rule_78a_keeps_every_other_operand_refused() {
    if !clang_available() {
        return;
    }
    for body in [
        // An address made an integer.
        "__INT64_TYPE__ subject(struct R *r) { __INT64_TYPE__ d = r->end - (char *)0; return d; }",
        "__INT64_TYPE__ subject(struct R *r) { __INT64_TYPE__ d = (__INT64_TYPE__)r->end; return d; }",
        // A pointer variable: no load states its custody, and its value may
        // be a released pointer's, or an owned one's.
        "__INT64_TYPE__ subject(struct R *r, char *p) { __INT64_TYPE__ d = r->end - p; return d; }",
        "int subject(struct R *r, char *p) { q_free(p); int d = r->end == p; return d; }",
        "__INT64_TYPE__ subject(struct R *r) { char *p = q_alloc(); q_free(p); __INT64_TYPE__ d = r->end - p; return d; }",
        "int subject(struct R *r) { char *p = q_alloc(); q_free(p); int d = r->end == p; return d; }",
        "void subject(struct R *r) { char *p = q_alloc(); __INT64_TYPE__ d = p - r->start; q_free(r->start + d); }",
        // An address and a decayed array are no loads.
        "__INT64_TYPE__ subject(struct R *r) { __INT64_TYPE__ d = r->end - r->buf; return d; }",
        "__INT64_TYPE__ subject(struct R *r) { __INT64_TYPE__ d = r->end - &r->start[1]; return d; }",
    ] {
        assert_keeps_the_gate(&span(body));
    }
}

/// The call-actual position needs a callee with an integer formal, so it runs
/// under one more contract and outside the suite's lock.
#[test]
fn rule_78a_reads_a_pair_at_a_call_actual() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        (
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        ),
        (
            "span.qcore".to_owned(),
            "module contract;\nextern fn is_span(a: ptr<const, u8>, n: i64) -> i32\ncontract { requires resource_contract_v1; ensures normal resource_borrowed(a); ensures normal resource_borrowed(n); ensures normal resource_return_none(); };\n".to_owned(),
        ),
    ]))
    .expect("the fixture contracts load");
    let status = |body: &str| {
        run_unrecorded(
            &span(&format!(
                "int is_span(const char *a, __INT64_TYPE__ n); {body}"
            )),
            &contracts,
        )
        .status
    };
    for body in [
        "int subject(struct R *r) { return is_span(r->start, r->end - r->start); }",
        "void subject(struct R *r) { is_span(r->start, r->end - r->start); }",
        "int subject(struct R *r) { int d = is_span(r->start, r->end == r->start); return d; }",
    ] {
        assert_eq!(status(body), AnalysisStatus::Safe, "{body}");
    }
    for body in [
        "void subject(void) { struct R *r = q_alloc(); q_free(r); is_span(0, r->end - r->start); }",
        "void subject(struct R *r) { is_span(r->start, r->end - (char *)0); }",
    ] {
        assert_ne!(status(body), AnalysisStatus::Safe, "{body}");
    }
}

/// Card FL-05: every case above, replayed through `run` and pinned by
/// `locks/indirect_access_sole_residuals_r3.verdicts.lock` (verdict, complete diagnostic vector, source
/// and contract digests). The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
        (
            "indirect_sole.qcore",
            include_str!("fixtures/contracts/indirect_sole.qv"),
        ),
        (
            "residual_r2.qcore",
            include_str!("fixtures/contracts/residual_r2.qv"),
        ),
    ]);
    let session = verdict_lock::replay_suite(
        "indirect_access_sole_residuals_r3",
        "subject",
        "q_base+indirect_sole+residual_r2",
        &contracts_sha,
        &[
            (
                "rule_67_reads_several_sibling_borrowed_calls",
                rule_67_reads_several_sibling_borrowed_calls as fn(),
            ),
            (
                "rule_67_keeps_the_refusal_when_any_call_takes_custody_or_nests",
                rule_67_keeps_the_refusal_when_any_call_takes_custody_or_nests as fn(),
            ),
            (
                "rule_68_reads_a_member_through_a_pointer_typedef",
                rule_68_reads_a_member_through_a_pointer_typedef as fn(),
            ),
            (
                "rule_68_keeps_the_refusal_for_other_typedef_members",
                rule_68_keeps_the_refusal_for_other_typedef_members as fn(),
            ),
            (
                "rule_12h_round_3_reads_a_pointer_view_of_a_member_at_an_actual",
                rule_12h_round_3_reads_a_pointer_view_of_a_member_at_an_actual as fn(),
            ),
            (
                "rule_12h_round_3_keeps_every_other_cast_refused",
                rule_12h_round_3_keeps_every_other_cast_refused as fn(),
            ),
            (
                "rule_78a_reads_an_integer_of_two_pointer_loads",
                rule_78a_reads_an_integer_of_two_pointer_loads as fn(),
            ),
            (
                "rule_78a_decides_a_released_aliased_escaping_or_address_taken_base",
                rule_78a_decides_a_released_aliased_escaping_or_address_taken_base as fn(),
            ),
            (
                "rule_78a_keeps_every_other_operand_refused",
                rule_78a_keeps_every_other_operand_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/indirect_access_sole_residuals_r3.verdicts.lock"
    ));
}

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

//! Card W47-ACCESS-PATH-POSITION-RESIDUALS (gateway rule 10n) — the P3
//! residual shapes this card admits, each after every older route of its
//! position and rule 10k's typed reader refused, and the negative controls
//! written first for each: an address handed to a custody position or read
//! through a tracked root, an address returned (rule 5j), an operand repeated
//! inside one controlling expression, an anonymous enumeration in a union or
//! behind a pointer, and a connective return whose operand C does not
//! evaluate, which calls, assigns or hands back a pointer.
//!
//! Every test asserts the complete diagnostic vector of the entry with its
//! status. The fixtures use a generic `c_*` surface: `Safe` here is `Safe`
//! over synthetic trusted test assumptions and promotes nothing.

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
extern fn c_make(n: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn c_drop(q: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(q, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_lock(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(l);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_seize(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(l, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_use(v: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_peek(n: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef union c_mtx { int word; long pad; } c_mtx; \
struct c_node { struct c_node *next; int v; }; \
struct c_head { struct c_node *first; struct c_node **last; }; \
struct c_q { c_mtx lock; struct c_head head; int cnt; struct c_node *arr; \
  enum { Q_IDLE, Q_BUSY } state; \
  union { enum { U_A, U_B } k; int n; } u; \
  enum { P_A, P_B } *pstate; \
  struct c_q *peer; }; \
struct c_q *c_make(int n); \
void c_drop(struct c_q *q); \
void c_lock(c_mtx *l); \
void c_seize(c_mtx *l); \
void c_free_lock(c_mtx *l); \
void c_use(int v); \
void c_peek(struct c_node *n); \
int c_count(struct c_q *q);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "access_path_position_residuals.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent position-residuals test: {reason}");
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

/// The status and the complete, sorted, de-duplicated diagnostic vector of `w`.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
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
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

fn safe() -> (&'static str, Vec<String>) {
    ("Safe", Vec::new())
}

fn unknown(keys: &[&str]) -> (&'static str, Vec<String>) {
    (
        "Unknown",
        keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>(),
    )
}

const BRANCH: &str = "unsupported:unmodeled call, aggregate or indirect access in branch condition";
const RETURN: &str =
    "unsupported:unmodeled call, aggregate or indirect access in return expression";
const GATE: &str = "unsupported:indirect memory access is outside the resource projection";

// ---------------------------------------------------------------- step 1

/// Negative controls first: an address handed to a custody-taking position,
/// to an uncontracted callee, or read through a root the body binds keeps
/// the refusal; an address is never returned (rule 5j's interior address).
#[test]
fn an_address_keeps_every_custody_and_root_refusal() {
    if !clang_available() {
        return;
    }
    // Card MEMBER-EFFECT-SUMMARY (rule 38i) re-pins this deliberately: the address of a formal's member at a
    // release position names its premise; still `Unknown`.
    assert_eq!(
        outcome("void w(struct c_q *q) { c_seize(&q->lock); }"),
        unknown(&[
            "unsupported:release of `&q->lock`, an address inside the formal `q` \
             (member-address-release-through-formal)"
        ])
    );
    let uncontracted = outcome("void w(struct c_q *q) { c_free_lock(&q->lock); }");
    assert_eq!(uncontracted.0, "Unknown");
    let tracked = "void w(int n) { struct c_q *q = c_make(n); if (!q) return; \
        c_lock(&q->lock); c_drop(q); }";
    let (status, keys) = outcome(tracked);
    assert_eq!(status, "Unknown");
    assert!(keys.contains(&GATE.to_owned()), "{keys:?}");
    assert_eq!(
        outcome("c_mtx *w(struct c_q *q) { return &q->lock; }"),
        unknown(&[RETURN])
    );
    // The callee may write through the address: a pointer member (a place
    // this projection links) is never handed out.
    let body = "void w(struct c_q *q) { c_lock((c_mtx *)&q->peer); }";
    assert_eq!(outcome(body).0, "Unknown", "{body}");
    // Deliberate pin update, card W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS:
    // the address of a scalar array member's element is read at a `Borrowed`
    // position. An element of a released base is still accused.
    let body = "void w(struct c_q *q, int i) { c_peek(&q->arr[i]); }";
    assert_eq!(outcome(body), ("Safe", vec![]), "{body}");
    let body = "void w(int n, int i) { struct c_q *q = c_make(n); if (!q) return; c_drop(q); c_peek(&q->arr[i]); }";
    assert_ne!(outcome(body).0, "Safe", "{body}");
}

/// The soundness interlock (rule 10l's disputed set): a root bound only by a
/// call in an assignment nested in a condition, which the lexical closure
/// does not read, still has every hop of an address checked against the
/// state: after its release the address is never `Safe`.
#[test]
fn an_address_through_a_nested_assignment_root_is_checked_against_the_state() {
    if !clang_available() {
        return;
    }
    let released = "void w(int n) { struct c_q *q; if ((q = c_make(n)) == 0) return; \
        c_drop(q); c_lock(&q->lock); }";
    assert_ne!(outcome(released).0, "Safe");
}

/// `&PATH` handed to a `Borrowed` position: every hop of `PATH` is checked
/// as its read would be, the place itself is not read (a lock of union type
/// is fine), and the callee borrows the interior address.
#[test]
fn an_address_of_a_member_at_a_borrowed_position_certifies() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(struct c_q *q) { c_lock(&q->lock); }",
        "void w(struct c_q *q) { c_lock(&q->peer->lock); }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
}

/// `(&X)->f` is `X.f`, and an address compares as a pointer value.
#[test]
fn an_arrow_through_an_address_and_an_address_comparison_read() {
    if !clang_available() {
        return;
    }
    for body in [
        "int w(struct c_q *q) { if ((&q->head)->first == 0) return 1; return 0; }",
        "int w(struct c_q *q, struct c_node *c) { if (c < &q->arr[q->cnt]) return 1; return 0; }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
    // Card CG13 flip (rule 10w): a union field behind the address is a
    // custody-neutral scalar read. BEFORE: P2's refusal (BRANCH).
    assert_eq!(
        outcome("int w(struct c_q *q) { if ((&q->lock)->word) return 1; return 0; }"),
        safe()
    );
}

// ---------------------------------------------------------------- step 2

/// A condition operand repeated on its line outside the controlling
/// expression (the macro shape `if (x) f(x);`) is matched inside it. Two
/// candidates inside one controlling expression in leaf position keep the
/// refusal.
#[test]
fn an_operand_repeated_on_its_line_is_matched_inside_its_condition() {
    if !clang_available() {
        return;
    }
    let body = "void w(struct c_q *q) { if (q->head.first) c_peek(q->head.first); }";
    assert_eq!(outcome(body), safe());
    // `p->x && p->x->y`: the leaf `p->x` is also the base of the second read,
    // which is not a Boolean leaf position.
    let guard =
        "int w(struct c_q *q) { if (q->head.first && q->head.first->v) return 1; return 0; }";
    assert_eq!(outcome(guard), safe());
    // Two leaves with the same tokens in one controlling expression refuse.
    let twice = "int w(struct c_q *q, int c) { if (c ? q->head.first : q->head.first) return 1; return 0; }";
    assert_eq!(outcome(twice), unknown(&[BRANCH]));
}

// ---------------------------------------------------------------- step 3

/// An inline anonymous enumeration member is a scalar; the same kind of
/// member inside a union, or read through a pointer to an anonymous
/// enumeration, keeps the refusal.
#[test]
fn an_anonymous_enumeration_member_is_a_scalar_only_inline_in_a_struct() {
    if !clang_available() {
        return;
    }
    for body in [
        "int w(struct c_q *q) { if (q->state == Q_BUSY) return 1; return 0; }",
        "int w(struct c_q *q) { switch (q->state) { case Q_IDLE: return 1; default: return 0; } }",
        "void w(struct c_q *q) { c_use(q->state); }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
    assert_eq!(
        outcome("int w(struct c_q *q) { if (q->u.k == U_A) return 1; return 0; }"),
        unknown(&[BRANCH])
    );
    assert_eq!(
        outcome("int w(struct c_q *q) { if (*q->pstate == P_A) return 1; return 0; }"),
        unknown(&[BRANCH])
    );
    let tracked_guard = "int w(int n) { struct c_q *q = c_make(n); int r = 0; \
        if (q && q->state == Q_BUSY) r = 1; if (q) c_drop(q); return r; }";
    assert_eq!(outcome(tracked_guard), safe());
    let tracked_unguarded = "int w(int n) { struct c_q *q = c_make(n); int r = 0; \
        if (q || q->state == Q_BUSY) r = 1; if (q) c_drop(q); return r; }";
    assert_eq!(outcome(tracked_unguarded), unknown(&["unknown_alias:q"]));
}

// ---------------------------------------------------------------- step 4

/// Negative controls first: a connective return that calls, assigns, or
/// hands back a pointer keeps the refusal, and an operand C does not
/// evaluate contributes nothing while one it does evaluate keeps its
/// obligation.
#[test]
fn a_connective_return_keeps_every_refusal_it_does_not_prove() {
    if !clang_available() {
        return;
    }
    let body = "int w(struct c_q *q) { return q->cnt > 0 && c_count(q) > 1; }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "{body}");
    assert!(keys.contains(&RETURN.to_owned()), "{body}: {keys:?}");
    // FLIPPED by CG06-VALUE-CONNECTIVES-AND-CONDITIONAL (rule 10z): the
    // pointer-valued `?:` return is lowered by branching on `c`, each edge's
    // `return q->head.first;` / `return q->arr;` decided by rule 10k's typed
    // pointer return (never-bound root). BEFORE: the return refusal.
    let (status, keys) =
        outcome("struct c_node *w(struct c_q *q, int c) { return c ? q->head.first : q->arr; }");
    assert_eq!(status, "Safe", "{keys:?}");
    // FLIPPED by CG06 (rule 10z) composed with CG04 (rule 10x): the
    // connective is the deciding operand of the branching, whose `NAME = PATH`
    // leaf the condition desugaring now decides on the edge C evaluates it;
    // each edge returns `1` or `0`. BEFORE: the return refusal.
    let (status, keys) =
        outcome("int w(struct c_q *q, int r) { return q->cnt > 0 && (r = q->head.first->v); }");
    assert_eq!(status, "Safe", "{keys:?}");
    // Evaluation order: `q` released on one path. `q && …` is guarded by C's
    // short circuit only on the null edge, so reading `q->cnt` after the
    // release is never Safe; the unguarded `||` form is never Safe either.
    for body in [
        "int w(int n) { struct c_q *q = c_make(n); if (q) c_drop(q); return q && q->cnt > 0; }",
        "int w(int n) { struct c_q *q = c_make(n); if (q) c_drop(q); return !q || q->cnt > 0; }",
    ] {
        assert_ne!(outcome(body).0, "Safe", "{body}");
    }
}

/// `return A && B;`, `||` and a scalar `?:`: each operand is read only on the
/// edges where C evaluates it, and the one return hands nothing back.
#[test]
fn a_scalar_connective_return_is_its_c_evaluation() {
    if !clang_available() {
        return;
    }
    for body in [
        "int w(struct c_q *q) { return q->head.first && q->head.first->v > 0; }",
        "int w(struct c_q *q) { return !q->head.first || q->head.first->v > 0; }",
        "int w(struct c_q *q, int c) { return c ? q->arr[0].v : q->cnt; }",
        "int w(struct c_q *q) { return q->state == Q_BUSY || q->cnt == 0; }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
    // A tracked guard: `q && q->cnt` reads `q->cnt` only on the non-null
    // edge, where the null branch refined `q`; the `||` form reads it only
    // where `q` is null.
    let guarded = "int w(int n) { struct c_q *q = c_make(n); int r; \
        if (!q) return 0; c_drop(q); q = c_make(n); \
        return q && q->cnt > 0; }";
    let (status, keys) = outcome(guarded);
    assert!(!keys.contains(&"unknown_alias:q".to_owned()), "{keys:?}");
    assert!(!keys.contains(&RETURN.to_owned()), "{keys:?}");
    assert_ne!(status, "Safe", "the fixture leaks `q` on its non-null edge");
    let unguarded = "int w(int n) { struct c_q *q = c_make(n); int r; \
        if (!q) return 0; c_drop(q); q = c_make(n); \
        return q || q->cnt > 0; }";
    let (_, keys) = outcome(unguarded);
    assert!(keys.contains(&"unknown_alias:q".to_owned()), "{keys:?}");
}

/// Every case above, replayed and pinned by
/// `locks/access_path_position_residuals.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "access_path_position_residuals",
        "w",
        "access_path_position_residuals",
        &verdict_lock::canonical_contracts_sha256(&[(
            "access_path_position_residuals.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "an_address_keeps_every_custody_and_root_refusal",
                an_address_keeps_every_custody_and_root_refusal as fn(),
            ),
            (
                "an_address_through_a_nested_assignment_root_is_checked_against_the_state",
                an_address_through_a_nested_assignment_root_is_checked_against_the_state as fn(),
            ),
            (
                "an_address_of_a_member_at_a_borrowed_position_certifies",
                an_address_of_a_member_at_a_borrowed_position_certifies as fn(),
            ),
            (
                "an_arrow_through_an_address_and_an_address_comparison_read",
                an_arrow_through_an_address_and_an_address_comparison_read as fn(),
            ),
            (
                "an_operand_repeated_on_its_line_is_matched_inside_its_condition",
                an_operand_repeated_on_its_line_is_matched_inside_its_condition as fn(),
            ),
            (
                "an_anonymous_enumeration_member_is_a_scalar_only_inline_in_a_struct",
                an_anonymous_enumeration_member_is_a_scalar_only_inline_in_a_struct as fn(),
            ),
            (
                "a_connective_return_keeps_every_refusal_it_does_not_prove",
                a_connective_return_keeps_every_refusal_it_does_not_prove as fn(),
            ),
            (
                "a_scalar_connective_return_is_its_c_evaluation",
                a_scalar_connective_return_is_its_c_evaluation as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/access_path_position_residuals.verdicts.lock"
    ));
}

// ---------------------------------------------------------------- conformance boundary (W47-ACCESS-PATH-POSITION-RESIDUALS)

/// LLP64-safe synthetic contracts (`__SIZE_TYPE__`, no plain `long` at contract
/// positions, no `typedef enum`) for the W47-ACCESS-PATH-POSITION-RESIDUALS
/// fail-closed conformance controls.
const CONFORMANCE_CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn q_free(s: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(s, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn r_sink_int(v: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };";

/// LLP64-safe declarations using `__SIZE_TYPE__` (no plain `long`, no
/// `typedef enum`, no hosted headers).
const CONFORMANCE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
struct S { int a; struct S *p; };\n\
struct S *q_alloc(void);\n\
void q_free(struct S *s);\n\
void r_sink_int(int v);\n";

fn conformance_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "access_path_position_residuals_conformance.qcore".to_owned(),
        CONFORMANCE_CONTRACTS.to_owned(),
    )]))
    .expect("conformance contracts load")
}

fn conformance_safe(body: &str) -> bool {
    let source = format!("{CONFORMANCE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "f",
        &conformance_contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            true
        }
        UnrestrictedLegacyResult::Unsafe(_) | UnrestrictedLegacyResult::Unknown { .. } => false,
    }
}

/// Negative fail-closed control: a condition reading a member of a freed
/// pointer must never certify `Safe`.
#[test]
fn conformance_negative_condition_reading_freed_pointer_not_safe() {
    if !clang_available() {
        return;
    }
    let unguarded = "int f(void) { struct S *s = q_alloc(); q_free(s); if (s->a > 0) return 1; return 0; }";
    assert!(
        !conformance_safe(unguarded),
        "condition reading freed pointer (unguarded) must stay non-Safe"
    );
    let guarded = "int f(void) { struct S *s = q_alloc(); if (!s) return 0; q_free(s); if (s->a > 0) return 1; return 0; }";
    assert!(
        !conformance_safe(guarded),
        "condition reading freed pointer (guarded) must stay non-Safe"
    );
}

/// Negative fail-closed control: a return reading a member of a freed pointer
/// must never certify `Safe`.
#[test]
fn conformance_negative_return_reading_freed_pointer_not_safe() {
    if !clang_available() {
        return;
    }
    let body = "int f(void) { struct S *s = q_alloc(); if (!s) return 0; q_free(s); return s->a; }";
    assert!(
        !conformance_safe(body),
        "return reading freed pointer must stay non-Safe"
    );
}

/// Negative fail-closed control: pointer-arithmetic dereferences through a
/// cast in a return or condition must stay non-`Safe`.
#[test]
fn conformance_negative_pointer_arith_cast_deref_in_return_and_condition_not_safe() {
    if !clang_available() {
        return;
    }
    let ret_tracked = "int f(void) { struct S *p = q_alloc(); if (!p) return 0; return *(int *)((char *)p + 4); }";
    assert!(
        !conformance_safe(ret_tracked),
        "pointer-arithmetic deref in return on tracked pointer must stay non-Safe"
    );
    let ret_formal = "int f(struct S *p) { return *(int *)((char *)p + 4); }";
    assert!(
        !conformance_safe(ret_formal),
        "pointer-arithmetic deref in return on formal pointer must stay non-Safe"
    );
    let cond_formal = "int f(struct S *p) { if (*(int *)((char *)p + 4)) return 1; return 0; }";
    assert!(
        !conformance_safe(cond_formal),
        "pointer-arithmetic deref in condition must stay non-Safe"
    );
}

/// Negative fail-closed control: a side-effectful member assignment inside a
/// condition must stay non-`Safe`.
#[test]
fn conformance_negative_side_effectful_member_assignment_in_condition_not_safe() {
    if !clang_available() {
        return;
    }
    let body = "int f(struct S *s) { if ((s->a = 1) != 0) return 1; return 0; }";
    assert!(
        !conformance_safe(body),
        "side-effectful member assignment in condition must stay non-Safe"
    );
}

/// Negative fail-closed control: a custody-taking call actual that is a typed
/// place (`q_free(s->p)`) must stay non-`Safe`.
#[test]
fn conformance_negative_custody_taking_place_actual_not_safe() {
    if !clang_available() {
        return;
    }
    let body = "void f(struct S *s) { q_free(s->p); }";
    assert!(
        !conformance_safe(body),
        "custody-taking place actual must stay non-Safe"
    );
}

/// Positive control: clean typed scalar member reads in a condition, return,
/// and borrowed scalar call actual on an untracked formal `struct S *s`
/// certify `Safe`.
#[test]
fn conformance_positive_clean_typed_scalar_member_reads_certify_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "int f(struct S *s) { if (s->a > 0) return 1; return 0; }",
        "int f(struct S *s) { return s->a; }",
        "void f(struct S *s) { r_sink_int(s->a); }",
    ] {
        assert!(
            conformance_safe(body),
            "clean typed scalar member read must certify Safe: {body}"
        );
    }
}

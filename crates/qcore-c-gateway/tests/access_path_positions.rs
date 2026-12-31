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

//! Card W47-ACCESS-PATH-POSITIONS (gateway rule 10k) — the Clang-typed
//! access-path layer in condition operands, `return` expressions and call
//! actuals, each a fallback after the position's existing routes.
//!
//! Every test asserts the complete diagnostic vector of the entry with its
//! status. The fixtures use a generic `c_*` surface: `Safe` here is `Safe`
//! over synthetic trusted test assumptions and promotes nothing.
//!
//! Integration FQ6 migrated the suite to
//! `locks/access_path_positions.verdicts.lock`: every case is replayed through
//! `outcome` by `verdict_lock_matches` (the FL-05 replay pattern).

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
extern fn c_drop(b: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(b, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_use(v: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_peek(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(l);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_forget(l: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(l, nonnull);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef enum { C_OFF, C_ON } c_mode; \
typedef union c_u { int x; float f; } c_u; \
struct c_leaf { int weight; char *name; c_mode mode; }; \
struct c_item { int count; struct c_leaf *leaf; struct c_leaf cells[4]; }; \
struct c_box { int flag; struct c_item *item; struct c_item *items; c_u *hidden; c_mode mode; }; \
struct c_box *c_make(int n); \
void c_drop(void *b); \
void c_use(int v); \
void c_look(struct c_item *p); \
void c_peek(struct c_leaf *l); \
void c_forget(struct c_leaf *l); \
int c_count(struct c_box *b); \
int c_other(int v);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "access_path_positions.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent access-path-positions test: {reason}");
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
/// The analysis helper every case of this suite goes through; it reports each
/// case to `verdict_lock_matches`'s replay (a no-op elsewhere).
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

const RETURN: &str =
    "unsupported:unmodeled call, aggregate or indirect access in return expression";
const GATE: &str = "unsupported:indirect memory access is outside the resource projection";

/// Each controlling position reads a typed operand the lexical routes
/// refuse (an indexed embedded record through an untracked formal).
#[test]
fn a_typed_operand_certifies_in_every_controlling_position() {
    if !clang_available() {
        return;
    }
    for body in [
        "int w(struct c_box *b, int i) { if (b->items[i].count > 1) return 1; return 0; }",
        "int w(struct c_box *b, int i) { while (b->items[i].count > 1) i++; return i; }",
        "int w(struct c_box *b, int i) { do { i++; } while (b->items[i].count > 1); return i; }",
        "int w(struct c_box *b, int i) { for (i = 0; i < b->items[i].count; i++) {} return i; }",
        "int w(struct c_box *b, int i) { switch (b->items[i].count) { case 1: return 1; } return 0; }",
        "int w(struct c_box *b, int i) { if (b->items[i].leaf == 0 || !b->items[i].leaf->weight) return 1; return 0; }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
}

/// `p && p->x`: the right operand is evaluated only on the edge where the
/// existing null branch refined `p` non-null, so its obligation discharges.
/// `p || p->x` evaluates it only where `p` is null, so it refuses. The typed
/// operand on an untracked formal makes the lexical whole-condition routes
/// refuse, so the desugared plan decides.
#[test]
fn a_short_circuit_scopes_each_operand_obligation() {
    if !clang_available() {
        return;
    }
    // The member index keeps the condition out of the whole-condition read,
    // so the desugared plan decides.
    let guarded = "int w(int n, struct c_box *x) { struct c_box *b = c_make(n); int r = 0; \
        if (b && b->flag && x->items[x->flag].count) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(guarded), safe());
    let member_index = "int w(int n, struct c_box *x) { struct c_box *b = c_make(n); int r = 0; \
        if (b || b->flag || x->items[x->flag].count) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(member_index), unknown(&["unknown_alias:b"]));
    // Re-pinned after W44-CHAIN-SUBSCRIPT (Safe -> Unknown): a scalar index is
    // now a lexical chain step, so the whole condition is one typed read,
    // which keeps every base's obligation at the header, as it always did for
    // `b && b->flag` alone. A precision loss, fail-closed.
    let whole = "int w(int n, struct c_box *x, int i) { struct c_box *b = c_make(n); int r = 0; \
        if (b && b->flag && x->items[i].count) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(whole), unknown(&["unknown_alias:b"]));
    let unguarded = "int w(int n, struct c_box *x, int i) { struct c_box *b = c_make(n); int r = 0; \
        if (b || b->flag || x->items[i].count) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(unguarded), unknown(&["unknown_alias:b"]));
}

/// `c ? p->x : q->x`: each arm's obligation applies only on its own edge,
/// so a guarded `p` discharges and an unguarded `q` alone refuses.
#[test]
fn a_conditional_operator_scopes_each_arm() {
    if !clang_available() {
        return;
    }
    let one = "int w(int n, int c, struct c_box *x, int i) { \
        struct c_box *p = c_make(n); struct c_box *q = c_make(n); int r = 0; \
        if (!p) { if (q) c_drop(q); return 0; } \
        if ((c ? p->flag : q->flag) && x->items[i].count) r = 1; \
        c_drop(p); if (q) c_drop(q); return r; }";
    assert_eq!(outcome(one), unknown(&["unknown_alias:q"]));
    let both = "int w(int n, int c, struct c_box *x, int i) { \
        struct c_box *p = c_make(n); struct c_box *q = c_make(n); int r = 0; \
        if (!p) { if (q) c_drop(q); return 0; } if (!q) { c_drop(p); return 0; } \
        if ((c ? p->flag : q->flag) && x->items[i].count) r = 1; \
        c_drop(p); c_drop(q); return r; }";
    assert_eq!(outcome(both), safe());
}

/// P2's refusals hold in a condition: a typedef-hidden union, a call inside
/// the path, a union behind a cast, and a mixed path under a tracked root.
#[test]
fn a_condition_keeps_every_path_refusal() {
    if !clang_available() {
        return;
    }
    // Card CG13 flip (rule 10w): a scalar read through the typedef-hidden
    // union, bare or behind a scalar cast, is a custody-neutral condition
    // operand. BEFORE: both refused (BRANCH).
    for body in [
        "int w(struct c_box *b) { if (b->hidden->x) return 1; return 0; }",
        "int w(struct c_box *b, int i) { if (b->items[i].count > (int)b->hidden->f) return 1; return 0; }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
    assert_eq!(
        outcome(
            "int w(struct c_box *b, int i) { if (b->items[c_count(b)].count) return 1; return 0; }"
        ),
        // Re-pinned deliberately by AG3-CONDITION-RETURN-CALLS (gateway rule 63) (2): the refusal names the
        // uncontracted callee; still Unknown.
        unknown(&["unsupported:call to uncontracted function `c_count` in branch condition"])
    );
    // Card CG10 (rule 10t): the tracked mixed path is now read, and its
    // `b->items` link, which no admitted store bound, refuses at the flow.
    let tracked = "int w(int n) { struct c_box *b = c_make(n); int r = 0; \
        if (b && b->items[0].count) r = 1; if (b) c_drop(b); return r; }";
    let (status, keys) = outcome(tracked);
    assert_eq!(status, "Unknown");
    // Re-pinned after W44-CHAIN-SUBSCRIPT: the whole-condition read refuses at
    // the root it does not see guarded, before the link.
    assert_eq!(keys, ["unknown_alias:b"], "{keys:?}");
    let member_index = "int w(int n) { struct c_box *b = c_make(n); int r = 0; \
        if (b && b->items[b->flag].count) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(member_index), unknown(&["unknown_alias:b->items"]));
}

/// One `NAME = PATH` operand is P2's borrowed read, then the null branch on
/// `NAME`.
///
/// Re-pinned by card K5-LOCAL-ORIGIN-ALIASES (gateway rule 77, clauses (1),
/// (2) and (3); argument in `docs/reports/r34-k-repair/README.md`). BEFORE:
/// `Unknown ["unknown_alias:it"]`, rule 10b's identity refusal, which rule 77
/// amends. Here `root(b)`, `auto(it)`, `writes(it) = {load(b->item)}` and
/// `uses(it) = {nullTest}`, so `it ∈ borrowed_path`; the tested binding has
/// `targets(it) = ∅ ∧ derivation(it) = identity ∧ ¬widened`, so the guard is
/// `Refined`.
///
/// Near-miss: `Address ∈ uses(it)` (`&it`) gives `decide(Local, Address) =
/// Withhold`, so `it ∉ borrowed_path` and rule 10b's arm keeps the refusal
/// (the other leaf is the `&it` initialiser's own).
#[test]
fn an_assignment_operand_is_a_borrowed_read_then_the_null_branch() {
    if !clang_available() {
        return;
    }
    let body =
        "int w(struct c_box *b) { struct c_item *it; if (!(it = b->item)) return 0; return 1; }";
    assert_eq!(outcome(body), safe());
    let addressed = "int w(struct c_box *b) { struct c_item *it; struct c_item **at = &it; \
        if (!(it = b->item)) return 0; return at != 0; }";
    assert_eq!(
        outcome(addressed),
        unknown(&[
            "unknown_alias:it",
            "unsupported:unsupported assignment expression"
        ])
    );
}

#[test]
fn a_typed_return_certifies_and_hands_nothing_back() {
    if !clang_available() {
        return;
    }
    for body in [
        "struct c_item *w(struct c_box *b) { return b->item; }",
        "char *w(struct c_box *b) { return b->item->leaf->name; }",
        "int w(struct c_box *b, int i) { return b->items[i].count; }",
        "char *w(struct c_item *it) { return it->cells[0].name; }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
}

/// A released root is never read through: the scalar chain refuses, and a
/// pointer read from a root the body binds refuses outright.
#[test]
fn a_return_through_a_released_or_tracked_root_is_not_safe() {
    if !clang_available() {
        return;
    }
    let scalar = "int w(int n) { struct c_box *b = c_make(n); if (!b) return 0; c_drop(b); \
        return b->item->count; }";
    let (status, keys) = outcome(scalar);
    assert_ne!(status, "Safe");
    assert!(keys.contains(&"unknown_alias:b".to_owned()), "{keys:?}");
    for body in [
        "struct c_item *w(int n) { struct c_box *b = c_make(n); if (!b) return 0; c_drop(b); return b->item; }",
        "struct c_item *w(int n) { struct c_box *b = c_make(n); if (!b) return 0; return b->item; }",
    ] {
        // The second body also leaks `b` (a provisional `Unsafe` from the
        // leak check, not from this route): either way never `Safe`, and the
        // return keeps its refusal.
        let (status, keys) = outcome(body);
        assert_ne!(status, "Safe", "{body}");
        assert!(keys.contains(&RETURN.to_owned()), "{body}: {keys:?}");
    }
}

/// An array member returned by decay is an interior address (rule 5j): a
/// derived result this route never answers.
#[test]
fn an_interior_address_return_refuses() {
    if !clang_available() {
        return;
    }
    let body = "struct c_leaf *w(struct c_item *it) { return it->cells; }";
    assert_eq!(outcome(body).0, "Unknown");
}

#[test]
fn a_typed_actual_at_a_borrowed_position_certifies() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(struct c_box *b, int i) { c_use(b->items[i].count); }",
        "void w(struct c_box *b, int i) { c_use(b->items[i].leaf->weight + 1); }",
        "void w(struct c_box *b, int i) { c_peek(b->items[i].leaf); }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
}

/// A custody-taking position keeps the refusal, and so does an uncontracted
/// callee and a pointer read from a root the body binds.
#[test]
fn a_typed_actual_at_a_custody_position_or_uncontracted_callee_refuses() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(struct c_box *b, int i) { c_forget(b->items[i].leaf); }",
        "void w(struct c_box *b) { c_drop(b->item->leaf); }",
    ] {
        assert_eq!(outcome(body), unknown(&[GATE]), "{body}");
    }
    let uncontracted =
        "int w(struct c_box *b, int i) { int v; v = c_other(b->items[i].count); return v; }";
    assert_eq!(outcome(uncontracted).0, "Unknown");
    let tracked = "void w(int n) { struct c_box *b = c_make(n); if (!b) return; \
        c_peek(b->items[0].leaf); c_drop(b); }";
    // Card CG10-BOUND-UNTRACKED-ROOTS (rule 11d): the pointer read on a
    // root the closure binds is now left to the flow, which reads it only
    // as untracked; a tracked root keeps the refusal there (rule 10k(3)'s
    // pointer-actual premise is not relaxed). BEFORE: the gate's refusal.
    let (status, keys) = outcome(tracked);
    assert_eq!(status, "Unknown");
    assert!(keys.contains(&"unknown_alias:b".to_owned()), "{keys:?}");
}

/// A typedef redeclared as C11 permits (librdkafka declares `rd_kafka_Node_t`
/// in `rdkafka.h` and again with its body in `rdkafka_aux.h`): with one
/// declaration an older lexical route admits the getter; with two it falls
/// to the typed reader. Through the `const` pointee `node->host` is a
/// `char *const` value, which the typed reader refused until
/// W47-TYPED-CONST-POINTER-VALUE (rule 10m) erased that top-level `const`
/// (W47-TYPED-ROOT-DECLARATION-READER had measured the declaration premise
/// granted; see `typed_root_declarations.rs`'s
/// `the_redeclared_typedef_control_certifies_with_its_const_pointee`). Renamed
/// from `a_redeclared_typedef_formal_keeps_the_pointer_return_refusal`, whose
/// cause rule 10m removed; the pointer-return refusals it guarded are pinned
/// by `a_return_through_a_released_or_tracked_root_is_not_safe` and by
/// `typed_const_pointer_value.rs`.
#[test]
fn a_redeclared_typedef_formal_reads_its_const_pointer_return() {
    if !clang_available() {
        return;
    }
    let once = "typedef struct g_s g_t; struct g_s { char *host; }; \
        const char *w(const g_t *node) { return node->host; }";
    assert_eq!(outcome(once), safe());
    let twice = "typedef struct g_s g_t; typedef struct g_s { char *host; } g_t; \
        const char *w(const g_t *node) { return node->host; }";
    assert_eq!(outcome(twice), safe());
}

/// Step B, the owner-aware enum arm: an anonymous enum typedef member is a
/// scalar in a condition, a store and a short-circuit operand under a tracked
/// guard; a typedef-hidden union beside it keeps its refusal.
#[test]
fn an_enumeration_member_is_a_scalar_on_positive_evidence() {
    if !clang_available() {
        return;
    }
    for body in [
        "int w(struct c_box *b) { if (b->mode == C_ON) return 1; return 0; }",
        "void w(struct c_box *b) { b->mode = C_OFF; b->item->leaf->mode = C_ON; }",
        "int w(struct c_box *b) { switch (b->mode) { case C_ON: return 1; default: return 0; } }",
    ] {
        assert_eq!(outcome(body), safe(), "{body}");
    }
    let guarded = "int w(int n) { struct c_box *b = c_make(n); int r = 0; \
        if (b && b->mode == C_ON) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(guarded), safe());
    let unguarded = "int w(int n) { struct c_box *b = c_make(n); int r = 0; \
        if (b || b->mode == C_ON) r = 1; if (b) c_drop(b); return r; }";
    assert_eq!(outcome(unguarded), unknown(&["unknown_alias:b"]));
    // Card CG13 flip (rule 10w): the typedef-hidden union beside it is read
    // too. BEFORE: refused (BRANCH).
    assert_eq!(
        outcome(
            "int w(struct c_box *b) { if (b->mode == C_ON && b->hidden->x) return 1; return 0; }"
        ),
        safe()
    );
}

/// Card K6-RETURN-IDENTITY-CAST (rule 10k (2), rule 12h (3)): an
/// identity-preserving cast of a returned pointer load (`rd_list_elem`'s
/// `return (void *)rl->rl_elems[idx];`, a qualifier conversion; a typed or
/// byte view) is read as the load, whose uncast spelling is decided.
/// BEFORE: each cast return kept the return refusal.
#[test]
fn an_identity_cast_of_a_returned_load_certifies() {
    if !clang_available() {
        return;
    }
    let list = "struct c_list { void **elems; int cnt; struct c_leaf **leaves; }; ";
    for body in [
        "void *w(const struct c_list *l, int i) { if (i < l->cnt) return (void *)l->elems[i]; return 0; }",
        "void *w(const struct c_list *l, int i) { return l->elems[i]; }",
        "struct c_leaf *w(struct c_list *l, int i) { return (struct c_leaf *)l->elems[i]; }",
        "char *w(struct c_list *l, int i) { return (char *)l->leaves[i]; }",
        "const struct c_leaf *w(struct c_list *l, int i) { return (const struct c_leaf *)l->leaves[i]; }",
    ] {
        let body = format!("{list}{body}");
        assert_eq!(outcome(&body), safe(), "{body}");
    }
    // `rd_list_elem` as the K6 re-census read it (rdlist.c:328, the unit's
    // `-E -P` spelling, K6-DIRECT-POSITION-ACCESS `probes/probes5.txt`).
    // Without its `likely` guard the cast return certifies. With it, `rl`
    // inside the `__builtin_expect` actual was bound by rule 5b's closure,
    // which refused the cast and the uncast return identically. Card FQ-24
    // (K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b) reads a literal-hint
    // `__builtin_expect(E, K)` as `E` (`a_literal_wrapper_reads_as_its_operand`),
    // so the guard binds `rl` exactly as `!!(idx < rl->rl_cnt)` does and both
    // returns certify as the unguarded control does (integration fix FQ6;
    // BEFORE: `unknown(&[RETURN])`).
    let rd_list = "typedef struct rd_list_s { int rl_size; int rl_cnt; void **rl_elems; \
        int rl_flags; } rd_list_t; ";
    let unguarded = format!(
        "{rd_list}void *w(const rd_list_t *rl, int idx) {{ if (idx < rl->rl_cnt) \
         return (void *)rl->rl_elems[idx]; return ((void *)0); }}"
    );
    assert_eq!(outcome(&unguarded), safe(), "{unguarded}");
    for returned in ["(void *)rl->rl_elems[idx]", "rl->rl_elems[idx]"] {
        let likely = format!(
            "{rd_list}void *w(const rd_list_t *rl, int idx) {{ \
             if (__builtin_expect(!!(idx < rl->rl_cnt), 1)) return {returned}; \
             return ((void *)0); }}"
        );
        assert_eq!(outcome(&likely), safe(), "{likely}");
    }
}

/// The negative controls: a released root is never read through the cast,
/// and a function-pointer, function/object, integer-to-pointer or punned
/// conversion keeps the return refusal.
#[test]
fn a_non_identity_cast_or_a_released_root_keeps_the_return_refusal() {
    if !clang_available() {
        return;
    }
    let list = "typedef void (*c_fn)(void); struct c_list { void **elems; __INTPTR_TYPE__ *nums; \
        c_fn *fns; struct c_leaf **leaves; }; ";
    let released = format!(
        "{list}void *w(int n) {{ struct c_list *l = (struct c_list *)c_make(n); \
         if (!l) return 0; c_drop(l); return (void *)l->elems[0]; }}"
    );
    let (status, keys) = outcome(&released);
    assert_ne!(status, "Safe", "{keys:?}");
    for body in [
        "void *w(struct c_list *l, int i) { return (void *)l->nums[i]; }",
        "c_fn w(struct c_list *l, int i) { return (c_fn)l->fns[i]; }",
        "void *w(struct c_list *l, int i) { return (void *)l->fns[i]; }",
        "struct c_item *w(struct c_list *l, int i) { return (struct c_item *)l->leaves[i]; }",
    ] {
        let body = format!("{list}{body}");
        let (status, keys) = outcome(&body);
        assert_eq!(status, "Unknown", "{body}: {keys:?}");
        assert!(keys.contains(&RETURN.to_owned()), "{body}: {keys:?}");
    }
}

/// Every case above, replayed through `outcome` and pinned by
/// `locks/access_path_positions.verdicts.lock` (verdict, complete diagnostic
/// vector, source and contract digests). The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("access_path_positions.qcore", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "access_path_positions",
        "w",
        "access_path_positions",
        &contracts_sha,
        &[
            (
                "a_typed_operand_certifies_in_every_controlling_position",
                a_typed_operand_certifies_in_every_controlling_position as fn(),
            ),
            (
                "a_short_circuit_scopes_each_operand_obligation",
                a_short_circuit_scopes_each_operand_obligation as fn(),
            ),
            (
                "a_conditional_operator_scopes_each_arm",
                a_conditional_operator_scopes_each_arm as fn(),
            ),
            (
                "a_condition_keeps_every_path_refusal",
                a_condition_keeps_every_path_refusal as fn(),
            ),
            (
                "an_assignment_operand_is_a_borrowed_read_then_the_null_branch",
                an_assignment_operand_is_a_borrowed_read_then_the_null_branch as fn(),
            ),
            (
                "a_typed_return_certifies_and_hands_nothing_back",
                a_typed_return_certifies_and_hands_nothing_back as fn(),
            ),
            (
                "a_return_through_a_released_or_tracked_root_is_not_safe",
                a_return_through_a_released_or_tracked_root_is_not_safe as fn(),
            ),
            (
                "an_interior_address_return_refuses",
                an_interior_address_return_refuses as fn(),
            ),
            (
                "a_typed_actual_at_a_borrowed_position_certifies",
                a_typed_actual_at_a_borrowed_position_certifies as fn(),
            ),
            (
                "a_typed_actual_at_a_custody_position_or_uncontracted_callee_refuses",
                a_typed_actual_at_a_custody_position_or_uncontracted_callee_refuses as fn(),
            ),
            (
                "a_redeclared_typedef_formal_reads_its_const_pointer_return",
                a_redeclared_typedef_formal_reads_its_const_pointer_return as fn(),
            ),
            (
                "an_enumeration_member_is_a_scalar_on_positive_evidence",
                an_enumeration_member_is_a_scalar_on_positive_evidence as fn(),
            ),
            (
                "an_identity_cast_of_a_returned_load_certifies",
                an_identity_cast_of_a_returned_load_certifies as fn(),
            ),
            (
                "a_non_identity_cast_or_a_released_root_keeps_the_return_refusal",
                a_non_identity_cast_or_a_released_root_keeps_the_return_refusal as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/access_path_positions.verdicts.lock"));
}

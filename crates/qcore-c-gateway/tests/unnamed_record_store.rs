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

//! Card **DECLARED-MEMBER-STORE-UNNAMED-RECORD**: storing an unnamed member
//! record (`dst->a = src->a;`, `rko_reply->rko_u.offset_commit = ...`) resolves
//! the inline `RecordDecl` via its `MemberExpr`'s `referencedMemberDecl`, so an
//! unnamed record without a declared counter or protocol cell does not undecide
//! the body's counts, while one that holds a declared counter or protocol cell
//! (directly or transitively) stays `Unknown`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

const DECLARATIONS: &str = "\
void x_look(void *p); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct x_cfg { \
    struct { int is_read_only; int is_default; int is_sensitive; } a; \
    struct { int v; } m1, m2; \
    union { \
        struct { int err; int count; } offset_commit; \
        int raw; \
    } rko_u; \
    struct { int x; } arr[2]; \
    union { int p; int q; } u; \
    struct { int users; } bad_users; \
    struct { struct { int users; } inner; } bad_nested; \
    struct { struct x_task task; } bad_task; \
    union { int users; int other; } bad_union; \
    struct { int users; } bad_arr[2]; \
    struct { struct x_chan ch; } bad_chan; \
    struct { union { struct x_chan ch; } inner; } bad_nested_chan; \
    struct { int *p; } ptr_bearing; \
    struct { int x; } *ptr; \
};";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "unnamed_record_store.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent unnamed-record-store test: {reason}");
            false
        }
    }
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

fn outcome(statement: &str) -> (&'static str, Vec<String>) {
    let source = format!(
        "{DECLARATIONS}\n\
         int w(struct x_cfg *dst, struct x_cfg *src, struct x_task *t) {{ {statement} return 0; }}"
    );
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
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

fn mentions(keys: &[String], text: &str) -> bool {
    keys.iter().any(|key| key.contains(text))
}

#[test]
fn unnamed_member_record_without_declared_field_stays_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->a = src->a;",
        "(dst->a) = src->a;",
        "dst->m2 = src->m1;",
        "dst->rko_u.offset_commit = src->rko_u.offset_commit;",
        "dst->rko_u = src->rko_u;",
        "dst->arr[0] = src->arr[1];",
        "dst->u = src->u;",
        "t->users++; dst->a = src->a; t->users--;",
        "t->users++; dst->rko_u.offset_commit = src->rko_u.offset_commit; t->users--;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Safe" || !keys.is_empty()).then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_declared_counter_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->bad_users = src->bad_users;",
        "(dst->bad_users) = src->bad_users;",
        "dst->bad_nested = src->bad_nested;",
        "dst->bad_task = src->bad_task;",
        "dst->bad_union = src->bad_union;",
        "dst->bad_arr[0] = src->bad_arr[1];",
        "*dst->ptr = *src->ptr;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Unknown" || !mentions(&keys, "may overwrite a counter"))
                .then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_declared_cell_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->bad_chan = src->bad_chan;",
        "dst->bad_nested_chan = src->bad_nested_chan;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Unknown" || !mentions(&keys, "(descriptor-cell-undecided)"))
                .then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_pointer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome("dst->ptr_bearing = src->ptr_bearing;");
    assert_eq!(status, "Unknown", "{keys:?}");
    assert!(
        !mentions(&keys, "may overwrite a counter")
            && !mentions(&keys, "(descriptor-cell-undecided)"),
        "pointer-bearing unnamed record is refused by CG14, not counter/cell store_reaches: {keys:?}"
    );
}

#[test]
fn unnamed_member_record_address_handed_to_callee_stays_sound() {
    if !clang_available() {
        return;
    }
    let (_, plain_keys) = outcome("x_look(&dst->a);");
    assert!(
        !mentions(&plain_keys, "argument 1 of x_look"),
        "plain unnamed member should not trigger declared_member_fill: {plain_keys:?}"
    );
    for stmt in ["x_look(&dst->bad_users);", "x_look(&dst->bad_chan);"] {
        let (status, keys) = outcome(stmt);
        assert_eq!(status, "Unknown", "{stmt}: {keys:?}");
        assert!(
            mentions(&keys, "argument 1 of x_look"),
            "{stmt} should trigger declared_member_fill: {keys:?}"
        );
    }
}

fn outcome_custom(source: &str) -> (&'static str, Vec<String>) {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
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

/// Card **DECLARED-MEMBER-UNREAD-POINTEE**: positive `Safe` controls for
/// unnamed record pointees without declared fields and opaque/incomplete
/// record pointers (`struct cfl_arena *`, `OPENSSL_STACK *`, `EVP_MD *`)
/// distinct from complete declared records.
#[test]
fn unread_pointee_safe_controls() {
    if !clang_available() {
        return;
    }
    const EXTRA: &str = "\
#define CIRCLEQ_HEAD(name, type) struct name { struct type *cqh_first; struct type *cqh_last; }\n\
struct cfl_arena;\n\
typedef struct stack_st OPENSSL_STACK;\n\
typedef const struct evp_md_st EVP_MD;\n\
struct x_alloc { void *allocator_data; };\n\
struct x_elem { int v; };\n\
struct x_broker {\n\
    struct { int fd; } *handlers;\n\
    CIRCLEQ_HEAD(, x_elem) head;\n\
};\n";

    let safe_bodies = [
        // Pointer to unnamed struct without declared member.
        "int w(struct x_broker *b, struct x_task *t) { \
         t->users++; x_look(b->handlers); t->users--; return 0; }",
        "int w(struct x_broker *b) { void *v = b->handlers; (void)v; return 0; }",
        // Macro-expanded CIRCLEQ unnamed struct head pointer conversion.
        "int w(struct x_broker *b) { void *v = (void *)&b->head; (void)v; return 0; }",
        // Parameter pointer to unnamed struct without declared member.
        "int w(struct { int x; } *lp) { x_look(lp); void *v = lp; (void)v; return 0; }",
        // Opaque `struct cfl_arena *` handed to callee or stored in `void *`.
        "int w(struct cfl_arena *arena, struct x_alloc *a, struct x_task *t) { \
         t->users++; x_look(arena); a->allocator_data = arena; t->users--; return 0; }",
        // Opaque typedef `OPENSSL_STACK *` handed to callee or converted to `void *`.
        "int w(OPENSSL_STACK *st, struct x_task *t) { \
         t->users++; x_look(st); void *v = st; (void)v; t->users--; return 0; }",
        // Const opaque typedef `const EVP_MD *`.
        "int w(const EVP_MD *md) { const void *v = md; (void)v; return 0; }",
    ];

    let wrong: Vec<String> = safe_bodies
        .iter()
        .filter_map(|body| {
            let source = format!("{DECLARATIONS}\n{EXTRA}\n{body}");
            let (status, keys) = outcome_custom(&source);
            (status != "Safe" || !keys.is_empty()).then(|| format!("{body}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Card **DECLARED-MEMBER-UNREAD-POINTEE**: negative fail-closed `Unknown`
/// controls for unnamed record pointees holding declared counters/cells,
/// `void *` conversions of declared or enclosing records, casts to opaque
/// types, and incomplete declared records.
#[test]
fn unread_pointee_fail_closed_controls() {
    if !clang_available() {
        return;
    }
    const EXTRA: &str = "\
struct cfl_arena;\n\
struct x_hold { struct x_task in; };\n\
struct x_bad_broker {\n\
    struct { int users; } *bad_counter;\n\
    struct { struct x_chan ch; } *bad_chan;\n\
};\n";

    let refused_with_decls: &[(&str, &str)] = &[
        // Unnamed record pointer holding a declared counter.
        (
            "int w(struct x_bad_broker *b) { x_look(b->bad_counter); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_bad_broker *b) { void *v = b->bad_counter; *(int *)v = 0; return 0; }",
            " seen as ",
        ),
        // Unnamed record pointer holding a declared cell.
        (
            "int w(struct x_bad_broker *b) { x_look(b->bad_chan); return 0; }",
            "(descriptor-cell-undecided)",
        ),
        (
            "int w(struct x_bad_broker *b) { void *v = b->bad_chan; *(int *)v = 0; return 0; }",
            "(descriptor-cell-undecided)",
        ),
        // Parameter pointer to unnamed struct holding counter / cell.
        (
            "int w(struct { int users; } *lp) { x_look(lp); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct { struct x_chan ch; } *lp) { void *v = lp; *(int *)v = 0; return 0; }",
            "(descriptor-cell-undecided)",
        ),
        // `void *` conversion of declared record or enclosing struct.
        (
            "int w(struct x_task *t) { void *v = t; *(int *)v = 0; return 0; }",
            " seen as ",
        ),
        (
            "int w(struct x_hold *h) { void *v = h; *(int *)v = 0; return 0; }",
            " seen as ",
        ),
        // Casting declared record to opaque record pointer stays refused.
        (
            "int w(struct x_task *t) { struct cfl_arena *a = (struct cfl_arena *)t; (void)a; return 0; }",
            " seen as ",
        ),
    ];

    let mut wrong = Vec::new();
    for (body, expected_diag) in refused_with_decls {
        let source = format!("{DECLARATIONS}\n{EXTRA}\n{body}");
        let (status, keys) = outcome_custom(&source);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{body}: {status} {keys:?} (expected `{expected_diag}`)"
            ));
        }
    }

    // Standalone TUs where the declared record itself is incomplete/opaque or
    // the counter contract takes `void *` must stay fail-closed (`Unknown`).
    let standalone_refused: &[(&str, &str)] = &[
        (
            "void x_look(void *p); struct x_task; void x_use(struct x_task *t); \
             int w(struct x_task *t) { x_look(t); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "void x_look(void *p); struct x_task; void x_use(struct x_task *t); \
             int w(struct x_task *t) { void *v = t; *(int *)v = 0; return 0; }",
            " seen as ",
        ),
        (
            "void x_look(void *p); struct x_chan; void x_cells(struct x_chan *c); \
             int w(struct x_chan *c) { x_look(c); return 0; }",
            "(descriptor-cell-undecided)",
        ),
        (
            "void x_look(void *p); struct cfl_arena; void x_use(void *t); \
             int w(struct cfl_arena *arena) { x_look(arena); return 0; }",
            "argument 1 of x_look",
        ),
    ];

    for (source, expected_diag) in standalone_refused {
        let (status, keys) = outcome_custom(source);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{source}: {status} {keys:?} (expected `{expected_diag}`)"
            ));
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

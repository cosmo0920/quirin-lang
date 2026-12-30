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

//! Card **DECLARED-MEMBER-UNREAD-POINTEE** (gateway rules 10e and 38c amended):
//! pointers to complete unnamed records are resolved from Clang's printed place
//! or the member's own `FieldDecl`, while opaque (undefined-in-unit) records
//! and ambiguous macro-colliding unnamed records remain fail-closed (`Unknown`).
//!
//! All fixture types use `__SIZE_TYPE__` (never plain `long`) for LLP64 safety.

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
extern fn x_fill(p: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(p, nonnull); };\n\
extern fn x_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_read(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

// LLP64-safe: size_t is spelled `__SIZE_TYPE__`, never plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; \
void *x_fill(void *p, int c, x_size n); \
void x_look(void *p); \
void x_read(const void *p); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct cfl_arena; \
typedef struct stack_st OPENSSL_STACK; \
struct x_elem { int id; };\n\
typedef struct { int fd; int events; } x_handler_t;\n\
typedef union { int a; int b; } x_plain_union_t;\n\
#define TWO_GLOBALS extern struct { int a; } *glob_a; extern struct { int users; } *glob_b;\n\
TWO_GLOBALS\n\
#define CIRCLEQ_HEAD(name, type) struct name { struct type *cqh_first; struct type *cqh_last; }\n\
#define TWO_LOCAL struct { int a; } *loc_a = 0; struct { int users; } *loc_b = 0;\n\
#define TWO_FIELDS struct { int a; } *mf_a; struct { int users; } *mf_b;\n\
struct x_cluster { \
    struct { int fd; int events; } *handlers; \
    struct { int users; } *bad_handlers; \
    struct { struct { int users; } inner; } *bad_nested; \
    struct { struct x_task t; } *bad_task; \
    struct { struct x_chan ch; } *bad_chan; \
    union { int a; int b; } *plain_union; \
    union { int users; int raw; } *bad_union; \
    CIRCLEQ_HEAD(, x_elem) toppars; \
    TWO_FIELDS \
};";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "declared_member_pointee.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent declared-member-pointee test: {reason}");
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

fn outcome(function_def: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{function_def}");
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
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn mentions(keys: &[String], text: &str) -> bool {
    keys.iter().any(|key| key.contains(text))
}

#[test]
fn clean_unnamed_record_pointees_stay_safe() {
    if !clang_available() {
        return;
    }
    // Complete unnamed records named through a typedef or const opaque reader
    // discharge end-to-end as Safe without tripping declared-member refusals.
    let safe_cases = [
        "int w(x_handler_t *h) { x_look(h); return 0; }",
        "int w(x_handler_t *h) { x_fill(h, 0, sizeof(*h)); return 0; }",
        "int w(x_handler_t *h) { void *u = h; (void)u; return 0; }",
        "int w(x_plain_union_t *u) { x_look(u); return 0; }",
        "int w(x_handler_t *h, struct x_task *t) { t->users++; x_look(h); t->users--; return 0; }",
        // Const opaque pointer handed to a const-taking reader stays Safe.
        "int w(const struct cfl_arena *arena) { x_read(arena); return 0; }",
    ];
    let mut wrong: Vec<String> = safe_cases
        .iter()
        .filter_map(|def| {
            let (status, keys) = outcome(def);
            (status != "Safe" || !keys.is_empty()).then(|| format!("{def}: {status} {keys:?}"))
        })
        .collect();
    // Inline unnamed struct/union member pointers resolved via FieldDecl or
    // printed place must NOT produce declared-member counter/cell undecided
    // diagnostics (contrast with `bad_handlers` / `bad_union` / `mf_b`).
    let no_declared_member_refusal = [
        "int w(struct x_cluster *cl) { x_look(cl->handlers); return 0; }",
        "int w(struct x_cluster *cl) { x_fill(cl->handlers, 0, sizeof(*cl->handlers)); return 0; }",
        "int w(struct x_cluster *cl) { x_fill(&cl->handlers[0], 0, sizeof(cl->handlers[0])); return 0; }",
        "int w(struct x_cluster *cl) { void *u = cl->handlers; (void)u; return 0; }",
        "int w(struct x_cluster *cl) { x_look(cl->plain_union); return 0; }",
        "int w(struct x_cluster *cl) { void *u = &cl->toppars; (void)u; return 0; }",
        "int w(struct x_cluster *cl) { x_look(cl->mf_a); return 0; }",
    ];
    for def in no_declared_member_refusal {
        let (_status, keys) = outcome(def);
        if mentions(&keys, "counted users undecided")
            || mentions(&keys, "descriptor-cell-undecided")
            || mentions(&keys, " seen as ")
        {
            wrong.push(format!(
                "{def}: unexpected declared-member refusal {keys:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_record_pointees_holding_declared_member_stay_unknown() {
    if !clang_available() {
        return;
    }
    let fill_cases = [
        (
            "int w(struct x_cluster *cl) { x_look(cl->bad_handlers); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_cluster *cl) { x_fill(&cl->bad_handlers[0], 0, sizeof(cl->bad_handlers[0])); return 0; }",
            "argument 1 of x_fill",
        ),
        (
            "int w(struct x_cluster *cl) { x_look(cl->bad_nested); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_cluster *cl) { x_look(cl->bad_task); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_cluster *cl) { x_look(cl->bad_union); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_cluster *cl) { x_look(cl->mf_b); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct { int users; } *p) { x_look(p); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct x_cluster *cl) { x_look(cl->bad_chan); return 0; }",
            "(descriptor-cell-undecided)",
        ),
    ];
    let mut wrong = Vec::new();
    for (def, expected_diag) in fill_cases {
        let (status, keys) = outcome(def);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{def}: expected Unknown with `{expected_diag}`, got {status} {keys:?}"
            ));
        }
    }
    let view_cases = [
        (
            "int w(struct x_cluster *cl) { void *u = cl->bad_handlers; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(struct x_cluster *cl) { void *u = cl->bad_nested; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(struct x_cluster *cl) { void *u = cl->bad_union; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(void) { struct { int users; } loc; void *u = &loc; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(struct { int users; } *p) { void *u = p; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(struct x_cluster *cl) { void *u = cl->bad_chan; (void)u; return 0; }",
            "(descriptor-cell-undecided)",
        ),
    ];
    for (def, expected_diag) in view_cases {
        let (status, keys) = outcome(def);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{def}: expected Unknown with `{expected_diag}`, got {status} {keys:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn ambiguous_macro_unnamed_pointee_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    // Two distinct unnamed structs expanded from TWO_LOCAL share one printed
    // place; without a FieldDecl, even the clean pointer `loc_a` must fail
    // closed (`Unknown`) rather than guessing across definitions.
    let cases = [
        (
            "int w(void) { x_look(glob_a); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(void) { void *u = glob_a; (void)u; return 0; }",
            " seen as ",
        ),
    ];
    let mut wrong = Vec::new();
    for (def, expected_diag) in cases {
        let (status, keys) = outcome(def);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{def}: expected Unknown with `{expected_diag}`, got {status} {keys:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn opaque_undefined_record_pointees_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    // Stated fail-closed rule: a record the unit does not define (`struct
    // cfl_arena`, `OPENSSL_STACK`) may define a declared counter or embed a
    // declared protocol record in its defining unit, so handing it to an
    // untyped mutable callee or keeping a conversion to `void *` stays Unknown.
    let cases = [
        (
            "int w(struct cfl_arena *arena) { x_look(arena); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(struct cfl_arena *arena) { void *u = arena; (void)u; return 0; }",
            " seen as ",
        ),
        (
            "int w(OPENSSL_STACK *st) { x_look(st); return 0; }",
            "argument 1 of x_look",
        ),
        (
            "int w(OPENSSL_STACK *st) { void *u = st; (void)u; return 0; }",
            " seen as ",
        ),
    ];
    let mut wrong = Vec::new();
    for (def, expected_diag) in cases {
        let (status, keys) = outcome(def);
        if status != "Unknown" || !mentions(&keys, expected_diag) {
            wrong.push(format!(
                "{def}: expected Unknown with `{expected_diag}`, got {status} {keys:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every case above, replayed and pinned by
/// `locks/declared_member_pointee.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "declared_member_pointee",
        "w",
        "declared_member_pointee",
        &verdict_lock::canonical_contracts_sha256(&[("declared_member_pointee.qv", CONTRACTS)]),
        &[
            (
                "clean_unnamed_record_pointees_stay_safe",
                clean_unnamed_record_pointees_stay_safe as fn(),
            ),
            (
                "unnamed_record_pointees_holding_declared_member_stay_unknown",
                unnamed_record_pointees_holding_declared_member_stay_unknown as fn(),
            ),
            (
                "ambiguous_macro_unnamed_pointee_stays_fail_closed",
                ambiguous_macro_unnamed_pointee_stays_fail_closed as fn(),
            ),
            (
                "opaque_undefined_record_pointees_stay_fail_closed",
                opaque_undefined_record_pointees_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/declared_member_pointee.verdicts.lock"));
}

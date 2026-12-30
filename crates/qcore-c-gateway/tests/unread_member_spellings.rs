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

//! Card **UNREAD-MEMBER-SPELLINGS** (gateway rules 10e and 38c amended): a
//! contract-declared counter or protocol cell written by a statement that does
//! not name it.
//!
//! At the base `int *u = &t->users; *u = 5;` was `Safe`: the address of a
//! declared member is now refused unless it is dereferenced where it stands or
//! handed to a callee whose declaration, and no body here, stands at that
//! position. So was `*t = *o;`, an assignment of a whole record that holds one.
//! The last group holds the may-alias obligation of `p[i].f` (rule W43's), which
//! only `p->f` and `(*p).f` carried. `Safe` here is `Safe` over synthetic trusted declarations and
//! promotes nothing; an `Unsafe` is provisional.

#[path = "support/decision_vectors.rs"]
mod decision_vectors;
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
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_int(k: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(k);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

const DECLARATIONS: &str = "\
void x_free(void *p); void x_look(void *p); void x_int(int k); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct x_hold { struct x_task *task; struct x_task in; struct x_task sub[2]; int n; }; \
struct x_unrel { int off; }; \
struct x_box { struct x_chan ch; struct x_chan *cp; int other; }; \
struct x_list { struct x_list *next; int len; }; \
struct x_conf { struct x_list users; int other; }; \
static void x_set(int *u) { *u = 5; } \
static void x_len(struct x_list *l) { l->len = 0; }";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "unread_member_spellings.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent unread-member-spelling test: {reason}");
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

/// `statement` in a body over every record the rows name.
fn body(statement: &str) -> String {
    format!(
        "int w(struct x_task *t, struct x_task *o, struct x_hold *h, struct x_chan *p, \
         struct x_box *c, struct x_conf *l, struct x_unrel *r, int k) {{ {statement} return 0; }}"
    )
}

/// Every row is measured before the test fails, so a failure lists all.
fn expect_all(rows: &[&str], accepted: impl Fn(&str, &[String]) -> bool) {
    if !clang_available() {
        return;
    }
    let wrong = rows
        .iter()
        .filter_map(|statement| {
            let (status, keys) = outcome(&body(statement));
            (!accepted(status, &keys)).then(|| format!("{statement}: {status} {keys:?}"))
        })
        .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn mentions(keys: &[String], text: &str) -> bool {
    keys.iter().any(|key| key.contains(text))
}

const ADDRESS: &str = "the address of the counter `users` is kept or handed on";
const CELL: &str = "(descriptor-cell-undecided)";

#[test]
fn a_kept_counter_address_is_undecided() {
    expect_all(
        &[
            "int *u = &t->users; *u = 5;",
            "int *u; u = &t->users; *u = 5;",
            "int *u = &(t)->users; *u = 5;",
            "int *u = &(*t).users; (*u)++;",
            "int *u = &t[0].users; *u = 5;",
            "int *u = &h->in.users; *u = 5;",
            "int *u = &h->task->users; *u = 5;",
            "int *u = &(&h->in)->users; *u = 5;",
            "int *u = (int *) &t->users; *u = 5;",
            "void *u = &t->users; k = 1;",
            "const int *u = &t->users; k = *u;",
            "int *u = k ? &t->users : &t->other; *u = 5;",
            "(&t->users)[0] = 5;",
            "*(&t->users + 0) = 5;",
            "*(int *) &t->users = 5;",
            "x_set(&t->users);",
            "x_set((int *) (&t->users));",
            "__atomic_store_n(&t->users, 5, 5);",
            "t->users++; int *u = &t->users; *u = 0;",
            "t->users--; int *u = &t->users; *u += 1;",
            "x_use(t); int *u = &t->users; *u = 0;",
        ],
        |status, keys| status == "Unknown" && mentions(keys, ADDRESS),
    );
}

#[test]
fn a_kept_cell_address_is_undecided() {
    expect_all(
        &[
            "int *u = &p->on; *u = 1;",
            "int *u; u = &p->on; *u = 1;",
            "int *u = &(p)->on; *u = 1;",
            "int *u = &c->ch.on; *u = 1;",
            "int *u = &c->cp->on; *u = 1;",
            "int *u = &p->n[0]; *u = 3;",
            "int *u = &p->n[1]; u[-1] = 3;",
            "int *u = p->n; u[0] = 3;",
            "int *u = p->n + 1; u[-1] = 3;",
            "int (*u)[2] = &p->n; (*u)[0] = 3;",
            "void *u = (void *) p->n; k = 1;",
            "x_set(&p->on);",
            "x_set(p->n);",
            "(&c->ch)->on = 1;",
        ],
        |status, keys| status == "Unknown" && mentions(keys, CELL),
    );
}

/// An assignment of a record that holds a declared member, at any depth.
#[test]
fn a_whole_record_store_overwrites_the_declared_member() {
    expect_all(
        &[
            "*t = *o;",
            "(*(t)) = *o;",
            "t[0] = *o;",
            "*(t + 1) = *o;",
            "h->in = *o;",
            "*h->task = *o;",
            "h->sub[1] = h->sub[0];",
            "k = (*t = *o).other;",
            "{ struct x_task s; s = *o; k = s.other; }",
            "t->users++; *t = *o;",
        ],
        |status, keys| status == "Unknown" && mentions(keys, "may overwrite a counter"),
    );
    expect_all(
        &[
            "*p = *c->cp;",
            "c->ch = *p;",
            "p[k] = *c->cp;",
            "{ struct x_chan s; s = *p; k = s.other; }",
        ],
        |status, keys| status == "Unknown" && mentions(keys, CELL),
    );
}

/// A record written as unnamed, through a typedef, or by a defined callee.
#[test]
fn a_whole_record_is_read_through_its_declarations() {
    if !clang_available() {
        return;
    }
    for (record, expected) in [
        ("typedef struct { int users; int n; } R;", "Unknown"),
        ("typedef struct { int left; int n; } R;", "Safe"),
        (
            "struct r { struct { int users; } in[2]; }; typedef struct r R;",
            "Unknown",
        ),
        (
            "struct r { struct { int left; } in[2]; }; typedef struct r R;",
            "Safe",
        ),
        (
            "typedef struct x_task Q; struct r { Q q; }; typedef struct r R;",
            "Unknown",
        ),
        (
            "typedef struct x_chan Q; struct r { Q q; }; typedef struct r R;",
            "Unknown",
        ),
        (
            "typedef struct x_unrel Q; struct r { Q q; }; typedef struct r R;",
            "Safe",
        ),
        ("typedef int R;", "Safe"),
    ] {
        for text in [
            "int w(R *a, R *b) { *a = *b; return 0; }",
            "static void x_do(R *a, R *b) { *a = *b; } int w(R *a, R *b) { x_do(a, b); return 0; }",
        ] {
            let source = format!("{record} {text}");
            let (status, keys) = outcome(&source);
            assert_eq!(status, expected, "{source}: {keys:?}");
        }
    }
    // Two records of one tag: which one the store writes is not read.
    let (status, keys) = outcome(
        "struct x_two { int left; int n; }; int w(struct x_two *a, struct x_two *b) \
         { struct x_two { int users; int n; }; *a = *b; return 0; }",
    );
    assert_eq!(status, "Unknown");
    assert!(mentions(&keys, "may overwrite a counter"), "{keys:?}");
}

/// `body` with `released` before it, over two pointers of one record type.
fn released(released: &str, statement: &str) -> String {
    format!(
        "int w(struct x_hold *p, struct x_hold *q, struct x_unrel *r, int k) {{ {released}{statement} return 0; }}"
    )
}

/// Card MAY-ALIAS-ELEMENT-MEMBER-BASE: every access into the record `p` may
/// point to carries the obligation of `p->f` over a released peer.
#[test]
fn an_element_access_keeps_the_may_alias_obligation() {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for statement in [
        "return p->n;",
        "return p[k].n;",
        "return p[0].n;",
        "return (p[k]).n;",
        "return (*(p + k)).n;",
        "return (&p[k])->n;",
        "return k[p].n;",
        "return p[k].in.other;",
        "return p[k].sub[1].other;",
        "return p[k].task->other;",
        "return p[k].n + 1;",
        "return k && p[k].n;",
        "k = p[k].n;",
        "int m = p[k].n;",
        "k += p[k].n;",
        "if (p[k].n) return 1;",
        "while (p[k].n) { k++; }",
        "switch (p[k].n) { case 1: return 2; }",
        "p[k].n = 3;",
        "p[k].n++;",
        "x_int(p[k].n);",
        "x_look(p[k].task);",
        "struct x_task *t = p[k].task;",
        "if (p[k].task == 0) return 1;",
        "struct x_task s = p[k].in; k = s.other;",
    ] {
        for (before, expected) in [
            ("x_free(q); ", "Unknown"),
            ("x_free(r); ", "Safe"),
            ("", "Safe"),
        ] {
            let source = released(before, statement);
            let (status, keys) = outcome(&source);
            // Card DECLARED-MEMBER-FILLED-BY-CALLEE: the counter behind that
            // pointer is undecided whatever was released.
            let decided = if statement == "x_look(p[k].task);" {
                "Unknown"
            } else {
                expected
            };
            if status != decided
                || (expected == "Unknown") != keys.contains(&"unknown_alias:p/q".to_owned())
            {
                wrong.push(format!("{source}: {status} {keys:?}"));
            }
        }
    }
    for (parameters, statement, expected) in [
        // A record read whole.
        (
            "struct x_unrel *p, struct x_unrel *q",
            "struct x_unrel s = *p; return s.off;",
            "Unknown",
        ),
        (
            "struct x_unrel *p, struct x_unrel *q",
            "struct x_unrel s = p[1]; return s.off;",
            "Unknown",
        ),
        (
            "struct x_unrel *p, struct x_task *q",
            "struct x_unrel s = *p; return s.off;",
            "Safe",
        ),
        // The guard that separates the two names discharges both spellings.
        (
            "struct x_unrel *p, struct x_unrel *q",
            "if (p != q) return p[0].off; return 0;",
            "Safe",
        ),
        (
            "struct x_unrel *p, struct x_unrel *q",
            "if (p != q) return p->off; return 0;",
            "Safe",
        ),
    ] {
        let source = format!("int w({parameters}) {{ x_free(q); {statement} }}");
        let (status, keys) = outcome(&source);
        if status != expected {
            wrong.push(format!("{source}: {status} {keys:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `QCore.DeclaredMemberAddress.storeReaches` over the shared shapes.
#[test]
fn the_shared_store_vectors_hold() {
    if !clang_available() {
        return;
    }
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/declared_member_address.vectors.json"
    ));
    vf.assert_table(
        "store",
        |row| {
            let record = match row.str("shape") {
                "scalar" => "typedef int R;",
                "other" => "typedef struct { int left; int n; } R;",
                "direct" => "typedef struct { int n; int users; } R;",
                "embedded" => "typedef struct { int n; struct x_task t; } R;",
                "embeddedArray" => "typedef struct { struct { int users; } t[2]; } R;",
                "embeddedOther" => "typedef struct { int n; struct x_unrel t; } R;",
                other => panic!("unknown shape `{other}`"),
            };
            let source = format!("{record} int w(R *a, R *b) {{ *a = *b; return 0; }}");
            match outcome(&source).0 {
                "Safe" => false,
                "Unknown" => true,
                other => panic!("{source}: {other}"),
            }
        },
        decision_vectors::VectorRow::expected_bool,
    );
}

/// No summary of a body that keeps the address reaches its caller.
#[test]
fn a_callee_that_keeps_the_address_has_no_summary() {
    if !clang_available() {
        return;
    }
    for (parameter, write, expected) in [
        ("struct x_task *t", "int *u = &t->users; *u = 5;", "Unknown"),
        ("struct x_chan *t", "int *u = &t->on; *u = 1;", "Unknown"),
        ("struct x_task *t", "int *u = &t->other; *u = 5;", "Safe"),
        ("struct x_chan *t", "int *u = &t->other; *u = 5;", "Safe"),
    ] {
        let source = format!(
            "static void x_do({parameter}) {{ {write} }} int w({parameter}) {{ x_do(t); return 0; }}"
        );
        let (status, keys) = outcome(&source);
        assert_eq!(status, expected, "{parameter} {write}: {keys:?}");
    }
    // The caller's own count is undecided by what the callee may write.
    let (status, keys) = outcome(
        "static void x_do(struct x_task *t) { int *u = &t->users; *u = 5; } \
         int w(struct x_task *t) { t->users++; x_do(t); t->users--; return 0; }",
    );
    assert_eq!(status, "Unknown");
    assert!(mentions(&keys, "in `x_do`, the address"), "{keys:?}");
}

/// A declared position that takes the address as untyped memory. This suite
/// accepted it; card DECLARED-MEMBER-FILLED-BY-CALLEE does not, and holds the
/// declared positions that still are (`declared_member_fill`).
#[test]
fn an_address_handed_on_as_untyped_memory_is_undecided() {
    expect_all(
        &[
            "x_look(&t->users);",
            "x_look((void *) &t->users);",
            "x_look(k ? &t->users : &t->other);",
            "x_look(&p->on);",
            "x_look(p->n);",
            "x_look(&p->n[1]);",
            "x_look(&c->ch.on);",
        ],
        |status, keys| status == "Unknown" && mentions(keys, "argument 1 of x_look"),
    );
    // Another member of such a record, with no extent that bounds the write
    // (card DECLARED-MEMBER-FILL-EXTENT).
    expect_all(
        &[
            "x_look(&t->other);",
            "x_look((void *) &t->other);",
            "x_look(k ? &t->other : &r->off);",
            "x_look(&h->n);",
        ],
        |status, keys| status == "Unknown" && mentions(keys, "a counter may be written through"),
    );
    expect_all(
        &["x_look(&p->other);", "x_look(&c->other);"],
        |status, keys| status == "Unknown" && mentions(keys, CELL),
    );
}

#[test]
fn an_address_that_is_accounted_for_keeps_its_answer() {
    expect_all(
        &[
            // The address of a record with no declared member.
            "x_look(&r->off);",
            // The place read where it stands.
            "k = p->n[0];",
            "k = *p->n;",
            "k = *(p->n + 1);",
            "k = (int) sizeof(p->n);",
            // Another member, and a pointer to the whole record.
            "int *u = &t->other; *u = 5;",
            "int *u = &p->other; *u = 5;",
            "struct x_task *s = &h->in; k = s->other;",
            "struct x_chan *s = &c->ch; k = s->other;",
            // A member of a counter's name that is no scalar.
            "x_len(&l->users);",
            // A new object, and a record with no declared member.
            "{ struct x_task s = *o; k = s.other; }",
            "{ struct x_chan s = *p; k = s.other; }",
            "{ struct x_unrel s; s = *r; k = s.off; }",
            "struct x_list *u = &l->users; u->len = 0;",
        ],
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("unread_member_spellings.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "unread_member_spellings",
        "w",
        "unread_member_spellings",
        &contracts_sha,
        &[
            (
                "a_kept_counter_address_is_undecided",
                a_kept_counter_address_is_undecided,
            ),
            (
                "a_kept_cell_address_is_undecided",
                a_kept_cell_address_is_undecided,
            ),
            (
                "a_whole_record_store_overwrites_the_declared_member",
                a_whole_record_store_overwrites_the_declared_member,
            ),
            (
                "a_whole_record_is_read_through_its_declarations",
                a_whole_record_is_read_through_its_declarations,
            ),
            (
                "an_element_access_keeps_the_may_alias_obligation",
                an_element_access_keeps_the_may_alias_obligation,
            ),
            (
                "a_callee_that_keeps_the_address_has_no_summary",
                a_callee_that_keeps_the_address_has_no_summary,
            ),
            (
                "an_address_handed_on_as_untyped_memory_is_undecided",
                an_address_handed_on_as_untyped_memory_is_undecided,
            ),
            (
                "an_address_that_is_accounted_for_keeps_its_answer",
                an_address_that_is_accounted_for_keeps_its_answer,
            ),
        ],
    );
    assert_eq!(session.len(), 178);
    session.verify_or_emit(include_str!("locks/unread_member_spellings.verdicts.lock"));
}

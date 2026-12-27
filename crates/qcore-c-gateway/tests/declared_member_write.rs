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

//! Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE** (gateway rules 10e
//! and 38c amended): a write of a contract-declared counter or protocol cell
//! is read whatever spells its base.
//!
//! At the base the readers knew the literal `NAME -> FIELD`, so
//! `t->users = 5` was `Unknown` and `(t)->users = 5` `Safe`. Each spelling of
//! one name now has the plain spelling's answer, every other base ends
//! `Unknown`, and other members, reads and protocol-keeping stores keep
//! `Safe`. The last test holds rule W43's may-alias obligation for `(*p).f`.
//! `Safe` here is `Safe` over synthetic trusted declarations and promotes
//! nothing; an `Unsafe` is provisional.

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
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

const DECLARATIONS: &str = "\
void x_free(void *p); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct x_hold { struct x_task *task; struct x_task in; }; \
struct x_box { struct x_chan ch; struct x_chan *cp; }; struct x_unrel { int on; }; \
struct x_task *x_idt(struct x_task *t);\n\
#define X_SET(o, f, v) ((o)->f = (v))\n\
#define X_PUT(o, f, v) (o)->f = (v)\n\
#define X_INC(o) (o)->users++";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "declared_member_write.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent declared-member-write test: {reason}");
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
        "int w(struct x_task *t, struct x_hold *h, struct x_chan *p, struct x_box *c, \
         struct x_unrel *u, int k) {{ {statement} return 0; }}"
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

/// The diagnostics without the spelling they quote.
fn shape(keys: &[String]) -> Vec<String> {
    keys.iter()
        .map(|key| key.replace(['(', ')', ' '], ""))
        .collect()
}

/// Each row's first statement is the plain spelling; the others must give its
/// status, never `Safe`, and its diagnostics but for the quoted spelling.
fn expect_plain(rows: &[&[&str]]) {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for row in rows {
        let (status, keys) = outcome(&body(row[0]));
        if status == "Safe" {
            wrong.push(format!("{}: Safe", row[0]));
        }
        for other in &row[1..] {
            let (measured, found) = outcome(&body(other));
            if measured != status || shape(&found) != shape(&keys) {
                wrong.push(format!(
                    "{other}: {measured} {found:?}, but {}: {status} {keys:?}",
                    row[0]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_grouped_counter_base_has_the_plain_answer() {
    expect_plain(&[
        &[
            "t->users = 5;",
            "(t)->users = 5;",
            "((t))->users = 5;",
            "(t->users) = 5;",
            "((t)->users) = 5;",
            "X_PUT(t, users, 5);",
        ],
        &["t->users++;", "(t)->users++;", "(t->users)++;", "X_INC(t);"],
        &["t->users--;", "((t))->users--;", "((t)->users)--;"],
        &["++t->users;", "++(t)->users;", "++((t)->users);"],
        &["--t->users;", "--(t)->users;"],
        &["t->users += 1;", "(t)->users += 1;"],
        &["t->users <<= 1;", "(t)->users <<= 1;"],
        &["k = t->users++;", "k = (t)->users++;"],
        &["if (t->users++) k = 1;", "if ((t)->users++) k = 1;"],
        &[
            "for (; k < 3; t->users++) k++;",
            "for (; k < 3; (t)->users++) k++;",
        ],
        &["return t->users = 5;", "return (t)->users = 5;"],
    ]);
}

#[test]
fn a_counter_written_through_any_other_base_is_undecided() {
    expect_all(
        &[
            "((struct x_task *) t)->users = 5;",
            "(*t).users = 5;",
            "X_SET(t, users, 5);",
            "X_SET(t, users, t->users + 1);",
            "(*t).users++;",
            "t[0].users = 5;",
            "(k ? t : t)->users++;",
            "(&*t)->users = 5;",
            "{ struct x_task **pp = &t; (*pp)->users = 5; }",
            "{ struct x_task s; (&s)->users = 5; }",
            "h->task->users = 5;",
            "(h->task)->users++;",
            "h->in.users = 5;",
            "(&h->in)->users--;",
            "x_idt(t)->users = 5;",
        ],
        |status, _| status == "Unknown",
    );
}

#[test]
fn a_grouped_cell_base_has_the_plain_answer() {
    expect_plain(&[
        &[
            "p->on = 1;",
            "(p)->on = 1;",
            "((p))->on = 1;",
            "(p->on) = 1;",
            "((p)->on) = 1;",
            "X_PUT(p, on, 1);",
        ],
        &["p->on++;", "(p)->on++;", "(p->on)++;"],
        &["++p->on;", "++(p)->on;"],
        &["p->on += 1;", "(p)->on += 1;"],
        &["p->on <<= 1;", "(p)->on <<= 1;"],
        &["p->n[k] = 3;", "(p)->n[k] = 3;", "(p->n)[k] = 3;"],
        &["k = (p->on = 1);", "k = ((p)->on = 1);"],
        &["if (k) p->on = 1;", "if (k) (p)->on = 1;"],
        &[
            "for (; k < 3; p->on = 1) k++;",
            "for (; k < 3; (p)->on = 1) k++;",
        ],
        &["return p->on = 1;", "return (p)->on = 1;"],
        &[
            "if (p->on == 1) { p->on = 0; }",
            "if ((p)->on == 1) { (p)->on = 0; }",
        ],
    ]);
}

#[test]
fn a_cell_written_through_any_other_base_is_undecided() {
    expect_all(
        &[
            "((struct x_chan *) p)->on = 1;",
            "(*p).on = 1;",
            "X_SET(p, on, 1);",
            "p[0].on = 1;",
            "(k ? p : p)->on = 1;",
            "(&*p)->on = 1;",
            "{ struct x_chan **pp = &p; (*pp)->on = 1; }",
            "{ struct x_chan s; (&s)->on = 1; }",
            "{ struct x_chan s; s.on = 1; }",
            "c->ch.on = 1;",
            "(&c->ch)->on = 1;",
            "c->cp->on = 1;",
            "(c)->cp->on = 1;",
            "{ struct x_chan *q = c->cp; q->on = 1; }",
            "{ struct x_chan *q = &c->ch; (q)->on = 1; }",
            "p = c->cp; p->on = 1;",
            "p = c->cp; ++(p)->on;",
            "*p->n = 3;",
            "0[p->n] = 3;",
            "(void) (p->on = 1);",
        ],
        |status, keys| {
            status == "Unknown" && keys.iter().any(|key| key.contains("descriptor-cell"))
        },
    );
}

/// No summary of a body with an unread cell write reaches its caller.
#[test]
fn a_callee_that_hides_a_cell_write_has_no_summary() {
    if !clang_available() {
        return;
    }
    for (write, expected) in [
        ("p->on = 1;", "Unknown"),
        ("(*p).on = 1;", "Unknown"),
        ("(void) (p->on = 1);", "Unknown"),
        ("p->other = 1;", "Safe"),
    ] {
        let source = format!(
            "static void x_set(struct x_chan *p) {{ {write} }} \
             int w(struct x_chan *p) {{ x_set(p); return 0; }}"
        );
        let (status, keys) = outcome(&source);
        assert_eq!(status, expected, "{write}: {keys:?}");
    }
}

#[test]
fn what_writes_no_declared_member_keeps_its_answer() {
    expect_all(
        &[
            "t->other = 5;",
            "(t)->other = 5;",
            "X_PUT(t, other, 5);",
            "X_PUT(p, on, 0);",
            "k = (t)->users;",
            "k = (t)->users == 1;",
            "p->on = 0;",
            "(p)->on = 0;",
            "(k = 1, (p)->on = 0);",
            "(k = 1,\n (p)->on = 0);",
            "(p)->n[1] = 3;",
            "(p)->other = 1;",
            "k = (p)->on;",
            "{ struct x_chan *q = c->cp; q->on = 0; }",
            "(u)->on = 1;",
            "((struct x_unrel *) u)->on = 1;",
        ],
        |status, keys| status == "Safe" && keys.is_empty(),
    );
}

#[test]
fn a_dereferenced_member_read_keeps_the_may_alias_obligation() {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for (used, place) in ["q->other", "(q)->other", "(*q).other", "((*(q)).other)"]
        .iter()
        .flat_map(|place| {
            [
                "return @;",
                "return @ + 1;",
                "k = @; return k;",
                "if (@) return 1; return 0;",
                "@ = 1; return 0;",
                "@++; return 0;",
            ]
            .map(|used| (used, place))
        })
    {
        for (released, expected) in [("x_free(t); ", "Unknown"), ("", "Safe")] {
            let body = format!(
                "int w(struct x_task *t, struct x_task *q, int k) {{ {released}{} }}",
                used.replace('@', place)
            );
            let (status, keys) = outcome(&body);
            if status != expected
                || (expected == "Unknown") != keys.contains(&"unknown_alias:q/t".to_owned())
            {
                wrong.push(format!("{body}: {status} {keys:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("declared_member_write.qv", CONTRACTS)]);
    let session = verdict_lock::replay_suite(
        "declared_member_write",
        "w",
        "declared_member_write",
        &contracts_sha,
        &[
            (
                "a_grouped_counter_base_has_the_plain_answer",
                a_grouped_counter_base_has_the_plain_answer,
            ),
            (
                "a_counter_written_through_any_other_base_is_undecided",
                a_counter_written_through_any_other_base_is_undecided,
            ),
            (
                "a_grouped_cell_base_has_the_plain_answer",
                a_grouped_cell_base_has_the_plain_answer,
            ),
            (
                "a_cell_written_through_any_other_base_is_undecided",
                a_cell_written_through_any_other_base_is_undecided,
            ),
            (
                "a_callee_that_hides_a_cell_write_has_no_summary",
                a_callee_that_hides_a_cell_write_has_no_summary,
            ),
            (
                "what_writes_no_declared_member_keeps_its_answer",
                what_writes_no_declared_member_keeps_its_answer,
            ),
            (
                "a_dereferenced_member_read_keeps_the_may_alias_obligation",
                a_dereferenced_member_read_keeps_the_may_alias_obligation,
            ),
        ],
    );
    assert_eq!(session.len(), 161);
    session.verify_or_emit(include_str!("locks/declared_member_write.verdicts.lock"));
}

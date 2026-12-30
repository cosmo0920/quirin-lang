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

//! Card **FQ-75** (follow-up W47-PARENTHESISED-WRITE-READERS, gateway rule
//! 10o amended): the token-adjacency write readers read a parenthesised
//! write (`( x ) = …`, the macro-expanded spelling of an assignment;
//! `& ( x )`; `( x ) ++`) as the write it is.
//!
//! The prelude spells the Monkey list macros as the pinned headers do, so
//! every fixture reaches the gateway preprocessed. `REBIND(v, x)` expands to
//! the parenthesised destination `(v) = (x)`. Exploratory outcomes print with
//! `--nocapture`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const PRELUDE: &str = r#"
#include <stddef.h>
#define container_of(ptr, type, member) ({                      \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);      \
      (type *)( (char *)__mptr - offsetof(type,member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach(curr, head) for( curr = (head)->next; curr != (head); curr = curr->next )
#define mk_list_entry( ptr, type, member ) container_of( ptr, type, member )
#define REBIND(v, x) (v) = (x)
void mk_list_add(struct mk_list *entry, struct mk_list *head);
void *q_alloc(void); void q_free(void *); void q_use(void *);
void q_link(struct mk_list *entry, struct mk_list *head);
struct item { int size; void *payload; struct mk_list _head; };
struct queue { struct mk_list items; struct mk_list done; int total; };
"#;

const LIST: &str = "module contract;
extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract { requires resource_contract_v1; ensures normal resource_borrowed(entry); ensures normal resource_borrowed(head); ensures normal resource_published(entry, head); ensures normal resource_return_none(); };
extern fn q_use(p: ptr<mut, u8>) -> unit
contract { requires resource_contract_v1; ensures normal resource_borrowed(p); ensures normal resource_return_none(); };
extern fn q_link(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract { requires resource_contract_v1; ensures normal resource_borrowed(entry); ensures normal resource_borrowed(head); ensures normal resource_return_none(); };
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[
            (
                "q_base.qcore".to_owned(),
                include_str!("fixtures/contracts/q_base.qv").to_owned(),
            ),
            ("list.qcore".to_owned(), LIST.to_owned()),
        ]
        .into_iter()
        .collect(),
    )
    .unwrap()
}

fn analyze(name: &str, body: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{PRELUDE}\n{body}");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.unwrap(),
    };
    let result = &summary.functions["subject"];
    let mut keys = result
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            // Kinds that carry a line are keyed without it: the line of a
            // preprocessed unit differs by target (`<stddef.h>`).
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    eprintln!("outcome: {name} => {:?} {keys:?}", result.status);
    (result.status, keys)
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

/// Every case: name, body, the status at this card's tip. `keep_*` are
/// positive controls, `neg_*` write a root or cursor in a parenthesised
/// spelling, `plain_*` is the same write spelled plainly, which the adjacency
/// readers always saw. At the base (`892c0d37b`) every row had the same
/// status except `iter_neg_01` and `iter_neg_02`, which were `Safe`: the
/// intrusive-list iteration route admitted a body that writes its cursor
/// through `( it ) = …` (P-ILI-BODY) — see the card report for the base and
/// tip diagnostic vectors.
const CASES: &[(&str, &str, AnalysisStatus)] = &[
    (
        "pub_keep_01_stable_formal",
        "void subject(struct queue *q) { struct item *e = q_alloc();
         mk_list_add(&e->_head, &q->items); }",
        AnalysisStatus::Safe,
    ),
    (
        "pub_keep_02_parenthesised_read",
        "void subject(struct queue *q) { struct item *e = q_alloc();
         mk_list_add(&e->_head, &(q)->items); }",
        AnalysisStatus::Unknown,
    ),
    (
        "pub_plain_01_formal_rebound",
        "void subject(struct queue *q) { struct queue local; q = &local;
         struct item *e = q_alloc(); mk_list_add(&e->_head, &q->items); }",
        AnalysisStatus::Unknown,
    ),
    (
        "pub_neg_01_formal_parenthesised",
        "void subject(struct queue *q) { struct queue local; (q) = &local;
         struct item *e = q_alloc(); mk_list_add(&e->_head, &q->items); }",
        AnalysisStatus::Unknown,
    ),
    (
        "pub_neg_02_formal_macro",
        "void subject(struct queue *q) { struct queue local; REBIND(q, &local);
         struct item *e = q_alloc(); mk_list_add(&e->_head, &q->items); }",
        AnalysisStatus::Unknown,
    ),
    (
        "pub_neg_03_derived_parenthesised",
        "void subject(struct queue *q) { struct queue local; struct queue *l = q;
         REBIND(l, &local); struct item *e = q_alloc(); mk_list_add(&e->_head, &l->items); }",
        AnalysisStatus::Unknown,
    ),
    (
        "pub_keep_03_derived_local",
        "void subject(struct queue *q) { struct queue *l = q;
         struct item *e = q_alloc(); mk_list_add(&e->_head, &l->items); }",
        AnalysisStatus::Safe,
    ),
    (
        "iter_keep_01_reads_elements",
        "int subject(struct queue *q) { struct mk_list *it; struct item *e; int n = 0;
         mk_list_foreach(it, &q->items) { e = mk_list_entry(it, struct item, _head); n += e->size; q_use(e); }
         return n; }",
        AnalysisStatus::Safe,
    ),
    (
        "iter_plain_01_cursor_written",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { it = it->next; } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_neg_01_cursor_parenthesised",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { (it) = it->next; } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_neg_02_cursor_macro",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { REBIND(it, it->next); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_plain_03_cursor_reallocated",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { it = q_alloc(); q_free(it); } }",
        AnalysisStatus::Unsafe,
    ),
    (
        "iter_neg_03_cursor_reallocated_macro",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { REBIND(it, q_alloc()); q_free(it); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_plain_05_cursor_into_released",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { struct item *x = q_alloc(); it = &x->_head; q_free(x); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_neg_05_cursor_into_released_macro",
        "void subject(struct queue *q) { struct mk_list *it;
         mk_list_foreach(it, &q->items) { struct item *x = q_alloc(); REBIND(it, &x->_head); q_free(x); } }",
        AnalysisStatus::Unknown,
    ),
    // Rule 5l (card REFUSED-HAND-ON-WIDENED-BINDING): the refused entry
    // expression hands on `it`, whose binding is unknown, so the leak of `x` is
    // no longer accused here or in the parenthesised twin.
    (
        "iter_plain_02_element_name_rebound",
        "void subject(struct queue *q) { struct mk_list *it; struct item *e; struct item *x;
         x = mk_list_entry(q->done.next, struct item, _head); x = q_alloc();
         q_link(&x->_head, &q->items);
         mk_list_foreach(it, &q->items) { e = mk_list_entry(it, struct item, _head); q_use(e); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_neg_04_element_name_parenthesised",
        "void subject(struct queue *q) { struct mk_list *it; struct item *e; struct item *x;
         x = mk_list_entry(q->done.next, struct item, _head); REBIND(x, q_alloc());
         q_link(&x->_head, &q->items);
         mk_list_foreach(it, &q->items) { e = mk_list_entry(it, struct item, _head); q_use(e); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "iter_keep_02_element_name_only",
        "void subject(struct queue *q) { struct mk_list *it; struct item *e; struct item *x;
         x = mk_list_entry(q->done.next, struct item, _head);
         q_link(&x->_head, &q->items);
         mk_list_foreach(it, &q->items) { e = mk_list_entry(it, struct item, _head); q_use(e); } }",
        AnalysisStatus::Unknown,
    ),
];

#[test]
fn every_case_has_its_pinned_status() {
    if !clang_available() {
        return;
    }
    for (name, body, expected) in CASES {
        let (status, diagnostics) = analyze(name, body);
        assert_eq!(status, *expected, "{name}: {diagnostics:?}");
        if name.contains("_neg_") {
            assert_ne!(status, AnalysisStatus::Safe, "{name}: {diagnostics:?}");
        }
    }
}

#[test]
fn a_parenthesised_cursor_write_declines_the_iteration_as_the_plain_one_does() {
    if !clang_available() {
        return;
    }
    let plain = analyze("iter_plain_01_cursor_written", CASES[8].1);
    for index in [9, 10] {
        let (name, body, _) = CASES[index];
        assert_eq!(analyze(name, body), plain, "{name}");
    }
}

#[test]
fn a_parenthesised_rebinding_of_a_publication_root_refuses_the_publication() {
    if !clang_available() {
        return;
    }
    for (name, body, _) in &CASES[3..6] {
        let (_, diagnostics) = analyze(name, body);
        assert!(
            diagnostics.iter().any(|key| key.starts_with(
                "unsupported:publication by `mk_list_add` into a container this function \
                 does not show outlives it"
            )),
            "{name}: {diagnostics:?}"
        );
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
        ("list.qcore", LIST),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("fq75_parenthesised_write_readers");
    for (name, body, _) in CASES {
        let (status, diagnostics) = analyze(name, body);
        session.record(
            *name,
            "subject",
            "q_base+list",
            &contracts_sha,
            &format!("{PRELUDE}\n{body}"),
            format!("{status:?}"),
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/fq75_parenthesised_write_readers.verdicts.lock"
    ));
}

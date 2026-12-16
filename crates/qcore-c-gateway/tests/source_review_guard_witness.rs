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

//! Card **SOURCE-REVIEW-GUARD-WITNESS-ALIAS** (gateway rule 11rb, clause 3):
//! the source review's correlated guard (`if (g) x = 1; … if (g) use(x);`)
//! keys only on a protected witness: an automatic (local or parameter),
//! non-`volatile`, never-address-taken variable, or a `.` member of one. A
//! `->` path, a `static`, file-scope, `volatile` or address-taken guard is
//! not keyed; the walk forgets the guard at every write naming its base
//! (assignment, compound assignment, increment), and on loop entry drops a
//! guard whose base the loop may write.
//!
//! Each case is one translation unit whose function `subject` the source
//! review reads. Its row is `Safe` when the review leaves no observation and
//! `Unknown` otherwise; the row and every observation's message are pinned by
//! `locks/source_review_guard_witness.verdicts.lock`. The honest shapes stay
//! `Safe`; each control is a shape whose second test may see a value the
//! first test did not, so `x` may be read uninitialised.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;

const FIXTURE: &str = include_str!("fixtures/contracts/relational_post.qv");

/// The sinks every case shares (LLP64-clean).
const DECLARATIONS: &str = r#"
struct cfg { int on; };
void use_int(int x);
void mutate(void);
int cond(void);
char *lookup(void);
int g_flag;
"#;

fn honest() -> Vec<(&'static str, &'static str)> {
    vec![
        // An unrelated call between the tests cannot reach a protected local.
        (
            "local_guard",
            "void subject(int c) { int x; int f = c; if (f) { x = 1; } mutate(); \
             if (f) { use_int(x); } }",
        ),
        (
            "local_negated_guard",
            "void subject(int c) { int x; int f = c; if (!f) { x = 1; } mutate(); \
             if (f == 0) { use_int(x); } }",
        ),
        (
            "parameter_guard",
            "void subject(int f) { int x; if (f) { x = 1; } mutate(); \
             if (f) { use_int(x); } }",
        ),
        (
            "local_pointer_guard",
            "void subject(void) { int x; char *p = lookup(); if (p) { x = 1; } mutate(); \
             if (p != 0) { use_int(x); } }",
        ),
        (
            "local_struct_member_guard",
            "void subject(int c) { int x; struct cfg s; s.on = c; if (s.on) { x = 1; } \
             mutate(); if (s.on) { use_int(x); } }",
        ),
        // A loop that never writes the guard keeps it.
        (
            "loop_not_writing_guard",
            "void subject(int c, int k) { int x; int f = c; if (f) { x = 1; } \
             while (k-- > 0) { if (f) { use_int(x); } } }",
        ),
        // A guard recorded inside the loop body, after loop entry.
        (
            "guard_inside_loop_body",
            "void subject(int k) { while (k-- > 0) { int x; int f = cond(); \
             if (f) { x = 1; } if (f) { use_int(x); } } }",
        ),
        (
            "short_circuit_local_guard",
            "void subject(int c, int d) { int x; int f = c; if (f) { x = 1; } \
             if (f && d) { use_int(x); } }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        // Any callee may rewrite a file-scope guard.
        (
            "file_scope_guard",
            "void subject(void) { int x; if (g_flag) { x = 1; } mutate(); \
             if (g_flag) { use_int(x); } }",
        ),
        // Another activation (or a callee reaching it) may rewrite a `static`.
        (
            "static_guard",
            "void subject(int c) { int x; static int f; f = c; if (f) { x = 1; } mutate(); \
             if (f) { use_int(x); } }",
        ),
        (
            "volatile_guard",
            "void subject(int c) { int x; volatile int f = c; if (f) { x = 1; } \
             if (f) { use_int(x); } }",
        ),
        // A store through `p` rewrites `f` unseen.
        (
            "address_taken_guard",
            "void subject(int c) { int x; int f = c; int *p = &f; if (f) { x = 1; } \
             *p = 1; if (f) { use_int(x); } }",
        ),
        (
            "address_taken_parameter_guard",
            "void subject(int f) { int x; int *p = &f; if (f) { x = 1; } \
             *p = 1; if (f) { use_int(x); } }",
        ),
        // `c->on` lives behind a pointer: the callee may rewrite it.
        (
            "pointer_member_guard",
            "void subject(struct cfg *c) { int x; if (c->on) { x = 1; } mutate(); \
             if (c->on) { use_int(x); } }",
        ),
        // A named write the walk did not forget the guard at.
        (
            "increment_rewrites_guard",
            "void subject(int c) { int x; int f = c; if (f) { x = 1; } f++; \
             if (f) { use_int(x); } }",
        ),
        (
            "compound_assignment_rewrites_guard",
            "void subject(int c, int d) { int x; int f = c; if (f) { x = 1; } f |= d; \
             if (f) { use_int(x); } }",
        ),
        // The second pass tests the value the body stored.
        (
            "while_body_rewrites_guard",
            "void subject(int c, int k) { int x; int f = c; if (f) { x = 1; } \
             while (k-- > 0) { if (f) { use_int(x); } f = 1; } }",
        ),
        (
            "do_body_rewrites_guard",
            "void subject(int c, int k) { int x; int f = c; if (f) { x = 1; } \
             do { if (f) { use_int(x); } f = 1; } while (k-- > 0); }",
        ),
        (
            "for_body_rewrites_guard",
            "void subject(int c, int k) { int x; int f = c; if (f) { x = 1; } \
             for (; k > 0; k--) { if (f) { use_int(x); } f = 1; } }",
        ),
    ]
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-source-review-guard-witness-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([("relational_post.qv".to_owned(), FIXTURE.to_owned())])
}

/// The source review's row for `subject`: `Safe` when it leaves no
/// observation, otherwise `Unknown` with every observation's message.
fn review(full_source: &str) -> (&'static str, Vec<String>) {
    let contracts = load_resource_contract_sources(&contract_sources()).unwrap();
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: full_source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "review.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let leaf = manifest
        .functions
        .iter()
        .find(|leaf| leaf.function == "subject")
        .expect("subject is reviewed");
    let messages = leaf
        .source_observations
        .iter()
        .map(|row| format!("{:?}: {}", row.kind, row.message))
        .collect::<Vec<_>>();
    (
        if messages.is_empty() {
            "Safe"
        } else {
            "Unknown"
        },
        messages,
    )
}

fn full(source: &str) -> String {
    format!("{DECLARATIONS}\n{source}\n")
}

#[test]
fn the_honest_guards_stay_initialized() {
    if !clang_available() {
        return;
    }
    for (id, source) in honest() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Safe", "{id}: {messages:?}");
    }
}

#[test]
fn every_unprotected_guard_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, source) in controls() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Unknown", "{id}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("argument 1 of use_int: initialization of automatic x")),
            "{id}: {messages:?}"
        );
    }
}

/// Every case's row and complete observation vector, source digest and
/// contract digest, pinned by `locks/source_review_guard_witness.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources = contract_sources();
    let pairs = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&pairs);
    let mut session = verdict_lock::VerdictLockSession::new("source_review_guard_witness");
    let cases = honest()
        .into_iter()
        .map(|(id, source)| (format!("honest_{id}"), source))
        .chain(
            controls()
                .into_iter()
                .map(|(id, source)| (format!("control_{id}"), source)),
        )
        .collect::<Vec<_>>();
    for (id, source) in &cases {
        let text = full(source);
        let (row, messages) = review(&text);
        session.record(
            id,
            "subject",
            "relational_post",
            &contracts_sha,
            &text,
            row,
            messages,
        );
    }
    assert_eq!(session.len(), 19);
    session.verify_or_emit(include_str!(
        "locks/source_review_guard_witness.verdicts.lock"
    ));
}

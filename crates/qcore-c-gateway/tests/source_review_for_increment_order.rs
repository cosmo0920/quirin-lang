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

//! Card **SOURCE-REVIEW-FOR-INCREMENT-ORDER** (gateway rule 11rc): the source
//! review's must-initialize walk reads a `for` statement in the order a first
//! pass runs it (initializer, condition, body, increment), joins every
//! `continue` into the state its loop's next part is read from (a `for`'s
//! increment, a `do`'s condition), and exits a `for` from the state at the
//! condition test.
//!
//! Each case is one translation unit whose function `subject` the source
//! review reads. Its row is `Safe` when the review leaves no observation and
//! `Unknown` otherwise; the row and every observation's message are pinned by
//! `locks/source_review_for_increment_order.verdicts.lock`. The honest shapes
//! stay `Safe`; the controls are `Unknown`, and the report lists which of them
//! the previous walk read as `Safe`. `rp_open_list` is
//! `tests/fixtures/contracts/relational_post.qv` (`resource_out(out)` on
//! `eq 0`, borrowed otherwise).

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
int rp_open_list(const char *name, char **out);
void use_list(char *l);
void use_int(int v);
int other(void);
struct ctx { const char *limit; };
void mutate(struct ctx *c);
"#;

fn honest() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "initializer_write",
            "void subject(int n) { int i; int x; \
             for (x = 0, i = 0; i < n; i++) { use_int(x); } }",
        ),
        (
            "condition_write",
            "void subject(int n) { int i; int x; \
             for (i = 0; (x = other()) != 0 && i < n; i++) { use_int(x); } }",
        ),
        // A write earlier in the same pass dominates the use.
        (
            "body_write_then_use",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; i++) { x = i; use_int(x); } }",
        ),
        (
            "write_before_loop_increment_use",
            "void subject(int n) { int i; int x = 0; \
             for (i = 0; i < n; i++, use_int(x)) { x = i; } }",
        ),
        (
            "continue_after_body_write",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; i++) { x = i; if (other()) { continue; } use_int(x); } }",
        ),
        (
            "do_continue_after_write",
            "void subject(void) { int x; \
             do { x = 1; if (other()) { continue; } use_int(x); } while (other()); \
             use_int(x); }",
        ),
        (
            "status_inside_for_body",
            "void subject(const char *n, int k) { int i; for (i = 0; i < k; i++) { \
             char *l; int r = rp_open_list(n, &l); if (r != 0) { continue; } \
             use_list(l); } }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        // The finding: the first pass reads `x` before the increment writes it.
        (
            "increment_write_body_use",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; x = 1) { use_int(x); i++; } }",
        ),
        (
            "increment_comma_write",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; i++, x = 1) { use_int(x); } }",
        ),
        (
            "nested_increment_write",
            "void subject(int n) { int i; int j; int x; \
             for (i = 0; i < n; i++) { for (j = 0; j < n; j++, x = j) { use_int(x); } } }",
        ),
        // A `continue` reaches the increment before the write.
        (
            "for_continue_before_write_increment_use",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; i++, use_int(x)) { if (other()) { continue; } x = i; } }",
        ),
        // A `break` skips the increment's write.
        (
            "for_break_skips_increment_write",
            "void subject(int n) { int i; int x; \
             for (i = 0; i < n; x = 1) { if (other()) { break; } i++; } use_int(x); }",
        ),
        // A `continue` reaches a `do`'s condition, and so its exit.
        (
            "do_continue_skips_write",
            "void subject(void) { int x; \
             do { if (other()) { continue; } x = 1; } while (other()); use_int(x); }",
        ),
        (
            "do_continue_in_switch_skips_write",
            "void subject(int k) { int x; \
             do { switch (k) { case 0: continue; default: break; } x = 1; } while (other()); \
             use_int(x); }",
        ),
        // The loop exits at a condition test that rewrote the witness.
        (
            "for_exit_after_condition_rewrite",
            "void subject(const char *n) { char *l; int r = rp_open_list(n, &l); \
             for (; (r = other()) != 0;) { return; } if (r == 0) { use_list(l); } }",
        ),
        (
            "for_increment_rewrites_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             for (; k > 0; r = other()) { if (r == 0) { use_list(l); } k--; } }",
        ),
        // A later pass runs the increment's call before the body, so the
        // guard `c->limit` no longer vouches for `m`.
        (
            "increment_call_invalidates_guard",
            "void subject(struct ctx *c, int n) { int i; int m; \
             if (c->limit) { m = 100; } \
             for (i = 0; i < n; mutate(c), i++) { if (c->limit) { use_int(m); } } }",
        ),
        // The first pass tests `r = 0`, not the increment's call.
        (
            "increment_records_status",
            "void subject(const char *n, int k) { char *l; int r = 0; \
             for (; k > 0; r = rp_open_list(n, &l)) { if (r == 0) { use_list(l); } k--; } }",
        ),
        (
            "while_continue_rewrites_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             while (k-- > 0) { if (r == 0) { use_list(l); } r = other(); continue; } }",
        ),
    ]
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-source-review-for-increment-order-{}-{}",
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
fn the_honest_shapes_stay_initialized() {
    if !clang_available() {
        return;
    }
    for (id, source) in honest() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Safe", "{id}: {messages:?}");
    }
}

#[test]
fn every_control_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, source) in controls() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Unknown", "{id}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains(": initialization of automatic")),
            "{id}: {messages:?}"
        );
    }
}

/// Every case's row and complete observation vector, source digest and
/// contract digest, pinned by `locks/source_review_for_increment_order.verdicts.lock`.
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
    let mut session = verdict_lock::VerdictLockSession::new("source_review_for_increment_order");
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
        "locks/source_review_for_increment_order.verdicts.lock"
    ));
}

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

//! Card **SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS** (gateway rule 11rb): the
//! source review's C04.13 out-slot discharge reads a named status only
//! through an automatic, non-`volatile`, never-address-taken local, and drops
//! on loop entry a status whose witness the loop may write.
//!
//! Each case is one translation unit whose function `subject` the source
//! review reads, with `rp_open_list` (`tests/fixtures/contracts/relational_post.qv`:
//! `resource_out(out)` on `eq 0`, borrowed otherwise). Its row is `Safe` when
//! the review leaves no observation and `Unknown` otherwise; the row and
//! every observation's message are pinned by
//! `locks/source_review_status_witness.verdicts.lock`. The honest shapes stay
//! `Safe`; each control is a shape the walk read as `Safe` before the card
//! although the tested value need not be the call's return.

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

/// The callee's C prototype and the sinks every case shares (LLP64-clean).
const DECLARATIONS: &str = r#"
int rp_open_list(const char *name, char **out);
void use_list(char *l);
int other(void);
int g_status;
"#;

fn honest() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "local_tested",
            "void subject(const char *n) { char *l; int r = rp_open_list(n, &l); \
             if (r == 0) { use_list(l); } }",
        ),
        (
            "direct_condition",
            "void subject(const char *n) { char *l; \
             if (rp_open_list(n, &l) == 0) { use_list(l); } }",
        ),
        (
            "assignment_in_condition",
            "void subject(const char *n) { char *l; int r; \
             if ((r = rp_open_list(n, &l)) == 0) { use_list(l); } }",
        ),
        (
            "early_return_on_failure",
            "void subject(const char *n) { char *l; int r; r = rp_open_list(n, &l); \
             if (r != 0) { return; } use_list(l); }",
        ),
        // The status is recorded inside the loop body, after loop entry.
        (
            "status_inside_loop_body",
            "void subject(const char *n, int k) { int i; for (i = 0; i < k; i++) { \
             char *l; int r = rp_open_list(n, &l); if (r != 0) { continue; } \
             use_list(l); } }",
        ),
        // A loop that never writes the witness keeps the status.
        (
            "loop_not_writing_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             while (k-- > 0) { if (r == 0) { use_list(l); } } }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        // Another activation may store into a `static` between the call and the test.
        (
            "static_witness",
            "void subject(const char *n) { char *l; static int r; \
             r = rp_open_list(n, &l); other(); if (r == 0) { use_list(l); } }",
        ),
        // A file-scope status: any callee may rewrite it.
        (
            "file_scope_witness",
            "void subject(const char *n) { char *l; \
             g_status = rp_open_list(n, &l); other(); if (g_status == 0) { use_list(l); } }",
        ),
        (
            "volatile_witness",
            "void subject(const char *n) { char *l; \
             volatile int r = rp_open_list(n, &l); if (r == 0) { use_list(l); } }",
        ),
        // A store through `pr` rewrites `r` unseen.
        (
            "address_taken_witness",
            "void subject(const char *n) { char *l; int r; int *pr = &r; \
             r = rp_open_list(n, &l); *pr = 0; if (r == 0) { use_list(l); } }",
        ),
        // The second pass tests `other()`'s result, not the call's.
        (
            "loop_body_rewrites_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             while (k-- > 0) { if (r == 0) { use_list(l); } r = other(); } }",
        ),
        (
            "loop_condition_after_rewrite",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             while (r == 0 && k-- > 0) { use_list(l); r = other(); } }",
        ),
        (
            "do_body_rewrites_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             do { if (r == 0) { use_list(l); } r = other(); } while (k-- > 0); }",
        ),
        (
            "for_increment_rewrites_witness",
            "void subject(const char *n, int k) { char *l; int r = rp_open_list(n, &l); \
             for (; k > 0; r = other()) { if (r == 0) { use_list(l); } k--; } }",
        ),
    ]
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-source-review-status-witness-{}-{}",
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
fn every_unprotected_status_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, source) in controls() {
        let (row, messages) = review(&full(source));
        assert_eq!(row, "Unknown", "{id}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("argument 1 of use_list: initialization of automatic l")),
            "{id}: {messages:?}"
        );
    }
}

/// Every case's row and complete observation vector, source digest and
/// contract digest, pinned by `locks/source_review_status_witness.verdicts.lock`.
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
    let mut session = verdict_lock::VerdictLockSession::new("source_review_status_witness");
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
    assert_eq!(session.len(), 14);
    session.verify_or_emit(include_str!(
        "locks/source_review_status_witness.verdicts.lock"
    ));
}

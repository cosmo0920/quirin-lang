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

//! Card **ARRAY-BOUNDS-INDEX-INVALIDATION**: an index's known range ends where
//! something else may change it.
//!
//! `fixtures/array_index_invalidation/` holds one function per case. A `bad_*`
//! function may leave its array, so neither reader may prove it; an `ok_*`
//! function stays inside, and a reader that cannot prove one is listed here by
//! name. The token reader is `array_bounds`; the source review is the
//! `FixedArrayWrite` observation of `current`. Both answers for every function
//! are pinned by `locks/array_index_invalidation.verdicts.lock`: the verdict is
//! the token reader's, and a diagnostic says what the source review left.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::array_bounds::{RefinementVerdict, analyze_c_units_array_bounds};
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_schemas::contract::ResourceContracts;

const CASES: &str = include_str!("fixtures/array_index_invalidation/cases.c");
const MACROS: &str = include_str!("fixtures/array_index_invalidation/macros.c");

/// In-bounds writes the source review does not prove. It has no counter
/// invariant and no unsigned lower bound in a `for`; none is new.
const REVIEW_UNPROVED: &[&str] = &[
    "ok_counter",
    "ok_goto_cleanup",
    "ok_loop_down",
    "ok_unsigned_for",
    "ok_while_step",
];

/// In-bounds accesses the token reader does not prove: `8 + i` has no reading.
const TOKENS_UNPROVED: &[&str] = &["ok_for_sum"];

/// Reads past the end: the source review reports writes only.
const REVIEW_NOT_A_WRITE: &[&str] = &["bad_condition_access", "bad_declared_step"];

/// The functions of a fixture whose name starts with `prefix`.
fn cases(source: &str, prefix: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("void "))
        .filter(|rest| rest.starts_with(prefix) && rest.contains('{'))
        .filter_map(|rest| rest.split_once('('))
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// The functions the token reader leaves unproved.
fn token_reader_unproved(source: &str) -> BTreeSet<String> {
    let report = analyze_c_units_array_bounds(&[("cases.c".to_owned(), source.to_owned())]);
    report
        .diagnostics
        .iter()
        .filter(|row| row.verdict != RefinementVerdict::Safe)
        .map(|row| row.function.clone())
        .collect()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-array-index-invalidation-{}-{}",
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

/// Every function the source review reads, with whether it leaves a
/// `FixedArrayWrite`.
fn review(source: &str) -> BTreeMap<String, bool> {
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "cases.c",
        "options",
        &ResourceContracts::default(),
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    manifest
        .functions
        .iter()
        .map(|leaf| {
            let unproved = leaf
                .source_observations
                .iter()
                .any(|row| row.kind != ObservationKind::UninitializedCallArgument);
            (leaf.function.clone(), unproved)
        })
        .collect()
}

#[test]
fn the_fixtures_are_read_whole() {
    assert_eq!(cases(CASES, "bad_").len(), 231);
    assert_eq!(cases(CASES, "ok_").len(), 32);
    assert_eq!(cases(MACROS, "bad_").len(), 8);
    assert_eq!(cases(MACROS, "ok_").len(), 2);
}

#[test]
fn the_token_reader_proves_no_changed_index() {
    for source in [CASES, MACROS] {
        let unproved = token_reader_unproved(source);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !unproved.contains(name))
            .collect();
        assert!(wrong.is_empty(), "proved Safe: {wrong:?}");
    }
}

#[test]
fn the_token_reader_keeps_every_unchanged_index() {
    for source in [CASES, MACROS] {
        let unproved = token_reader_unproved(source);
        let lost: Vec<_> = cases(source, "ok_")
            .into_iter()
            .filter(|name| unproved.contains(name) != TOKENS_UNPROVED.contains(&name.as_str()))
            .collect();
        assert!(lost.is_empty(), "changed: {lost:?}");
    }
}

#[test]
fn the_source_review_proves_no_changed_index() {
    if !clang_available() {
        return;
    }
    for source in [CASES, MACROS] {
        let rows = review(source);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !REVIEW_NOT_A_WRITE.contains(&name.as_str()))
            .filter(|name| rows.get(name) != Some(&true))
            .collect();
        assert!(wrong.is_empty(), "proved Safe or not read: {wrong:?}");
    }
}

#[test]
fn the_source_review_keeps_every_unchanged_index() {
    if !clang_available() {
        return;
    }
    let mut unproved = Vec::new();
    for source in [CASES, MACROS] {
        let rows = review(source);
        for name in cases(source, "ok_") {
            match rows.get(&name) {
                Some(false) => {}
                Some(true) => unproved.push(name),
                None => panic!("{name} is not read"),
            }
        }
    }
    unproved.sort();
    assert_eq!(unproved, REVIEW_UNPROVED);
}

/// The definition of `name`: a fixture writes each function on one line.
fn definition<'a>(source: &'a str, name: &str) -> &'a str {
    let start = format!("void {name}(");
    source
        .lines()
        .find(|line| line.starts_with(&start) && line.contains('{'))
        .unwrap()
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let no_contracts = verdict_lock::canonical_contracts_sha256(&[]);
    let mut session = verdict_lock::VerdictLockSession::new("array_index_invalidation");
    for source in [CASES, MACROS] {
        let report = analyze_c_units_array_bounds(&[("cases.c".to_owned(), source.to_owned())]);
        let reviewed = review(source);
        for name in cases(source, "bad_").union(&cases(source, "ok_")) {
            let rows: Vec<_> = report
                .diagnostics
                .iter()
                .filter(|row| row.function == *name)
                .collect();
            let verdict = if rows
                .iter()
                .any(|row| row.verdict == RefinementVerdict::Unsafe)
            {
                "Unsafe"
            } else if rows
                .iter()
                .any(|row| row.verdict != RefinementVerdict::Safe)
            {
                "Unknown"
            } else {
                "Safe"
            };
            let mut messages: Vec<_> = rows.iter().map(|row| row.reason.clone()).collect();
            if reviewed[name] {
                messages.push("source review: unproved".to_owned());
            }
            session.record(
                name,
                name,
                "none",
                &no_contracts,
                definition(source, name),
                verdict,
                messages,
            );
        }
    }
    assert_eq!(session.len(), 273);
    session.verify_or_emit(include_str!("locks/array_index_invalidation.verdicts.lock"));
}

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

//! Card `CONTRACT-VIEW-ERROR-RESET-RENAMED-EQUIVALENT`: conformance suite for
//! the four-word renaming bijection and load-bearing protected-set equivalence
//! between `evaluate_chunk_frame_contract` (`chunkio/error_state.qv`) and
//! `evaluate_boolean_frame_contract` (`chunkio/error_frame.qv`) on
//! `cio_error_reset`.
//!
//! All synthetic C fixtures use `int` fields only (no `long` / `unsigned long`
//! / `typedef enum`), so they are byte-identical under LP64 and LLP64.

#[path = "fixtures/frame_source.rs"]
mod fixture;

use qcore_contract::chunk_contract::{
    evaluate_boolean_frame_contract, evaluate_chunk_frame_contract,
};
use qcore_frontend::lexer::{TokenKind, lex};
use qcore_schemas::chunk_summary::ChunkFrameSummaryRecord;
use qcore_verification::frame_source::{FrameContractFlavour, FrameHelperSourceTask};
use std::collections::{BTreeMap, BTreeSet};

const FOUR_WORD_RENAMING: [(&str, &str); 4] = [
    ("Chunk", "cio_chunk"),
    ("chunk_is_live", "object_is_live"),
    ("exclusive_chunk_access", "exclusive_object_access"),
    ("lock_is_preserved", "modeled_fields_are_preserved"),
];

fn summary_with_writes(function: &str, writes: &[(&str, i32)]) -> ChunkFrameSummaryRecord {
    ChunkFrameSummaryRecord {
        function: function.to_owned(),
        source: String::new(),
        layout: vec![
            ("lock".to_owned(), "int".to_owned()),
            ("busy".to_owned(), "int".to_owned()),
            ("error_n".to_owned(), "int".to_owned()),
        ],
        writes: writes
            .iter()
            .map(|(field, value)| ((*field).to_owned(), *value))
            .collect(),
    }
}

fn protected_set(fields: &[&str]) -> BTreeSet<String> {
    fields.iter().map(|field| (*field).to_owned()).collect()
}

fn lex_kinds(source: &str) -> Vec<TokenKind> {
    lex(source)
        .expect("pinned contract must lex cleanly")
        .into_iter()
        .map(|token| token.kind)
        .collect()
}

fn map_words(tokens: &[TokenKind], mapping: &BTreeMap<&str, &str>) -> Vec<TokenKind> {
    tokens
        .iter()
        .map(|token| match token {
            TokenKind::Word(word) => TokenKind::Word(
                mapping
                    .get(word.as_str())
                    .map_or_else(|| word.clone(), |replacement| (*replacement).to_owned()),
            ),
            other => other.clone(),
        })
        .collect()
}

#[test]
fn four_word_renaming_is_a_token_bijection_between_pinned_contracts() {
    let chunk_tokens = lex_kinds(fixture::CHUNK_CONTRACT);
    let record_tokens = lex_kinds(fixture::RECORD_CONTRACT);

    assert_ne!(
        chunk_tokens, record_tokens,
        "error_state.qv and error_frame.qv must remain distinct vocabularies"
    );

    let forward: BTreeMap<&str, &str> = FOUR_WORD_RENAMING.into_iter().collect();
    let inverse: BTreeMap<&str, &str> = FOUR_WORD_RENAMING
        .into_iter()
        .map(|(src, dst)| (dst, src))
        .collect();

    assert_eq!(
        map_words(&chunk_tokens, &forward),
        record_tokens,
        "forward 4-word renaming must map error_state.qv to error_frame.qv"
    );
    assert_eq!(
        map_words(&record_tokens, &inverse),
        chunk_tokens,
        "inverse 4-word renaming must map error_frame.qv back to error_state.qv"
    );
}

#[test]
fn evaluators_agree_over_write_vector_family_under_admissible_protected_sets() {
    let write_vectors: Vec<Vec<(&str, i32)>> = vec![
        vec![],
        vec![("error_n", 0)],
        vec![("error_n", 1)],
        vec![("error_n", -1)],
        vec![("lock", 0)],
        vec![("lock", 1)],
        vec![("busy", 0)],
        vec![("busy", 1)],
        vec![("other", 0)],
        vec![("error_n", 1), ("error_n", 0)],
        vec![("error_n", 0), ("error_n", 1)],
        vec![("error_n", 0), ("lock", 0)],
        vec![("lock", 0), ("error_n", 0)],
        vec![("error_n", 0), ("busy", 0)],
        vec![("busy", 0), ("error_n", 0)],
        vec![("error_n", 0), ("other", 0)],
    ];

    let admissible_protected_sets = [
        protected_set(&["lock"]),
        protected_set(&["busy", "lock"]),
        protected_set(&["busy", "flags", "lock"]),
    ];

    for protected in &admissible_protected_sets {
        let mut accepted = 0usize;
        for writes in &write_vectors {
            let summary = summary_with_writes("cio_error_reset", writes);
            let chunk = evaluate_chunk_frame_contract(&summary, fixture::CHUNK_CONTRACT);
            let boolean = evaluate_boolean_frame_contract(
                &summary,
                fixture::RECORD_CONTRACT,
                "cio_chunk",
                protected,
            );
            assert_eq!(
                chunk.is_ok(),
                boolean.is_ok(),
                "evaluators disagreed on writes {writes:?} with protected set {protected:?}: \
                 chunk={chunk:?}, boolean={boolean:?}"
            );
            if let (Ok(chunk_posts), Ok(boolean_posts)) = (&chunk, &boolean) {
                assert_eq!(*chunk_posts, 3);
                assert_eq!(*boolean_posts, 3);
                accepted += 1;
            }
        }
        assert_eq!(
            accepted, 2,
            "expected exactly [(error_n, 0)] and [(error_n, 1), (error_n, 0)] to be \
             accepted under {protected:?}"
        );
    }
}

#[test]
fn protected_set_covering_error_n_separates_the_evaluators() {
    let summary = summary_with_writes("cio_error_reset", &[("error_n", 0)]);
    let chunk = evaluate_chunk_frame_contract(&summary, fixture::CHUNK_CONTRACT);
    let boolean = evaluate_boolean_frame_contract(
        &summary,
        fixture::RECORD_CONTRACT,
        "cio_chunk",
        &protected_set(&["error_n", "lock"]),
    );

    assert_eq!(chunk, Ok(3));
    assert!(
        boolean.is_err(),
        "boolean evaluator must refuse when error_n is in the protected set"
    );
}

#[test]
fn empty_protected_set_separates_the_evaluators() {
    let summary = summary_with_writes("cio_error_reset", &[("error_n", 0)]);
    let chunk = evaluate_chunk_frame_contract(&summary, fixture::CHUNK_CONTRACT);
    let boolean = evaluate_boolean_frame_contract(
        &summary,
        fixture::RECORD_CONTRACT,
        "cio_chunk",
        &BTreeSet::new(),
    );

    assert_eq!(chunk, Ok(3));
    assert!(
        boolean.is_err(),
        "boolean evaluator must refuse an empty protected set"
    );
}

#[test]
fn protected_set_omitting_lock_separates_evaluators_on_lock_footprint() {
    // Load-bearing control for the `"lock" in P` hypothesis: when a contract
    // declares `field_lock == 0` in its footprint and `P` omits `"lock"`,
    // `evaluate_chunk_frame_contract` still pins `{"lock"}` and rejects, while
    // `evaluate_boolean_frame_contract` accepts under `P = {"busy"}`.
    let chunk_contract = r#"
module contract;
extern fn cio_lock_reset(
    chunk: borrow<'call, mut, Chunk> use one
) -> unit
contract {
    requires chunk_is_live;
    requires exclusive_chunk_access;
    ensures normal field_lock == 0;
    ensures normal writes_only_declared_fields;
    ensures normal lock_is_preserved;
};
"#;
    let record_contract = r#"
module contract;
extern fn cio_lock_reset(
    chunk: borrow<'call, mut, cio_chunk> use one
) -> unit
contract {
    requires object_is_live;
    requires exclusive_object_access;
    ensures normal field_lock == 0;
    ensures normal writes_only_declared_fields;
    ensures normal modeled_fields_are_preserved;
};
"#;

    let summary = summary_with_writes("cio_lock_reset", &[("lock", 0)]);
    let chunk = evaluate_chunk_frame_contract(&summary, chunk_contract);
    let boolean = evaluate_boolean_frame_contract(
        &summary,
        record_contract,
        "cio_chunk",
        &protected_set(&["busy"]),
    );

    assert!(
        chunk.is_err(),
        "chunk evaluator must reject writes to pinned protected field `lock`"
    );
    assert_eq!(
        boolean,
        Ok(3),
        "boolean evaluator accepts writes to `lock` when `P = {{busy}}` omits `lock`"
    );
}

#[test]
fn cross_vocabulary_contracts_are_refused_fail_closed() {
    let summary = summary_with_writes("cio_error_reset", &[("error_n", 0)]);
    assert!(
        evaluate_chunk_frame_contract(&summary, fixture::RECORD_CONTRACT).is_err(),
        "chunk evaluator must refuse error_frame.qv"
    );
    assert!(
        evaluate_boolean_frame_contract(
            &summary,
            fixture::CHUNK_CONTRACT,
            "cio_chunk",
            &protected_set(&["lock"]),
        )
        .is_err(),
        "boolean evaluator must refuse error_state.qv for cio_chunk"
    );
    assert!(
        evaluate_boolean_frame_contract(
            &summary,
            fixture::CHUNK_CONTRACT,
            "Chunk",
            &protected_set(&["lock"]),
        )
        .is_err(),
        "boolean evaluator must refuse error_state.qv even when record is Chunk"
    );
}

#[test]
fn frame_helper_source_task_agrees_across_both_flavours_and_refuses_cross_vocabulary() {
    if !fixture::clang_available() {
        return;
    }

    let chunk_cert = fixture::chunk_task()
        .evaluate()
        .expect("Chunk flavour must accept cio_error_reset");
    let record_cert = fixture::record_task()
        .evaluate()
        .expect("BooleanRecord flavour must accept cio_error_reset");

    assert_eq!(chunk_cert.function(), "cio_error_reset");
    assert_eq!(record_cert.function(), "cio_error_reset");
    assert_eq!(chunk_cert.checked_postconditions(), 3);
    assert_eq!(record_cert.checked_postconditions(), 3);
    assert_eq!(chunk_cert.writes(), record_cert.writes());
    assert!(
        chunk_cert.evaluated_protected_fields().contains("lock")
            && !chunk_cert.evaluated_protected_fields().contains("error_n")
    );
    assert!(
        record_cert.evaluated_protected_fields().contains("lock")
            && !record_cert.evaluated_protected_fields().contains("error_n")
    );

    // Cross-vocabulary contracts fail closed through FrameHelperSourceTask.
    let legacy = fixture::legacy_helper(&fixture::source()).expect("legacy import");
    let chunk_with_record_contract = FrameHelperSourceTask::derive(
        &legacy,
        fixture::UNIT,
        fixture::RECORD_CONTRACT,
        FrameContractFlavour::Chunk,
        fixture::target(),
    )
    .expect("task derivation binds contract bytes before evaluation");
    assert!(
        chunk_with_record_contract.evaluate().is_err(),
        "Chunk flavour task must refuse error_frame.qv at evaluation"
    );

    let profile = fixture::profile_helper(&fixture::source()).expect("profile import");
    let record_with_chunk_contract = FrameHelperSourceTask::derive(
        &profile,
        fixture::UNIT,
        fixture::CHUNK_CONTRACT,
        FrameContractFlavour::BooleanRecord,
        fixture::target(),
    )
    .expect("task derivation binds contract bytes before evaluation");
    assert!(
        record_with_chunk_contract.evaluate().is_err(),
        "BooleanRecord flavour task must refuse error_state.qv at evaluation"
    );
}

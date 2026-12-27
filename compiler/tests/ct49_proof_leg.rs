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

//! `CTP-2` — CT49 partial-order proof leg (`qcore.obs-reordering.v1`), binding
//! `compiler/tests/fixtures/ct/CT49/case.qr`'s declared `AdmittedReordering`
//! stream on route (b) to `proof/QCore/Ct49PartialOrder.lean`
//! (`proof/AuditCt49PartialOrder.lean`) over `QCore.ObsReordering`.
//!
//! Host-unconditional: compiles `CT49/case.qr`, executes its composed reference
//! run via `execute_with_source_lines`, transcribes its declared stderr window
//! decomposition into `QCore.ObsReordering`'s `Stream` vocabulary, recomputes
//! the Lean-proved digest pin `CT49_LEAN_STREAM_DIGEST`, and checks that
//! `AdmittedReordering::compare` and the transcribed Lean `decideEquiv` agree
//! on the reference stream, an interleaved partial-order witness, a
//! same-emitter reversal, and a barrier-crossing witness, plus both controls
//! (`parent_only.qr` strict relation and `ambiguous_alphabet.qr` refusal).

use std::collections::BTreeMap;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::obs_reordering::{AdmittedReordering, Emitter, ReorderingRefusal};
use qcore_core::prelude::concurrency::task_execution::{
    TaskExecutionScript, execute_with_source_lines,
};
use qcore_core::std_io::Stream;

const CT49_SOURCE: &str = include_str!("fixtures/ct/CT49/case.qr");
const CT49_PARENT_ONLY_CONTROL: &str = include_str!("fixtures/ct/CT49/parent_only.qr");
const CT49_AMBIGUOUS_CONTROL: &str = include_str!("fixtures/ct/CT49/ambiguous_alphabet.qr");

/// `QCore.Ct49PartialOrder.ct49_stream_digest`, cross-checked against
/// `proof/QCore/Ct49PartialOrder.lean` by `compiler/tests/proof_leg_digests.rs`.
const CT49_LEAN_STREAM_DIGEST: u64 = 10286653782994154234;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

type LeanRecord = (Emitter, u64);
type LeanWindow = Vec<LeanRecord>;
type LeanStream = Vec<LeanWindow>;

fn encode_emitter(emitter: Emitter) -> u64 {
    match emitter {
        Emitter::Parent => 0,
        Emitter::Worker(k) => 1 + k,
    }
}

/// Total-or-reject parser of CT49's `[LEVEL] VALUE` log line into `(level * 100 + value)`.
fn encode_log_line(text: &str) -> u64 {
    let (level, rest) = if let Some(r) = text.strip_prefix("[INFO] ") {
        (1u64, r)
    } else if let Some(r) = text.strip_prefix("[WARN] ") {
        (2u64, r)
    } else if let Some(r) = text.strip_prefix("[FATAL] ") {
        (3u64, r)
    } else {
        panic!("unexpected CT49 stderr line: `{text}`");
    };
    let value: u64 = rest
        .parse()
        .unwrap_or_else(|_| panic!("non-numeric CT49 log payload: `{text}`"));
    level * 100 + value
}

fn encode_record(record: LeanRecord) -> u64 {
    1 + 16 * (encode_emitter(record.0) + 16 * record.1)
}

fn mix_stream(stream: &LeanStream) -> u64 {
    stream.iter().fold(DIGEST_SEED, |acc, window| {
        let started = acc
            .wrapping_mul(DIGEST_MUL)
            .wrapping_add(window.len() as u64)
            .wrapping_add(1);
        window.iter().fold(started, |a, &record| {
            a.wrapping_mul(DIGEST_MUL)
                .wrapping_add(encode_record(record))
                .wrapping_add(1)
        })
    })
}

/// Transcribe `AdmittedReordering` into Lean's `List (List (Emitter × Text))`
/// by grouping its records by their window lengths.
fn transcribe_stream(relation: &AdmittedReordering) -> LeanStream {
    let records = relation.records();
    let mut out = Vec::new();
    let mut offset = 0usize;
    for size in relation.window_sizes() {
        let window: LeanWindow = records[offset..offset + size]
            .iter()
            .map(|r| (r.emitter, encode_log_line(&r.text)))
            .collect();
        out.push(window);
        offset += size;
    }
    assert_eq!(offset, records.len());
    out
}

fn proj(window: &LeanWindow, emitter: Emitter) -> Vec<u64> {
    window
        .iter()
        .filter(|(e, _)| *e == emitter)
        .map(|(_, t)| *t)
        .collect()
}

fn decide_window(a: &LeanWindow, b: &LeanWindow) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .chain(b.iter())
        .all(|(e, _)| proj(a, *e) == proj(b, *e))
}

fn decide_equiv(a: &LeanStream, b: &LeanStream) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(w1, w2)| decide_window(w1, w2))
}

fn compile_and_observe(
    name: &str,
    source: &str,
) -> qcore_core::composed_tasks::ComposedTaskObservation {
    let module = compile_files(&[SourceFile::new(name, source)], &CompileOptions::default())
        .unwrap_or_else(|e| panic!("{name} must compile: {e:?}"));
    let composed = module
        .checked
        .as_composed_tasks()
        .expect("CT49 route publishes a composed task module");
    execute_with_source_lines(
        composed.tasks(),
        &TaskExecutionScript::default(),
        &BTreeMap::new(),
        composed.sites(),
    )
    .expect("composed reference execution succeeds")
}

#[test]
fn ct49_artifact_is_the_lean_proved_partial_order_shape() {
    let observation = compile_and_observe("CT49/case.qr", CT49_SOURCE);
    let err_relation = observation
        .admitted_reordering(Stream::Err)
        .expect("CT49 declares an admitted stderr reordering relation");
    let out_relation = observation
        .admitted_reordering(Stream::Out)
        .expect("CT49 declares a strict stdout relation");

    assert!(out_relation.is_strict());
    assert!(!err_relation.is_strict());
    assert_eq!(err_relation.window_sizes(), vec![1, 8, 1]);
    // The Lean leg states the comparison by windows and emitters. That is this
    // relation: no creation or join of the root orders two of these lines inside
    // the window, so the addresses exclude none of the 8!/(3!·3!·2!) streams.
    let by_windows = AdmittedReordering::declare(err_relation.records().to_vec()).unwrap();
    let admitted = err_relation.admitted_streams(1024).unwrap();
    assert_eq!(admitted.len(), 560);
    assert_eq!(admitted, by_windows.admitted_streams(1024).unwrap());

    // Transcribe CT49's own declared stderr stream and verify the Lean digest pin.
    let declared_stream = transcribe_stream(&err_relation);
    assert_eq!(mix_stream(&declared_stream), CT49_LEAN_STREAM_DIGEST);

    // 1. Interleaved rendering: admitted by both Rust `compare` and Lean `decideEquiv`,
    //    and strictly distinct from the reference order (proving partial order, not byte equality).
    let interleaved_lines = [
        "[INFO] 0",
        "[INFO] 9",
        "[INFO] 22",
        "[INFO] 11",
        "[WARN] 22",
        "[WARN] 9",
        "[WARN] 11",
        "[FATAL] 22",
        "[FATAL] 11",
        "[INFO] 11",
    ];
    let witness = err_relation
        .compare(&interleaved_lines)
        .expect("interleaved distinct emitters must be admitted");
    assert!(!witness.is_declared_order());

    let interleaved_stream: LeanStream = vec![
        vec![(Emitter::Parent, 100)],
        vec![
            (Emitter::Parent, 109),
            (Emitter::Worker(2), 122),
            (Emitter::Worker(1), 111),
            (Emitter::Worker(2), 222),
            (Emitter::Parent, 209),
            (Emitter::Worker(1), 211),
            (Emitter::Worker(2), 322),
            (Emitter::Worker(1), 311),
        ],
        vec![(Emitter::Parent, 111)],
    ];
    assert_ne!(interleaved_stream, declared_stream);
    assert!(decide_equiv(&declared_stream, &interleaved_stream));

    // 2. Non-vacuity witness 1: same-emitter reversal inside window 1 is refused by both.
    let reversed_worker_lines = [
        "[INFO] 0",
        "[WARN] 11",
        "[INFO] 11",
        "[FATAL] 11",
        "[INFO] 22",
        "[WARN] 22",
        "[FATAL] 22",
        "[INFO] 9",
        "[WARN] 9",
        "[INFO] 11",
    ];
    assert!(err_relation.compare(&reversed_worker_lines).is_err());
    let mut reversed_stream = declared_stream.clone();
    reversed_stream[1].swap(0, 1);
    assert!(!decide_equiv(&declared_stream, &reversed_stream));

    // 3. Non-vacuity witness 2: crossing the trailing barrier is refused by both.
    let barrier_crossed_lines = [
        "[INFO] 0",
        "[INFO] 11",
        "[WARN] 11",
        "[FATAL] 11",
        "[INFO] 22",
        "[WARN] 22",
        "[FATAL] 22",
        "[INFO] 9",
        "[INFO] 11",
        "[WARN] 9",
    ];
    assert!(err_relation.compare(&barrier_crossed_lines).is_err());
    let mut barrier_crossed_stream = declared_stream.clone();
    barrier_crossed_stream[1][7] = (Emitter::Parent, 111);
    barrier_crossed_stream[2][0] = (Emitter::Parent, 209);
    assert!(!decide_equiv(&declared_stream, &barrier_crossed_stream));

    // 4. Control 1 (`parent_only.qr`): strict relation (byte equality).
    let parent_only_obs = compile_and_observe("CT49/parent_only.qr", CT49_PARENT_ONLY_CONTROL);
    let parent_only_err = parent_only_obs
        .admitted_reordering(Stream::Err)
        .expect("parent_only control declares a relation");
    assert!(parent_only_err.is_strict());

    // 5. Control 2 (`ambiguous_alphabet.qr`): refused as AmbiguousAlphabet.
    let ambiguous_obs = compile_and_observe("CT49/ambiguous_alphabet.qr", CT49_AMBIGUOUS_CONTROL);
    let refusal = ambiguous_obs
        .admitted_reordering(Stream::Err)
        .expect_err("ambiguous_alphabet control must refuse relation");
    assert!(matches!(
        refusal,
        ReorderingRefusal::AmbiguousAlphabet { .. }
    ));
}

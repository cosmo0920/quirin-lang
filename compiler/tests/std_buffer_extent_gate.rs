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

//! Card `FQ-80` (`STD-BUFFER-EXTENT-REFUSAL-COST`): an extent outside
//! `1..=MAX_EXTENT` is refused **before** the value half materialises any byte
//! storage, on the standalone buffer route and on the composed string/buffer
//! route, at any depth.
//!
//! Measured at base `892c0d37b` (the card report's `probes.json`): every
//! program below was already refused, but `bytes(2147483647)` moved into a
//! record and back out took 1.28 s, and the composed route's whole-extent
//! borrow 1.44 s, because the refused extent's bytes were allocated and
//! cloned. No verdict moves: every case refused at base is refused here, at the
//! same code.
//!
//! The gate is bound to `QCore.StdBuffer.extentGate` by the single-source
//! vectors `crates/qcore-core/tests/vectors/std_buffer_extent_gate.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::std_buffer::{
    BufferError, BufferEvaluation, BufferEvent, BufferOperand, LoopIndex, MAX_EXTENT,
    admits_extent, refused_extents,
};

fn compile(
    source: &str,
) -> Result<qcore_compiler::CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("std_buffer_extent_gate.qcore", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: None,
            native_libraries: None,
            native_library_headers: None,
        },
    )
}

/// The refusal's `(code, message)` pairs; a fixture that compiles fails.
fn refusals(source: &str) -> Vec<(String, String)> {
    compile(source)
        .map(|module| module.execution_profile)
        .expect_err("this fixture must be refused")
        .into_iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message))
        .collect()
}

const BUFFER: &[&str] = &["std.buffer", "std.fmt", "std.io", "std.logger"];
const STRING: &[&str] = &[
    "std.string",
    "std.buffer",
    "std.fmt",
    "std.io",
    "std.logger",
];
/// The largest extent a source literal can spell (`bytes` takes an `i32`).
const LARGEST_LITERAL: &str = "2147483647";

fn module(imports: &[&str], body: &[&str]) -> String {
    let mut source: Vec<String> = imports.iter().map(|i| format!("#import {i};")).collect();
    source.push(String::new());
    // Only the buffer route reads a record declaration; `source.string.v1`
    // refuses one it never reads (W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION),
    // so the composed-route modules declare none.
    if imports == BUFFER {
        source.push("type Packet { tag: i32, buf: bytes }".to_owned());
        source.push(String::new());
    }
    source.push("fn main() -> unit effects { io, alloc, mut } {".to_owned());
    source.extend(body.iter().map(|line| format!("    {line}")));
    source.push("}".to_owned());
    source.push(String::new());
    source.join("\n")
}

fn only_the_extent(code: &str, extent: &str) -> Vec<(String, String)> {
    vec![(
        code.to_owned(),
        format!(
            "{extent} is not an extent `source.buffer.v1` models; a buffer is 1 to {MAX_EXTENT} \
             bytes, and a larger request is refused rather than truncated"
        ),
    )]
}

// --- The buffer route. ---

/// The record shape is the one whose cost was measured: the refused extent's
/// bytes were cloned into the record and again out of it. BASE: the same
/// single refusal; the stepper-level test below pins that no byte is paid.
#[test]
fn a_refused_extent_moved_through_a_record_is_refused_alone() {
    let acquire = format!("let b = bytes({LARGEST_LITERAL});");
    let source = module(
        BUFFER,
        &[
            &acquire,
            "let p = Packet { tag: 1, buf: b };",
            "let c = p.buf;",
            "drop c;",
            "return;",
        ],
    );
    assert_eq!(refusals(&source), only_the_extent("Q053", LARGEST_LITERAL));
}

/// The gate precedes the value half. BASE: `Q053` (extent) and `Q053` (index
/// 5000 outside 4097). The second refusal was the value half's, computed over
/// the refused buffer's materialised bytes; it is no longer computed, and the
/// program is refused at the same code by the same extent message.
#[test]
fn the_value_half_does_not_run_over_a_refused_extent() {
    let source = module(
        BUFFER,
        &["let b = bytes(4097);", "b[5000] = 1;", "drop b;", "return;"],
    );
    assert_eq!(refusals(&source), only_the_extent("Q053", "4097"));
}

/// Nested: an acquisition inside a `for` body is scanned once, and its refusal
/// is attributed to the loop as the value walk attributed it.
#[test]
fn a_refused_extent_in_a_loop_body_is_refused() {
    let acquire = format!("    let c = bytes({LARGEST_LITERAL});");
    let source = module(
        BUFFER,
        &[
            "for i in 0..64 {",
            &acquire,
            "    c[i] = 1;",
            "    drop c;",
            "}",
            "return;",
        ],
    );
    assert_eq!(refusals(&source), only_the_extent("Q053", LARGEST_LITERAL));
}

/// Positive control: the admitted maximum inside a loop body and moved through
/// a record still checks, so the gate refuses nothing it should admit.
#[test]
fn the_admitted_maximum_still_checks_at_depth() {
    let source = module(
        BUFFER,
        &[
            "for i in 0..2 {",
            "    let c = bytes(4096);",
            "    c[4095] = 1;",
            "    drop c;",
            "}",
            "let b = bytes(4096);",
            "let p = Packet { tag: 1, buf: b };",
            "let d = p.buf;",
            "d[4095] = 255;",
            "drop d;",
            "return;",
        ],
    );
    let module = compile(&source).unwrap_or_else(|errors| panic!("must be admitted: {errors:?}"));
    assert_eq!(
        module
            .checked
            .as_standard_buffer()
            .expect("the buffer route")
            .certificate
            .peak_live_bytes,
        4096
    );
}

// --- The composed string/buffer route. ---

/// BASE: the same `Q077` and message, after 0.75 s (ranged borrow) and 1.44 s
/// (whole-extent borrow) spent allocating and cloning the refused bytes.
#[test]
fn the_composed_route_refuses_before_any_borrow_clones_bytes() {
    let acquire = format!("let b = bytes({LARGEST_LITERAL});");
    for borrow in ["let s = borrow_utf8(b, 0, 1);", "let s = borrow_utf8(b);"] {
        let source = module(
            STRING,
            &[
                &acquire,
                "b[0] = 97;",
                borrow,
                "print s;",
                "drop b;",
                "return;",
            ],
        );
        assert_eq!(
            refusals(&source),
            only_the_extent("Q077", LARGEST_LITERAL),
            "{borrow}"
        );
    }
}

/// Nested on the composed route. BASE: `Q077` naming
/// `LOOP-WINDOW-BODY-CUSTODY` (a body acquisition); now `Q077` naming the
/// extent, because the extent gate runs before the value walk that raised the
/// body refusal. Refused at the same code either way.
#[test]
fn the_composed_route_scans_a_loop_body() {
    let acquire = format!("    let c = bytes({LARGEST_LITERAL});");
    let source = module(
        STRING,
        &[
            "let b = bytes(4);",
            "b[0] = 97;",
            "let s = borrow_utf8(b, 0, 1);",
            "print s;",
            "for i in 0..64 {",
            &acquire,
            "    drop c;",
            "}",
            "drop b;",
            "return;",
        ],
    );
    assert_eq!(refusals(&source), only_the_extent("Q077", LARGEST_LITERAL));
}

/// Positive control on the composed route: an admitted maximum borrows.
#[test]
fn the_composed_route_still_admits_an_admitted_extent() {
    let source = module(
        STRING,
        &[
            "let b = bytes(4096);",
            "b[0] = 97;",
            "let s = borrow_utf8(b, 0, 1);",
            "print s;",
            "drop b;",
            "return;",
        ],
    );
    compile(&source).unwrap_or_else(|errors| panic!("must be admitted: {errors:?}"));
}

// --- The stepper's own bound, for a caller that skips the gate. ---

/// A refused acquisition registers its name and extent but materialises no
/// bytes; an admitted one materialises exactly its extent. A store, a load and
/// a lend over the refused buffer neither panic nor allocate. BASE, by reading
/// (not run): the `u32::MAX` acquisition allocated 4 GiB of zeroed storage, and
/// the lend reached `i32::try_from(extent).expect(..)`, which fails for it.
#[test]
fn the_stepper_materialises_only_admitted_extents() {
    let mut evaluation = BufferEvaluation::new();
    let refused = evaluation.apply(
        0,
        &BufferEvent::Acquire {
            name: "b".to_owned(),
            extent: u32::MAX,
        },
    );
    assert_eq!(
        refused.errors,
        vec![BufferError::ExtentOutOfRange {
            event: 0,
            extent: i64::from(u32::MAX),
        }]
    );
    assert_eq!(evaluation.extents["b"], u32::MAX);
    assert!(evaluation.contents["b"].is_empty());

    let store = evaluation.apply(
        1,
        &BufferEvent::Store {
            name: "b".to_owned(),
            index: BufferOperand::Literal(2_000_000_000),
            value: BufferOperand::Literal(7),
        },
    );
    assert!(store.errors.is_empty(), "{:?}", store.errors);
    assert!(evaluation.contents["b"].is_empty());
    let load = evaluation.apply(
        2,
        &BufferEvent::Load {
            binding: "x".to_owned(),
            name: "b".to_owned(),
            index: BufferOperand::Literal(2_000_000_000),
        },
    );
    assert!(load.errors.is_empty(), "{:?}", load.errors);
    assert_eq!(evaluation.scalars["x"], 0);
    let _lend = evaluation.apply(
        3,
        &BufferEvent::Lend {
            binding: "l".to_owned(),
            name: "b".to_owned(),
            low: BufferOperand::Literal(0),
            high: BufferOperand::Literal(2),
        },
    );

    let admitted = evaluation.apply(
        4,
        &BufferEvent::Acquire {
            name: "a".to_owned(),
            extent: MAX_EXTENT,
        },
    );
    assert!(admitted.errors.is_empty());
    assert_eq!(evaluation.contents["a"].len(), MAX_EXTENT as usize);
}

/// The gate itself: every refused extent at any depth, attributed to its
/// top-level statement; nothing for admitted extents.
#[test]
fn refused_extents_scans_every_depth_and_attributes_to_the_top_level() {
    let acquire = |name: &str, extent| BufferEvent::Acquire {
        name: name.to_owned(),
        extent,
    };
    let events = vec![
        acquire("a", 1),
        BufferEvent::Repeat {
            variable: "i".to_owned(),
            count: 4096,
            index: LoopIndex::I32,
            body: vec![BufferEvent::Repeat {
                variable: "j".to_owned(),
                count: 2,
                index: LoopIndex::I32,
                body: vec![acquire("b", 0), acquire("c", MAX_EXTENT)],
            }],
        },
        acquire("d", u32::MAX),
    ];
    assert_eq!(
        refused_extents(&events),
        vec![
            BufferError::ExtentOutOfRange {
                event: 1,
                extent: 0
            },
            BufferError::ExtentOutOfRange {
                event: 2,
                extent: i64::from(u32::MAX)
            },
        ]
    );
    assert!(refused_extents(&[acquire("a", 1), acquire("b", MAX_EXTENT)]).is_empty());
}

// --- Lean parity. ---

fn gate_top_and_loop(top: u64, count: u64, nested: u64) -> bool {
    let value = |value: u64| u32::try_from(value).expect("a vector value is a u32");
    refused_extents(&[
        BufferEvent::Acquire {
            name: "a".to_owned(),
            extent: value(top),
        },
        BufferEvent::Repeat {
            variable: "i".to_owned(),
            count: value(count),
            index: LoopIndex::I32,
            body: vec![BufferEvent::Acquire {
                name: "b".to_owned(),
                extent: value(nested),
            }],
        },
    ])
    .is_empty()
}

#[test]
fn std_buffer_extent_gate_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/std_buffer_extent_gate.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.StdBuffer");
    let mut harness = file.harness();
    let admits = harness.assert_table(
        "admits",
        |row| admits_extent(u32::try_from(row.nat("extent")).expect("a u32 extent")),
        |row| row.expected_bool(),
    );
    assert_eq!(admits.len(), 6);
    let gate = harness.assert_table(
        "gate",
        |row| gate_top_and_loop(row.nat("top"), row.nat("count"), row.nat("nested")),
        |row| row.expected_bool(),
    );
    assert_eq!(gate.len(), 9);
    harness.finish();
}

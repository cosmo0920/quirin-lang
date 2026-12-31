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

//! End-to-end admission, refusal, C11 emission, and native sanitized execution
//! for whole sub-record field writes (`o.inner = k;` for scalar sub-records and
//! `o.inner = move k;` for owning sub-records, card
//! `W48-QR-RECORD-FIELD-WHOLE-WRITE`).

#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::ownership::{FieldPath, OwnershipOp};
use qcore_core::std_buffer::{self, BufferEvent, BufferProgram};

fn compile(
    source: &str,
) -> Result<qcore_compiler::CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("record_field_whole_write.qcore", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: None,
            native_libraries: None,
            native_library_headers: None,
        },
    )
}

fn refusal(source: &str) -> (Vec<String>, String) {
    let diagnostics = compile(source)
        .map(|module| module.execution_profile)
        .expect_err("this fixture must be refused");
    (
        diagnostics.iter().map(|d| d.code.clone()).collect(),
        diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn module(declaration: &str, body: &str) -> String {
    format!(
        "#import std.buffer;\n#import std.fmt;\n#import std.io;\n\n{declaration}\n\nfn main() -> unit \
         effects {{ io, alloc, mut }} {{\n{body}    return;\n}}\n"
    )
}

fn stdout(module: &qcore_compiler::CompiledModule) -> Vec<String> {
    module
        .extern_observation
        .as_deref()
        .expect("the route publishes a reference observation")
        .iter()
        .filter_map(|line| line.strip_prefix("out: ").map(ToOwned::to_owned))
        .collect()
}

fn lowered(module: &qcore_compiler::CompiledModule) -> &BufferProgram {
    match &module.checked {
        qcore_compiler::CheckedSourceModule::StandardBuffer(checked) => &checked.lowered.program,
        other => panic!("expected a byte-buffer module, got {other:?}"),
    }
}

const SCALAR_NESTED: &str = "type Inner { a: i32, b: u8 }\ntype Outer { tag: i32, inner: Inner }";
const SCALAR_IN_OWNING: &str =
    "type Inner { a: i32, b: i32 }\ntype Outer { inner: Inner, buf: bytes }";
const OWNING_NESTED: &str =
    "type Inner { tag: i32, body: bytes }\ntype Outer { id: i32, inner: Inner }";
const OWNING_PAIR: &str =
    "type Pair { a: bytes, b: bytes }\ntype Outer { inner: Pair, other: bytes }";
const DEEP_OWNING: &str =
    "type Leaf { body: bytes }\ntype Mid { leaf: Leaf }\ntype Top { mid: Mid }";
const MISMATCH: &str =
    "type Inner { body: bytes }\ntype Other { body: bytes }\ntype Outer { inner: Inner }";
const SCALAR_MISMATCH: &str =
    "type Inner { a: i32 }\ntype Other { a: i32 }\ntype Outer { inner: Inner }";

#[test]
fn scalar_subrecord_whole_write_checks_emits_c_and_runs_natively() {
    let source = module(
        SCALAR_NESTED,
        "    let i = Inner { a: 1, b: 2 };\n    let k = Inner { a: 10, b: 20 };\n    let o = \
         Outer { tag: 7, inner: i };\n    o.inner = k;\n    let t = o.tag;\n    let a = \
         o.inner.a;\n    let b = o.inner.b;\n    let ka = k.a;\n    t |> print dec;\n    a |> \
         print dec;\n    b |> print dec;\n    ka |> print dec;\n",
    );
    let compiled = compile(&source).expect("scalar sub-record whole write must be admitted");
    assert_eq!(stdout(&compiled), vec!["7", "10", "20", "10"]);

    let emitted = compiled
        .c_source
        .as_deref()
        .expect("buffer route emits C11");
    assert!(
        emitted.contains("r_o.f_inner = r_k;"),
        "expected C struct member copy in emitted C:\n{emitted}"
    );

    let (native_out, native_err) = run_native(emitted, "scalar_subrecord_write");
    assert_eq!(native_out, vec!["7", "10", "20", "10"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn scalar_subrecord_write_in_owning_outer_respects_outer_liveness() {
    let ok_source = module(
        SCALAR_IN_OWNING,
        "    let b = bytes(2);\n    b[0] = 5;\n    let i = Inner { a: 1, b: 2 };\n    let k = \
         Inner { a: 30, b: 40 };\n    let o = Outer { inner: i, buf: b };\n    o.inner = k;\n    \
         let a = o.inner.a;\n    let v = o.buf[0];\n    a |> print dec;\n    v |> print dec;\n    \
         drop o;\n",
    );
    let compiled =
        compile(&ok_source).expect("scalar sub-record write on live owning outer must be admitted");
    assert_eq!(stdout(&compiled), vec!["30", "5"]);
    let emitted = compiled.c_source.as_deref().unwrap();
    let (native_out, native_err) = run_native(emitted, "scalar_in_owning_outer");
    assert_eq!(native_out, vec!["30", "5"]);
    assert!(native_err.is_empty(), "{native_err:?}");

    // Writing a scalar sub-record on a dropped outer record refuses at Q054.
    let (codes, msg) = refusal(&module(
        SCALAR_IN_OWNING,
        "    let b = bytes(2);\n    let i = Inner { a: 1, b: 2 };\n    let k = Inner { a: 30, b: \
         40 };\n    let o = Outer { inner: i, buf: b };\n    drop o;\n    o.inner = k;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("after drop"), "{msg}");
}

#[test]
fn owning_subrecord_refill_checks_emits_c_and_runs_natively() {
    let source = module(
        OWNING_NESTED,
        "    let b1 = bytes(4);\n    b1[0] = 11;\n    let i1 = Inner { tag: 1, body: b1 };\n    \
         let o = Outer { id: 9, inner: i1 };\n    drop o.inner.body;\n    let b2 = bytes(4);\n    \
         b2[0] = 42;\n    b2[1] = 99;\n    let k = Inner { tag: 2, body: b2 };\n    o.inner = \
         move k;\n    let id = o.id;\n    let tag = o.inner.tag;\n    let v0 = o.inner.body[0];\n    \
         let v1 = o.inner.body[1];\n    id |> print dec;\n    tag |> print dec;\n    v0 |> print \
         dec;\n    v1 |> print dec;\n    drop o;\n",
    );
    let compiled = compile(&source).expect("owning sub-record refill must be admitted");
    let program = lowered(&compiled);
    assert!(
        program.events.iter().any(|event| matches!(
            event,
            BufferEvent::FieldMoveWrite { record, path, source }
                if record == "o" && path.as_slice() == ["inner"] && source == "k"
        )),
        "expected FieldMoveWrite event for `o.inner = move k;`"
    );
    let ops = std_buffer::custody_operations(program);
    assert!(
        ops.contains(&OwnershipOp::RefillRecord {
            from: "k".to_owned(),
            into: FieldPath::nested("o".to_owned(), vec!["inner".to_owned()]),
        }),
        "expected OwnershipOp::RefillRecord in custody operations: {ops:?}"
    );
    assert_eq!(stdout(&compiled), vec!["9", "2", "42", "99"]);

    let emitted = compiled
        .c_source
        .as_deref()
        .expect("buffer route emits C11");
    assert!(
        emitted.contains("r_o.f_inner = r_k;"),
        "expected C struct member move assignment in emitted C:\n{emitted}"
    );
    assert_eq!(
        emitted.matches("qcore_bytes_drop(r_").count(),
        2,
        "b1 dropped via o.inner.body and b2 dropped via o (never via k):\n{emitted}"
    );
    assert!(
        !emitted.contains("qcore_bytes_drop(r_k"),
        "moved source `k` must never be freed:\n{emitted}"
    );

    let (native_out, native_err) = run_native(emitted, "owning_subrecord_refill");
    assert_eq!(native_out, vec!["9", "2", "42", "99"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn owning_subrecord_refill_after_partial_move_and_multi_leaf_runs_natively() {
    let source = module(
        OWNING_PAIR,
        "    let a1 = bytes(2);\n    let b1 = bytes(2);\n    let other = bytes(2);\n    other[0] \
         = 77;\n    let p1 = Pair { a: a1, b: b1 };\n    let o = Outer { inner: p1, other: other \
         };\n    let old_a = o.inner.a;\n    drop old_a;\n    drop o.inner.b;\n    let a2 = \
         bytes(3);\n    a2[2] = 55;\n    let b2 = bytes(3);\n    b2[1] = 66;\n    let k = Pair { \
         a: a2, b: b2 };\n    o.inner = move k;\n    let va = o.inner.a[2];\n    let vb = \
         o.inner.b[1];\n    let vo = o.other[0];\n    va |> print dec;\n    vb |> print dec;\n    \
         vo |> print dec;\n    drop o;\n",
    );
    let compiled = compile(&source).expect("multi-leaf owning sub-record refill must be admitted");
    assert_eq!(stdout(&compiled), vec!["55", "66", "77"]);
    let emitted = compiled.c_source.as_deref().unwrap();
    let (native_out, native_err) = run_native(emitted, "multi_leaf_refill");
    assert_eq!(native_out, vec!["55", "66", "77"]);
    assert!(native_err.is_empty(), "{native_err:?}");

    // Deeply nested path `t.mid.leaf = move k;`.
    let deep = module(
        DEEP_OWNING,
        "    let b1 = bytes(2);\n    let l1 = Leaf { body: b1 };\n    let m1 = Mid { leaf: l1 \
         };\n    let t = Top { mid: m1 };\n    drop t.mid.leaf.body;\n    let b2 = bytes(2);\n    \
         b2[0] = 88;\n    let k = Leaf { body: b2 };\n    t.mid.leaf = move k;\n    let v = \
         t.mid.leaf.body[0];\n    v |> print dec;\n    drop t;\n",
    );
    let compiled = compile(&deep).expect("deep owning sub-record refill must be admitted");
    assert_eq!(stdout(&compiled), vec!["88"]);
    let emitted = compiled.c_source.as_deref().unwrap();
    let (native_out, native_err) = run_native(emitted, "deep_refill");
    assert_eq!(native_out, vec!["88"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn owning_subrecord_write_without_move_refuses_at_q054() {
    let (codes, msg) = refusal(&module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    let i1 = Inner { tag: 1, body: b1 };\n    let o = Outer { \
         id: 9, inner: i1 };\n    drop o.inner.body;\n    let b2 = bytes(2);\n    let k = Inner { \
         tag: 2, body: b2 };\n    o.inner = k;\n    drop o;\n    drop k;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(
        msg.contains("cannot be copied"),
        "expected CopyOfOwned message, got: {msg}"
    );
}

#[test]
fn owning_subrecord_refill_over_live_leaf_refuses_at_q054() {
    // Single live leaf in `o.inner`.
    let (codes, msg) = refusal(&module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    let i1 = Inner { tag: 1, body: b1 };\n    let o = Outer { \
         id: 9, inner: i1 };\n    let b2 = bytes(2);\n    let k = Inner { tag: 2, body: b2 };\n    \
         o.inner = move k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("still holds its buffer"), "{msg}");

    // One leaf dropped, sibling leaf still live in `o.inner`.
    let (codes, msg) = refusal(&module(
        OWNING_PAIR,
        "    let a1 = bytes(2);\n    let b1 = bytes(2);\n    let other = bytes(2);\n    let p1 = \
         Pair { a: a1, b: b1 };\n    let o = Outer { inner: p1, other: other };\n    drop \
         o.inner.a;\n    let a2 = bytes(2);\n    let b2 = bytes(2);\n    let k = Pair { a: a2, b: \
         b2 };\n    o.inner = move k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("still holds its buffer"), "{msg}");
}

#[test]
fn owning_subrecord_refill_from_hollow_moved_or_dropped_source_refuses_at_q054() {
    // `k` already dropped.
    let (codes, _) = refusal(&module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    let i1 = Inner { tag: 1, body: b1 };\n    let o = Outer { \
         id: 9, inner: i1 };\n    drop o.inner.body;\n    let b2 = bytes(2);\n    let k = Inner { \
         tag: 2, body: b2 };\n    drop k;\n    o.inner = move k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // `k` already whole-moved.
    let (codes, _) = refusal(&module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    let i1 = Inner { tag: 1, body: b1 };\n    let o = Outer { \
         id: 9, inner: i1 };\n    drop o.inner.body;\n    let b2 = bytes(2);\n    let k = Inner { \
         tag: 2, body: b2 };\n    let k2 = move k;\n    o.inner = move k;\n    drop k2;\n    drop \
         o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // `k` has a hole (one leaf dropped).
    let (codes, _) = refusal(&module(
        OWNING_PAIR,
        "    let a1 = bytes(2);\n    let b1 = bytes(2);\n    let other = bytes(2);\n    let p1 = \
         Pair { a: a1, b: b1 };\n    let o = Outer { inner: p1, other: other };\n    drop \
         o.inner.a;\n    drop o.inner.b;\n    let a2 = bytes(2);\n    let b2 = bytes(2);\n    let \
         k = Pair { a: a2, b: b2 };\n    drop k.a;\n    o.inner = move k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // `k` has a hole (one leaf moved out).
    let (codes, _) = refusal(&module(
        OWNING_PAIR,
        "    let a1 = bytes(2);\n    let b1 = bytes(2);\n    let other = bytes(2);\n    let p1 = \
         Pair { a: a1, b: b1 };\n    let o = Outer { inner: p1, other: other };\n    drop \
         o.inner.a;\n    drop o.inner.b;\n    let a2 = bytes(2);\n    let b2 = bytes(2);\n    let \
         k = Pair { a: a2, b: b2 };\n    let taken = k.a;\n    drop taken;\n    o.inner = move \
         k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
}

#[test]
fn use_after_refill_of_source_and_fields_refuses_at_q054() {
    for follow_up in [
        "    let t = k.tag;\n    t |> print dec;\n",
        "    k.tag = 5;\n",
        "    let v = k.body[0];\n    v |> print dec;\n",
        "    let c = k.body;\n    drop c;\n",
        "    drop k;\n",
        "    drop k.body;\n",
        "    let k2 = move k;\n    drop k2;\n",
    ] {
        let (codes, _) = refusal(&module(
            OWNING_NESTED,
            &format!(
                "    let b1 = bytes(2);\n    let i1 = Inner {{ tag: 1, body: b1 }};\n    let o = \
                 Outer {{ id: 9, inner: i1 }};\n    drop o.inner.body;\n    let b2 = bytes(2);\n    \
                 let k = Inner {{ tag: 2, body: b2 }};\n    o.inner = move k;\n{follow_up}    \
                 drop o;\n"
            ),
        ));
        assert_eq!(codes, vec!["Q054"], "follow-up: {follow_up}");
    }

    // Forgetting `drop o;` after refill leaks the refilled buffer.
    let (codes, _) = refusal(&module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    let i1 = Inner { tag: 1, body: b1 };\n    let o = Outer { \
         id: 9, inner: i1 };\n    drop o.inner.body;\n    let b2 = bytes(2);\n    let k = Inner { \
         tag: 2, body: b2 };\n    o.inner = move k;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
}

#[test]
fn type_mismatch_and_scalar_move_refuse_at_q052() {
    // Scalar sub-record type mismatch.
    let (codes, msg) = refusal(&module(
        SCALAR_MISMATCH,
        "    let i = Inner { a: 1 };\n    let k = Other { a: 2 };\n    let o = Outer { inner: i \
         };\n    o.inner = k;\n",
    ));
    assert_eq!(codes, vec!["Q052"]);
    assert!(
        msg.contains("declared `Inner` and is supplied a `Other`"),
        "{msg}"
    );

    // Owning sub-record type mismatch with `move`.
    let (codes, msg) = refusal(&module(
        MISMATCH,
        "    let b1 = bytes(2);\n    let i = Inner { body: b1 };\n    let o = Outer { inner: i \
         };\n    drop o.inner.body;\n    let b2 = bytes(2);\n    let k = Other { body: b2 };\n    \
         o.inner = move k;\n    drop k;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q052"]);
    assert!(
        msg.contains("declared `Inner` and is supplied a `Other`"),
        "{msg}"
    );

    // `move` on a scalar sub-record refuses at Q052.
    let (codes, _) = refusal(&module(
        SCALAR_NESTED,
        "    let i = Inner { a: 1, b: 2 };\n    let k = Inner { a: 3, b: 4 };\n    let o = Outer \
         { tag: 7, inner: i };\n    o.inner = move k;\n",
    ));
    assert_eq!(codes, vec!["Q052"]);
}

fn run_native(source: &str, _label: &str) -> (Vec<String>, Vec<String>) {
    #[cfg(target_os = "windows")]
    {
        let run = windows_c::run(source, None, &[]);
        assert!(
            run.status.success(),
            "emitted program failed:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let out = String::from_utf8(run.stdout)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        let err = String::from_utf8(run.stderr)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        (out, err)
    }

    #[cfg(not(target_os = "windows"))]
    {
        use std::process::Command;
        let directory = std::env::temp_dir().join(format!(
            "qcore-record-field-whole-write-{_label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let generated = directory.join("generated.c");
        let binary = directory.join("generated");
        std::fs::write(&generated, source).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "cc".to_owned());
        let compile = Command::new(&compiler)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-g",
                "-O0",
                "-fsanitize=address,undefined",
                "-fno-omit-frame-pointer",
            ])
            .arg(&generated)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "C compiler rejected the emitted program:\n{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let run = Command::new(&binary)
            .env(
                "ASAN_OPTIONS",
                if cfg!(target_os = "macos") {
                    "detect_leaks=0:halt_on_error=1"
                } else {
                    "detect_leaks=1:halt_on_error=1"
                },
            )
            .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "emitted program failed under ASan/UBSan/LSan:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let out = String::from_utf8(run.stdout)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        let err = String::from_utf8(run.stderr)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect();
        std::fs::remove_dir_all(directory).unwrap();
        (out, err)
    }
}

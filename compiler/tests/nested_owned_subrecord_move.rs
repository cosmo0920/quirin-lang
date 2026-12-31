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
//! for whole owning sub-record move-outs (`let j = o.inner;`, card
//! `W48-QR-NESTED-OWNED-SUBRECORD-MOVE`).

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
        &[SourceFile::new("nested_owned_subrecord_move.qcore", source)],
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
        "#import std.buffer;\n#import std.string;\n#import std.fmt;\n#import std.io;\n\n{declaration}\n\nfn main() -> unit \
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

const OWNING_NESTED: &str =
    "type Inner { tag: i32, body: bytes }\ntype Outer { id: i32, inner: Inner }";
const OWNING_PAIR: &str =
    "type Pair { a: bytes, b: bytes }\ntype Outer { inner: Pair, other: bytes }";
const DEEP_OWNING: &str = "type Leaf { body: bytes }\ntype Mid { leaf: Leaf, tag: i32 }\ntype Top { mid: Mid, extra: bytes }";

#[test]
fn owning_subrecord_move_out_checks_emits_c_and_runs_natively() {
    let source = module(
        OWNING_NESTED,
        "    let b = bytes(4);\n    b[0] = 17;\n    b[3] = 42;\n    let i = Inner { tag: 5, \
         body: b };\n    let o = Outer { id: 9, inner: i };\n    let j = o.inner;\n    let id = \
         o.id;\n    drop o;\n    let tag = j.tag;\n    let v0 = j.body[0];\n    let v3 = \
         j.body[3];\n    j.body[1] = 88;\n    let v1 = j.body[1];\n    let n = extent(j.body);\n    \
         id |> print dec;\n    tag |> print dec;\n    v0 |> print dec;\n    v1 |> print dec;\n    \
         v3 |> print dec;\n    n |> print dec;\n    drop j;\n",
    );
    let compiled = compile(&source).expect("owning sub-record move-out must be admitted");
    let program = lowered(&compiled);
    assert!(
        program.events.iter().any(|event| matches!(
            event,
            BufferEvent::Field { binding, record, path }
                if binding == "j" && record == "o" && path.as_slice() == ["inner"]
        )),
        "expected Field event for `let j = o.inner;`"
    );
    let ops = std_buffer::custody_operations(program);
    assert!(
        ops.contains(&OwnershipOp::MoveOutRecord {
            from: FieldPath::nested("o".to_owned(), vec!["inner".to_owned()]),
            to: "j".to_owned(),
        }),
        "expected OwnershipOp::MoveOutRecord in custody operations: {ops:?}"
    );
    assert_eq!(stdout(&compiled), vec!["9", "5", "17", "88", "42", "4"]);

    let emitted = compiled
        .c_source
        .as_deref()
        .expect("buffer route emits C11");
    assert!(
        emitted.contains("r_j = r_o.f_inner;"),
        "expected C struct move-out in emitted C:\n{emitted}"
    );
    assert_eq!(
        emitted.matches("qcore_bytes_drop(r_").count(),
        1,
        "only `j.body` is freed (never `o.inner.body`):\n{emitted}"
    );
    assert!(
        !emitted.contains("qcore_bytes_drop(r_o.f_inner"),
        "parent drop must skip moved-out sub-record leaf:\n{emitted}"
    );

    let (native_out, native_err) = run_native(emitted, "owning_subrecord_move_out");
    assert_eq!(native_out, vec!["9", "5", "17", "88", "42", "4"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn multi_leaf_and_sibling_parent_drop_runs_natively() {
    let source = module(
        OWNING_PAIR,
        "    let a = bytes(2);\n    a[0] = 11;\n    let b = bytes(3);\n    b[2] = 22;\n    let \
         other = bytes(2);\n    other[1] = 33;\n    let p = Pair { a: a, b: b };\n    let o = \
         Outer { inner: p, other: other };\n    let j = o.inner;\n    let vo = o.other[1];\n    \
         drop o;\n    let va = j.a[0];\n    let vb = j.b[2];\n    vo |> print dec;\n    va |> \
         print dec;\n    vb |> print dec;\n    drop j;\n",
    );
    let compiled = compile(&source).expect("multi-leaf move-out with sibling must be admitted");
    assert_eq!(stdout(&compiled), vec!["33", "11", "22"]);

    let emitted = compiled.c_source.as_deref().unwrap();
    assert_eq!(
        emitted.matches("qcore_bytes_drop(r_").count(),
        3,
        "o.other freed on drop o, j.a and j.b freed on drop j:\n{emitted}"
    );
    assert!(
        emitted.contains("qcore_bytes_drop(r_o.f_other);"),
        "parent drop must free remaining live sibling:\n{emitted}"
    );
    assert!(
        !emitted.contains("qcore_bytes_drop(r_o.f_inner"),
        "parent drop must not free moved-out sub-record leaves:\n{emitted}"
    );

    let (native_out, native_err) = run_native(emitted, "multi_leaf_sibling");
    assert_eq!(native_out, vec!["33", "11", "22"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn deep_nested_move_out_and_refill_roundtrip_runs_natively() {
    // Chained 3-level move-out: `let m = t.mid; let l = m.leaf;`.
    let chained = module(
        DEEP_OWNING,
        "    let b = bytes(2);\n    b[0] = 61;\n    let e = bytes(2);\n    e[0] = 72;\n    let \
         l0 = Leaf { body: b };\n    let m0 = Mid { leaf: l0, tag: 3 };\n    let t = Top { mid: \
         m0, extra: e };\n    let m = t.mid;\n    let ve = t.extra[0];\n    drop t;\n    let \
         tag = m.tag;\n    let l = m.leaf;\n    drop m;\n    let vb = l.body[0];\n    ve |> \
         print dec;\n    tag |> print dec;\n    vb |> print dec;\n    drop l;\n",
    );
    let compiled = compile(&chained).expect("chained deep move-out must be admitted");
    assert_eq!(stdout(&compiled), vec!["72", "3", "61"]);
    let emitted = compiled.c_source.as_deref().unwrap();
    let (native_out, native_err) = run_native(emitted, "chained_deep_move_out");
    assert_eq!(native_out, vec!["72", "3", "61"]);
    assert!(native_err.is_empty(), "{native_err:?}");

    // Move out `let j = o.inner;`, then refill `o.inner = move k;`, drop both.
    let refill = module(
        OWNING_NESTED,
        "    let b1 = bytes(2);\n    b1[0] = 10;\n    let i1 = Inner { tag: 1, body: b1 };\n    \
         let o = Outer { id: 4, inner: i1 };\n    let j = o.inner;\n    let b2 = bytes(2);\n    \
         b2[0] = 20;\n    let k = Inner { tag: 2, body: b2 };\n    o.inner = move k;\n    let \
         v_old = j.body[0];\n    let v_new = o.inner.body[0];\n    v_old |> print dec;\n    \
         v_new |> print dec;\n    drop j;\n    drop o;\n",
    );
    let compiled = compile(&refill).expect("move-out followed by refill must be admitted");
    assert_eq!(stdout(&compiled), vec!["10", "20"]);
    let emitted = compiled.c_source.as_deref().unwrap();
    let (native_out, native_err) = run_native(emitted, "move_out_then_refill");
    assert_eq!(native_out, vec!["10", "20"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn double_move_and_move_after_leaf_hole_refuse_at_q054() {
    // Moving the same sub-record twice refuses.
    let (codes, msg) = refusal(&module(
        OWNING_NESTED,
        "    let b = bytes(2);\n    let i = Inner { tag: 1, body: b };\n    let o = Outer { id: \
         1, inner: i };\n    let j = o.inner;\n    let k = o.inner;\n    drop j;\n    drop k;\n    \
         drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("after move"), "{msg}");

    // Moving a sub-record after one of its leaves was moved out refuses.
    let (codes, msg) = refusal(&module(
        OWNING_PAIR,
        "    let a = bytes(2);\n    let b = bytes(2);\n    let other = bytes(2);\n    let p = \
         Pair { a: a, b: b };\n    let o = Outer { inner: p, other: other };\n    let taken = \
         o.inner.a;\n    let j = o.inner;\n    drop taken;\n    drop j;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("after move"), "{msg}");

    // Moving a sub-record after one of its leaves was dropped refuses.
    let (codes, msg) = refusal(&module(
        OWNING_PAIR,
        "    let a = bytes(2);\n    let b = bytes(2);\n    let other = bytes(2);\n    let p = \
         Pair { a: a, b: b };\n    let o = Outer { inner: p, other: other };\n    drop \
         o.inner.b;\n    let j = o.inner;\n    drop j;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("after drop"), "{msg}");

    // Moving a sub-record out of a dropped parent refuses.
    let (codes, msg) = refusal(&module(
        OWNING_NESTED,
        "    let b = bytes(2);\n    let i = Inner { tag: 1, body: b };\n    let o = Outer { id: \
         1, inner: i };\n    drop o;\n    let j = o.inner;\n    drop j;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(msg.contains("after drop"), "{msg}");
}

#[test]
fn use_after_move_out_and_leak_refuse_at_q054() {
    // Reading, writing, moving, or dropping a moved-out leaf on `o` refuses.
    for follow_up in [
        "    let v = o.inner.body[0];\n    v |> print dec;\n",
        "    o.inner.body[0] = 1;\n",
        "    let n = extent(o.inner.body);\n    n |> print dec;\n",
        "    let taken = o.inner.body;\n    drop taken;\n",
        "    drop o.inner.body;\n",
    ] {
        let (codes, msg) = refusal(&module(
            OWNING_NESTED,
            &format!(
                "    let b = bytes(2);\n    let i = Inner {{ tag: 1, body: b }};\n    let o = \
                 Outer {{ id: 1, inner: i }};\n    let j = o.inner;\n{follow_up}    drop j;\n    \
                 drop o;\n"
            ),
        ));
        assert_eq!(codes, vec!["Q054"], "follow-up: {follow_up}");
        assert!(msg.contains("after move"), "follow-up: {follow_up}: {msg}");
    }

    // Forgetting `drop j;` leaks the moved-out sub-record's owned leaf.
    let (codes, _) = refusal(&module(
        OWNING_NESTED,
        "    let b = bytes(2);\n    let i = Inner { tag: 1, body: b };\n    let o = Outer { id: \
         1, inner: i };\n    let j = o.inner;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // Using the moved-out owning sub-record inside a `for` loop still refuses
    // at `OWNED-FIELD-LOOP-BODY`.
    let (codes, msg) = refusal(&module(
        OWNING_NESTED,
        "    let b = bytes(2);\n    let i = Inner { tag: 1, body: b };\n    let o = Outer { id: \
         1, inner: i };\n    let j = o.inner;\n    for k in 0..2 {\n        j.tag = k;\n    }\n    \
         drop j;\n    drop o;\n",
    ));
    assert_eq!(codes, vec!["Q051"]);
    assert!(msg.contains("OWNED-FIELD-LOOP-BODY"), "{msg}");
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
            "qcore-nested-owned-subrecord-move-{_label}-{}-{}",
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

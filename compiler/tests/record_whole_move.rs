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
//! for whole-record moves (`let g = move f;`, card `W48-QR-RECORD-WHOLE-MOVE`).

#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::ownership::OwnershipOp;
use qcore_core::std_buffer::{self, BufferEvent, BufferProgram};

fn compile(
    source: &str,
) -> Result<qcore_compiler::CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("record_whole_move.qcore", source)],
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

const FRAME: &str = "type Frame { tag: i32, body: bytes }";
const NESTED: &str = "type Inner { body: bytes }\ntype Outer { tag: i32, inner: Inner }";
const SCALARS: &str = "type Point { x: i32, y: i32 }";

#[test]
fn whole_record_move_checks_emits_c_and_runs_natively() {
    let source = module(
        FRAME,
        "    let b = bytes(4);\n    b[0] = 42;\n    let f = Frame { tag: 7, body: b };\n    let g \
         = move f;\n    g.body[1] = 99;\n    let t = g.tag;\n    let v0 = g.body[0];\n    let v1 \
         = g.body[1];\n    t |> print dec;\n    v0 |> print dec;\n    v1 |> print dec;\n    drop \
         g;\n",
    );
    let compiled = compile(&source).expect("whole-record move must be admitted");
    let program = lowered(&compiled);
    assert!(
        program.events.iter().any(|event| matches!(
            event,
            BufferEvent::MoveBind { binding, source } if binding == "g" && source == "f"
        )),
        "expected MoveBind event for `let g = move f;`"
    );
    let ops = std_buffer::custody_operations(program);
    assert!(
        ops.contains(&OwnershipOp::MoveRecord {
            from: "f".to_owned(),
            to: "g".to_owned(),
        }),
        "expected OwnershipOp::MoveRecord in custody operations: {ops:?}"
    );
    assert_eq!(stdout(&compiled), vec!["7", "42", "99"]);

    let emitted = compiled
        .c_source
        .as_deref()
        .expect("buffer route emits C11");
    assert!(
        emitted.contains("struct qcore_record_Frame r_g = r_f;"),
        "expected C struct move assignment in emitted C:\n{emitted}"
    );
    assert_eq!(
        emitted.matches("qcore_bytes_drop(r_").count(),
        1,
        "buffer must be freed exactly once (through `g`, never `f`):\n{emitted}"
    );
    assert!(
        emitted.contains("qcore_bytes_drop(r_g.f_body);"),
        "expected drop through moved destination `r_g.f_body`:\n{emitted}"
    );

    let (native_out, native_err) = run_native(emitted, "whole_move");
    assert_eq!(native_out, vec!["7", "42", "99"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn nested_owning_record_whole_move_runs_natively() {
    let source = module(
        NESTED,
        "    let b = bytes(2);\n    b[0] = 11;\n    let i = Inner { body: b };\n    let o = Outer \
         { tag: 5, inner: i };\n    let p = move o;\n    let t = p.tag;\n    let v = \
         p.inner.body[0];\n    t |> print dec;\n    v |> print dec;\n    drop p;\n",
    );
    let compiled = compile(&source).expect("nested owning record whole move must be admitted");
    assert_eq!(stdout(&compiled), vec!["5", "11"]);
    let emitted = compiled
        .c_source
        .as_deref()
        .expect("buffer route emits C11");
    let (native_out, native_err) = run_native(emitted, "nested_whole_move");
    assert_eq!(native_out, vec!["5", "11"]);
    assert!(native_err.is_empty(), "{native_err:?}");
}

#[test]
fn use_after_move_of_source_and_fields_refuses_at_q054() {
    // 1. Reading a scalar field of moved `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         let t = f.tag;\n    t |> print dec;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 2. Writing a scalar field of moved `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         f.tag = 9;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 3. Reading/loading through an owned field of moved `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         let v = f.body[0];\n    v |> print dec;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 4. Moving an owned field out of moved `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         let c = f.body;\n    drop c;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 5. Dropping moved `f` (would double-free if admitted).
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         drop f;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 6. Dropping a field of moved `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         drop f.body;\n    drop g;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 7. Double-move of `f`.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n    \
         let h = move f;\n    drop g;\n    drop h;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);

    // 8. Forgetting to drop `g` leaks the transferred buffer.
    let (codes, _) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = move f;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
}

#[test]
fn copy_without_move_still_refuses_at_q054_and_scalar_move_refuses_at_q052() {
    // Copy without `move` on an owning record stays refused at Q054.
    let (codes, message) = refusal(&module(
        FRAME,
        "    let b = bytes(4);\n    let f = Frame { tag: 7, body: b };\n    let g = f;\n    drop \
         f;\n",
    ));
    assert_eq!(codes, vec!["Q054"]);
    assert!(
        message.contains("cannot be copied"),
        "expected CopyOfOwned message, got: {message}"
    );

    // `move` on a record of scalars refuses fail-closed at Q052.
    let (codes, _) = refusal(&module(
        SCALARS,
        "    let b = bytes(2);\n    let p = Point { x: 1, y: 2 };\n    let q = move p;\n    drop \
         b;\n",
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
            "qcore-record-whole-move-{_label}-{}-{}",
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

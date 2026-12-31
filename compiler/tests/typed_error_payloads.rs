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

//! Card `W48-QR-TYPES-ERROR-PAYLOAD`: typed `own<Buffer<T>>` error variant
//! payloads across §G02t scalar types.
//!
//! Covers:
//! * Workers raising `own<Buffer<T>>` across representative §G02t types (`u8`,
//!   `i16`, `i64`, `u64`, `bool`, `f32`, `f64`, `usize`) plus plain
//!   `own<Buffer>` (`i32`, preserving byte-identical `ERROR_BUFFER` trace
//!   lines), collected and taken by the creator, read back, and dropped cleanly
//!   in both the reference evaluator and native Clang builds (ASan/UBSan/LSan).
//! * Worker-allocated fresh `own<Buffer<T>>` raised back through an error
//!   variant and taken/dropped by the creator.
//! * Fail-closed negative controls: payload type mismatch (`Buffer<U>` raised
//!   into `Buffer<T>`), using a taken typed error payload at the wrong type,
//!   leaked taken buffer, undelivered error payload, unsupported non-buffer
//!   error payloads, mixed payload types in one error row, and `usize` error
//!   payload without a recorded target.

#![cfg(any(target_os = "linux", target_os = "macos"))]
#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::task_execution::{
    TaskExecutionScript, execute_task_module, render_task_observation,
};
use std::fs;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

const IMPORTS: &str = "#import std.concurrency;\nconcurrency checked;\n";
const ENTRY_EFFECTS: &str = "alloc, throws<AllocError>, spawn, join, may_block";

const TRACK: &str = r#"
#include <stdio.h>
#include <stdlib.h>
static void *payload_alloc(size_t size, unsigned long long task, unsigned long long attempt) {
    (void)task;
    (void)attempt;
    void *p = malloc(size);
    fprintf(stderr, "PAYLOAD_ALLOC %p\n", p);
    return p;
}
static void payload_free(void *p) { fprintf(stderr, "PAYLOAD_FREE %p\n", p); free(p); }
#define QCORE_BUFFER_MALLOC_FOR_TASK(size, task, attempt) payload_alloc(size, task, attempt)
#define QCORE_BUFFER_FREE payload_free
"#;

fn host_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple: "x86_64-unknown-linux-gnu".into(),
        compiler: "the host C compiler".into(),
    }
}

fn compile_with(
    source: &str,
    target: Option<&RecordedTarget>,
) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(
        &[SourceFile::new("typed-error-payloads.qr", source)],
        &CompileOptions::default(),
        target,
    )
}

fn compiled(source: &str) -> CompiledModule {
    let module = compile_with(source, Some(&host_target()))
        .unwrap_or_else(|errors| panic!("refused:\n{errors:?}\n{source}"));
    assert!(
        matches!(
            module.execution_profile,
            SourceExecutionProfile::ScopedErrorPayloadV1
                | SourceExecutionProfile::ScopedReadSharesV1
        ),
        "a module whose error carries a typed Buffer must be published under the payload or read-share profile, got {:?}",
        module.execution_profile
    );
    module
}

fn refused_with(source: &str, target: Option<&RecordedTarget>, code: &str, needle: &str) {
    let errors = compile_with(source, target).expect_err(source);
    assert!(
        errors
            .iter()
            .any(|d| d.code == code && d.message.contains(needle)),
        "expected {code} containing `{needle}` for:\n{source}\ngot: {errors:?}"
    );
}

fn refused(source: &str, code: &str, needle: &str) {
    refused_with(source, Some(&host_target()), code, needle);
}

fn run_native(module: &CompiledModule, header: &str) -> Output {
    let directory = std::env::temp_dir().join(format!(
        "qcore-w48-err-payload-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&directory).unwrap();
    let c = directory.join("module.c");
    let executable = directory.join("module");
    let fault = directory.join("fault.h");
    fs::write(&c, module.c_source.as_ref().unwrap()).unwrap();
    fs::write(&fault, header).unwrap();
    let mut compiler =
        Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()));
    compiler.args([
        "-std=c11",
        "-pthread",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-g",
        "-O0",
        "-fno-omit-frame-pointer",
        "-fsanitize=address,undefined",
    ]);
    if cfg!(target_os = "macos") {
        compiler.arg("-I").arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/apple-threads"
        ));
    }
    #[cfg(target_os = "linux")]
    {
        let binding = directory.join("asan_pthread_binding.h");
        fs::write(&binding, thread_sanitizer::PTHREAD_BINDING).unwrap();
        compiler.arg("-include").arg(binding);
    }
    let compiled = compiler
        .arg("-include")
        .arg(&fault)
        .arg(&c)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "the C compiler rejected the emitted typed error-payload program:\n{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let output = Command::new(&executable)
        .env(
            "ASAN_OPTIONS",
            if !cfg!(target_os = "macos") {
                "detect_leaks=1:halt_on_error=1"
            } else {
                "detect_leaks=0:halt_on_error=1"
            },
        )
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .output()
        .unwrap();
    fs::remove_dir_all(directory).unwrap();
    assert!(
        output.status.success(),
        "the emitted typed error-payload program failed under ASan/UBSan/LSan:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn heap(output: &Output) -> (Vec<String>, Vec<String>) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let collect = |prefix: &str| {
        stderr
            .lines()
            .filter_map(|line| line.strip_prefix(prefix).map(ToOwned::to_owned))
            .collect::<Vec<_>>()
    };
    (collect("PAYLOAD_ALLOC "), collect("PAYLOAD_FREE "))
}

fn reference_trace(module: &CompiledModule, spawn: bool, allocations: &[bool]) -> String {
    render_task_observation(
        &execute_task_module(
            module.checked.as_scoped_tasks().unwrap(),
            &TaskExecutionScript {
                spawn_outcomes: vec![spawn],
                allocation_outcomes: allocations.to_vec(),
                join_outcomes: vec![],
            },
        )
        .unwrap(),
    )
}

/// Parent allocates `Buffer<T>` with `initial`, moves it to a worker that
/// rewrites it to `updated` and raises `Recovery::Failed(payload)`. The parent
/// takes the payload via `qcore_error_payload`, reads it back at type `T`, and
/// drops it cleanly.
fn round_trip_program(ty_name: &str, initial: &str, updated: &str) -> String {
    let buf_type = format!("own<Buffer<{ty_name}>>");
    format!(
        "{IMPORTS}error Recovery {{ Failed({buf_type}); }}
fn worker(payload: {buf_type} use one) -> i32 effects {{ alloc, throws<Recovery> }} {{
  match qcore_buffer_new(0) {{
    Result::Ok {{ value: scratch }} => {{
      drop scratch;
      let next: {ty_name} = {updated};
      let wrote = qcore_buffer_write(payload, next);
      raise Recovery::Failed(payload);
    }}
    Result::Err {{ error: exhausted }} => {{
      drop payload;
      return 0;
    }}
  }}
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let init: {ty_name} = {initial};
  let buffer = qcore_buffer_new(init)?;
  thread scope s {{
    match spawn s worker(move buffer) {{
      Result::Ok {{ value: handle }} => {{
        match join move handle {{
          Result::Ok {{ value: seen }} => {{
            return seen;
          }}
          Result::Err {{ error: failure }} => {{
            let recovered = qcore_error_payload(failure);
            let value: {ty_name} = qcore_buffer_read(recovered);
            drop recovered;
            return 0;
          }}
        }}
      }}
      Result::Err {{ error: refused }} => {{
        drop buffer;
        return 1;
      }}
    }}
  }}
}}"
    )
}

#[test]
fn typed_error_payloads_round_trip_reference_and_native() {
    let f32_expected = format!("F32 {}", qcore_core::scalar_floats::of_f32(1.5));
    let f64_expected = format!("F64 {}", qcore_core::scalar_floats::of_f64(-3.25));
    let cases: &[(&str, ScalarType, &str, &str, &str)] = &[
        ("u8", ScalarType::U8, "7", "200", "U8 200"),
        ("i16", ScalarType::I16, "12", "-1234", "I16 -1234"),
        (
            "i64",
            ScalarType::I64,
            "100",
            "-9000000000000",
            "I64 -9000000000000",
        ),
        (
            "u64",
            ScalarType::U64,
            "1",
            "123456789012345",
            "U64 123456789012345",
        ),
        ("bool", ScalarType::Bool, "false", "true", "BOOL true"),
        ("f32", ScalarType::F32, "0.5", "1.5", &f32_expected),
        ("f64", ScalarType::F64, "1.0", "-3.25", &f64_expected),
        ("usize", ScalarType::Usize, "16", "1024", "USIZE 1024"),
    ];

    for &(ty_name, scalar_ty, initial, updated, expected_read) in cases {
        let source = round_trip_program(ty_name, initial, updated);
        let module = compiled(&source);

        // Verify per-tag payload ScalarType recorded in TaskFunction::error_payloads.
        let checked = module.checked.as_scoped_tasks().unwrap();
        let worker = checked
            .module()
            .functions
            .values()
            .find(|f| f.name == "worker")
            .expect("worker function");
        assert_eq!(
            worker.error_payloads.get("Recovery::Failed").copied(),
            Some(scalar_ty),
            "per-tag error payload type mismatch for {ty_name}"
        );

        // Reference evaluator: raise -> join -> take -> read -> drop.
        let trace = reference_trace(&module, true, &[]);
        let line = |needle: &str| {
            trace
                .lines()
                .position(|entry| entry == needle)
                .unwrap_or_else(|| panic!("missing `{needle}` for {ty_name} in:\n{trace}"))
        };
        assert_eq!(
            trace
                .matches("QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1\n")
                .count(),
            1,
            "{ty_name}:\n{trace}"
        );
        let read_line = format!("QCORE_BUFFER_READ 0 1 {expected_read}");
        assert!(
            line("QCORE_TASK_JOIN 1") < line(&read_line),
            "{ty_name}:\n{trace}"
        );
        assert!(
            line(&read_line) < line("QCORE_BUFFER_DROP 0 1"),
            "{ty_name}:\n{trace}"
        );
        assert_eq!(
            trace.matches("QCORE_BUFFER_DROP 0 1\n").count(),
            1,
            "{ty_name}:\n{trace}"
        );

        // Spawn failure control: parent retains ownership and drops cleanly.
        let spawn_failed = reference_trace(&module, false, &[true]);
        assert!(!spawn_failed.contains("ERROR_BUFFER"), "{ty_name}");
        assert_eq!(
            spawn_failed.matches("QCORE_BUFFER_DROP 0 1\n").count(),
            1,
            "{ty_name}:\n{spawn_failed}"
        );

        // Native Clang build under ASan/UBSan/LSan: payload + scratch both freed.
        let output = run_native(&module, TRACK);
        assert!(output.stdout.is_empty(), "{ty_name}");
        let (mut allocated, mut freed) = heap(&output);
        allocated.sort();
        freed.sort();
        assert_eq!(allocated.len(), 2, "{ty_name}: {output:?}");
        assert_eq!(allocated, freed, "{ty_name}: {output:?}");
    }
}

#[test]
fn plain_i32_error_payload_keeps_byte_identical_trace_line() {
    let source = format!(
        "{IMPORTS}error Recovery {{ Failed(own<Buffer>); }}
fn worker(payload: own<Buffer> use one) -> i32 effects {{ alloc, throws<Recovery> }} {{
  match qcore_buffer_new(0) {{
    Result::Ok {{ value: scratch }} => {{
      drop scratch;
      raise Recovery::Failed(payload);
    }}
    Result::Err {{ error: exhausted }} => {{
      drop payload;
      return 0;
    }}
  }}
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let buffer = qcore_buffer_new(42)?;
  thread scope s {{
    match spawn s worker(move buffer) {{
      Result::Ok {{ value: handle }} => {{
        match join move handle {{
          Result::Ok {{ value: seen }} => {{ return seen; }}
          Result::Err {{ error: failure }} => {{
            let recovered = qcore_error_payload(failure);
            let value = qcore_buffer_read(recovered);
            drop recovered;
            return value;
          }}
        }}
      }}
      Result::Err {{ error: refused }} => {{ drop buffer; return 0; }}
    }}
  }}
}}"
    );
    let module = compiled(&source);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ScopedErrorPayloadV1
    );
    let trace = reference_trace(&module, true, &[]);
    assert!(
        trace.contains("QCORE_TASK_RESULT 1 ERROR_BUFFER Recovery::Failed 1\n"),
        "{trace}"
    );
    assert!(trace.contains("QCORE_BUFFER_READ 0 1 42\n"), "{trace}");
    let output = run_native(&module, TRACK);
    let (mut allocated, mut freed) = heap(&output);
    allocated.sort();
    freed.sort();
    assert_eq!(allocated.len(), 2);
    assert_eq!(allocated, freed);
}

#[test]
fn worker_fresh_typed_buffer_raised_as_error_payload() {
    let source = format!(
        "{IMPORTS}error Made {{ Carrying(own<Buffer<u64>>); }}
fn worker() -> i32 effects {{ alloc, throws<AllocError>, throws<Made> }} {{
  let init: u64 = 999999999999;
  let fresh = qcore_buffer_new(init)?;
  raise Made::Carrying(fresh);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  thread scope s {{
    match spawn s worker() {{
      Result::Ok {{ value: handle }} => {{
        match join move handle {{
          Result::Ok {{ value: seen }} => {{ return seen; }}
          Result::Err {{ error: failure }} => {{
            let recovered = qcore_error_payload(failure);
            let value: u64 = qcore_buffer_read(recovered);
            drop recovered;
            return 0;
          }}
        }}
      }}
      Result::Err {{ error: refused }} => {{ return 1; }}
    }}
  }}
}}"
    );
    // Note: worker mixes payload-free AllocError with payload-carrying Made,
    // which is refused at Q300 by the uniform-row rule. Verify that a worker
    // using `match qcore_buffer_new` without `throws<AllocError>` succeeds.
    refused(
        &source,
        "Q300",
        "a declared error row must carry an owned payload on every variant or on none",
    );

    let clean = format!(
        "{IMPORTS}error Made {{ Carrying(own<Buffer<u64>>); }}
fn worker() -> i32 effects {{ alloc, throws<Made> }} {{
  let init: u64 = 999999999999;
  match qcore_buffer_new(init) {{
    Result::Ok {{ value: fresh }} => {{
      raise Made::Carrying(fresh);
    }}
    Result::Err {{ error: oom }} => {{
      return 1;
    }}
  }}
}}
fn main() -> i32 effects {{ spawn, join, may_block }} {{
  thread scope s {{
    match spawn s worker() {{
      Result::Ok {{ value: handle }} => {{
        match join move handle {{
          Result::Ok {{ value: seen }} => {{ return seen; }}
          Result::Err {{ error: failure }} => {{
            let recovered = qcore_error_payload(failure);
            let value: u64 = qcore_buffer_read(recovered);
            drop recovered;
            return 0;
          }}
        }}
      }}
      Result::Err {{ error: refused }} => {{ return 1; }}
    }}
  }}
}}"
    );
    let module = compiled(&clean);
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ScopedErrorPayloadV1
    );
    let trace = reference_trace(&module, true, &[]);
    assert!(
        trace.contains("QCORE_TASK_RESULT 1 ERROR_BUFFER Made::Carrying 4294967297\n"),
        "{trace}"
    );
    assert!(
        trace.contains("QCORE_BUFFER_READ 0 4294967297 U64 999999999999\n"),
        "{trace}"
    );
    let output = run_native(&module, TRACK);
    let (allocated, freed) = heap(&output);
    assert_eq!(allocated.len(), 1);
    assert_eq!(allocated, freed);
}

#[test]
fn fail_closed_negative_controls() {
    // 1. Raising Buffer<U> into a variant expecting Buffer<T> (U != T).
    refused(
        &format!(
            "{IMPORTS}error Recovery {{ Failed(own<Buffer<u8>>); }}
fn worker(p: own<Buffer<u16>> use one) -> i32 effects {{ throws<Recovery> }} {{
  raise Recovery::Failed(p);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let v: u16 = 5;
  let b = qcore_buffer_new(v)?;
  drop b;
  return 0;
}}"
        ),
        "Q500",
        "an error payload requires own<Buffer<u8>>",
    );

    // Plain `own<Buffer>` (i32) raised into `own<Buffer<u8>>`.
    refused(
        &format!(
            "{IMPORTS}error Recovery {{ Failed(own<Buffer<u8>>); }}
fn worker(p: own<Buffer> use one) -> i32 effects {{ throws<Recovery> }} {{
  raise Recovery::Failed(p);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let b = qcore_buffer_new(5)?;
  drop b;
  return 0;
}}"
        ),
        "Q500",
        "an error payload requires own<Buffer<u8>>",
    );

    // `own<Buffer<u8>>` raised into plain `own<Buffer>` (i32).
    refused(
        &format!(
            "{IMPORTS}error Recovery {{ Failed(own<Buffer>); }}
fn worker(p: own<Buffer<u8>> use one) -> i32 effects {{ throws<Recovery> }} {{
  raise Recovery::Failed(p);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let v: u8 = 5;
  let b = qcore_buffer_new(v)?;
  drop b;
  return 0;
}}"
        ),
        "Q500",
        "an error payload requires own<Buffer>",
    );

    // `f64` raised into `f32`.
    refused(
        &format!(
            "{IMPORTS}error Recovery {{ Failed(own<Buffer<f32>>); }}
fn worker(p: own<Buffer<f64>> use one) -> i32 effects {{ throws<Recovery> }} {{
  raise Recovery::Failed(p);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let v: f64 = 1.5;
  let b = qcore_buffer_new(v)?;
  drop b;
  return 0;
}}"
        ),
        "Q500",
        "an error payload requires own<Buffer<f32>>",
    );

    // 2. Taking a typed error payload and using it at the wrong type.
    let base_u8 = round_trip_program("u8", "7", "200");
    refused(
        &base_u8.replace(
            "let value: u8 = qcore_buffer_read(recovered);",
            "let value: i32 = qcore_buffer_read(recovered);",
        ),
        "Q020",
        "local result does not match",
    );
    refused(
        &base_u8.replace(
            "let recovered = qcore_error_payload(failure);",
            "let recovered: own<Buffer<i64>> = qcore_error_payload(failure);",
        ),
        "Q020",
        "local result does not match",
    );

    // 3. Leaked taken buffer (omitting `drop recovered;`).
    refused(
        &base_u8.replace("drop recovered;", ""),
        "Q600",
        "discards a handle, unconsumed Result or owned buffer",
    );

    // 4. Undelivered error payload (returning without taking it).
    refused(
        &base_u8.replace(
            "let recovered = qcore_error_payload(failure);\n            let value: u8 = qcore_buffer_read(recovered);\n            drop recovered;",
            "",
        ),
        "Q600",
        "discards an undelivered error payload",
    );

    // 5. Unsupported non-buffer error payloads.
    for bad_decl in [
        "error Bad { V(u8); }",
        "error Bad { V(borrow<Buffer<u8>>); }",
        "error Bad { V(stack<u8>); }",
    ] {
        refused(
            &format!(
                "{IMPORTS}{bad_decl}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let b = qcore_buffer_new(0)?;
  drop b;
  return 0;
}}"
            ),
            "Q300",
            "task execution supports nominal error variants",
        );
    }

    // 6. Mixed payload types across variants in one declared error row.
    refused(
        &format!(
            "{IMPORTS}error Mixed {{ A(own<Buffer<u8>>); B(own<Buffer<i64>>); }}
fn worker(p: own<Buffer<u8>> use one) -> i32 effects {{ throws<Mixed> }} {{
  raise Mixed::A(p);
}}
fn main() -> i32 effects {{ {ENTRY_EFFECTS} }} {{
  let v: u8 = 1;
  let b = qcore_buffer_new(v)?;
  drop b;
  return 0;
}}"
        ),
        "Q300",
        "must carry one Buffer payload type across every variant",
    );

    // 7. `usize` error payload without a recorded target refuses fail-closed.
    let usize_prog = round_trip_program("usize", "16", "1024");
    refused_with(&usize_prog, None, "Q020", "usize");
}

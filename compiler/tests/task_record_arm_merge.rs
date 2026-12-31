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

//! Card `W48-QR-TASK-RECORD-ARM-MERGE`: joining record leaf slot maps across
//! continuing `match` arms on the scoped-task route.
//!
//! * A disagreeing scalar leaf gets a fresh join slot bound on each continuing
//!   arm immediately before its `Goto`, so the record stays `Live` and usable
//!   after the `match`.
//! * Nested scalar record fields join through the same flattened leaf map.
//! * Mixed records (scalar + owned `Buffer<T>`) join their disagreeing scalar
//!   leaves while keeping owned leaves under per-path task ledger checking.
//! * Fail-closed negative controls: an owned leaf moved on only one arm still
//!   refuses on post-merge use or leak; a whole-record move on one arm or an
//!   owned-leaf refill on one arm stays unsettled and refuses.
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_compiler::{CompileOptions, CompiledModule, FileDiagnostic, SourceFile, compile_files};
use qcore_core::task_execution::{
    TaskExecutionScript, execute_task_module, execute_with_source_lines,
};

#[cfg(target_os = "linux")]
static NEXT: AtomicU64 = AtomicU64::new(0);

const HEAD: &str = "#import std.concurrency;\nconcurrency checked;\n";
const IO_HEAD: &str =
    "#import std.concurrency;\n#import std.fmt;\n#import std.io;\nconcurrency checked;\n";

fn compile(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("task_record_arm_merge.qr", source)],
        &CompileOptions::default(),
    )
}

fn admitted(source: &str) -> CompiledModule {
    compile(source).unwrap_or_else(|errors| panic!("expected admission, got {errors:#?}"))
}

fn refused_with(source: &str, code: &str, needles: &[&str]) {
    let found: Vec<(String, String)> = match compile(source) {
        Ok(module) => panic!(
            "expected a refusal, admitted with profile {:?}",
            module.execution_profile
        ),
        Err(errors) => errors
            .into_iter()
            .map(|error| (error.code, error.message))
            .collect(),
    };
    assert!(
        found.iter().any(|(found, message)| found == code
            && needles.iter().all(|needle| message.contains(needle))),
        "expected {code} mentioning {needles:?}, got {found:#?}"
    );
}

fn reference_projections(module: &CompiledModule, spawn_outcomes: Vec<bool>) -> (String, String) {
    let composed = module.checked.as_composed_tasks().unwrap();
    execute_with_source_lines(
        composed.tasks(),
        &TaskExecutionScript {
            spawn_outcomes,
            allocation_outcomes: Vec::new(),
            join_outcomes: vec![],
        },
        &BTreeMap::new(),
        composed.sites(),
    )
    .unwrap()
    .projections()
}

fn reference_return_i32(module: &CompiledModule, spawn_outcomes: Vec<bool>) -> i32 {
    let checked = match &module.checked {
        qcore_compiler::CheckedSourceModule::ScopedTasks(checked) => checked,
        qcore_compiler::CheckedSourceModule::ComposedTasks(composed) => composed.tasks(),
        other => panic!("not a task module: {other:?}"),
    };
    let report = execute_task_module(
        checked,
        &TaskExecutionScript {
            spawn_outcomes,
            allocation_outcomes: Vec::new(),
            join_outcomes: vec![],
        },
    )
    .unwrap();
    match report.entry_outcome {
        qcore_core::task_execution::TaskOutcome::Value(
            qcore_core::task_execution::ScalarValue::I32(value),
        ) => value,
        other => panic!("expected i32 return, got {other:?}"),
    }
}

#[cfg(target_os = "linux")]
const SANITIZER_BUILDS: [(&str, &[&str]); 2] = [
    (
        "O0-asan-ubsan",
        &[
            "-O0",
            "-g",
            "-fsanitize=address,undefined",
            "-fno-sanitize-recover=all",
        ],
    ),
    (
        "O2-asan-ubsan",
        &[
            "-O2",
            "-g",
            "-fsanitize=address,undefined",
            "-fno-sanitize-recover=all",
        ],
    ),
];

#[cfg(target_os = "linux")]
const REFUSE_CREATION: &str = "#include <threads.h>\nstatic int qcore_refuse_create(thrd_t *thread, \
     int (*function)(void *), void *argument) {\n    (void)thread; (void)function; (void)argument;\n    \
     return thrd_error;\n}\n#define QCORE_TASK_CREATE qcore_refuse_create\n";

#[cfg(target_os = "linux")]
struct NativeRun {
    stdout: String,
    stderr: String,
    status: Option<i32>,
}

#[cfg(target_os = "linux")]
fn build_and_run_native(c: &str, flags: &[&str], prelude: Option<&str>) -> Result<NativeRun, String> {
    let dir = std::env::temp_dir().join(format!(
        "qcore-task-record-arm-merge-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let source = match prelude {
        Some(prelude) => format!("{prelude}{c}"),
        None => c.to_owned(),
    };
    std::fs::write(dir.join("main.c"), source).unwrap();
    let out = Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()))
        .args([
            "-std=c11",
            "-pthread",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
        ])
        .args(flags)
        .arg(dir.join("main.c"))
        .arg("-o")
        .arg(dir.join("main"))
        .output()
        .expect("Clang is required for this native check");
    if !out.status.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let run = Command::new(dir.join("main"))
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .env("ASAN_OPTIONS", "detect_leaks=1:halt_on_error=1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Ok(NativeRun {
        stdout: String::from_utf8(run.stdout).unwrap(),
        stderr: String::from_utf8(run.stderr).unwrap(),
        status: run.status.code(),
    })
}

#[cfg(target_os = "linux")]
fn verify_both_arms_native(module: &CompiledModule, label: &str) {
    let c = module.c_source.as_deref().expect("expected emitted C");
    let cases = [
        ("ok-arm", reference_projections(module, vec![true]), None),
        (
            "err-arm",
            reference_projections(module, vec![false]),
            Some(REFUSE_CREATION),
        ),
    ];
    for (arm, (expected_stdout, expected_stderr), prelude) in cases {
        for (build_name, flags) in SANITIZER_BUILDS {
            let run = build_and_run_native(c, flags, prelude)
                .unwrap_or_else(|err| panic!("{label} [{arm}] [{build_name}] compile failed:\n{err}"));
            assert_eq!(
                run.status,
                Some(0),
                "{label} [{arm}] [{build_name}] nonzero exit; stderr={}",
                run.stderr
            );
            assert_eq!(
                run.stdout, expected_stdout,
                "{label} [{arm}] [{build_name}] stdout mismatch"
            );
            assert_eq!(
                run.stderr, expected_stderr,
                "{label} [{arm}] [{build_name}] stderr mismatch"
            );
        }
    }
}

/// Scalar field written on one continuing `match` arm and unchanged on the
/// other: usable after the `match` on both arms, in both the reference
/// evaluator and native Clang ASan/UBSan/LSan builds.
#[test]
fn scalar_field_written_on_one_arm_merges_and_runs_both_arms() {
    let source = format!(
        "{IO_HEAD}\
         type Counter {{ a: i32, b: u16 }}\n\
         fn worker(x: i32) -> i32 {{\n\
             return x;\n\
         }}\n\
         fn main() -> i32 effects {{ spawn, join, may_block, mut, io, throws<IoError> }} {{\n\
             let init_b: u16 = 5;\n\
             let c = Counter {{ a: 10, b: init_b }};\n\
             thread scope s {{\n\
                 match spawn s worker(copy c.a) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         c.a = 42;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let after_a = c.a;\n\
                 let after_b = c.b;\n\
                 let line = fmt_line(\"a={{}} b={{}}\", after_a, after_b);\n\
                 io_write_stdout(line)?;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(
        reference_projections(&module, vec![true]),
        ("a=42 b=5\n".into(), String::new())
    );
    assert_eq!(
        reference_projections(&module, vec![false]),
        ("a=10 b=5\n".into(), String::new())
    );
    #[cfg(target_os = "linux")]
    verify_both_arms_native(&module, "scalar_field_written_on_one_arm");
}

/// Scalar fields written to different values on both continuing arms, plus
/// post-merge runtime arithmetic over the joined scalar leaf.
#[test]
fn scalar_fields_written_differently_on_both_arms_support_post_merge_arithmetic() {
    let source = format!(
        "{IO_HEAD}\
         type Pair {{ a: i32, tag: u16 }}\n\
         fn worker(x: i32) -> i32 {{\n\
             return x;\n\
         }}\n\
         fn main() -> i32 effects {{ spawn, join, may_block, mut, io, throws<IoError, ArithmeticError> }} {{\n\
             let t0: u16 = 1;\n\
             let p = Pair {{ a: 3, tag: t0 }};\n\
             thread scope s {{\n\
                 match spawn s worker(copy p.a) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let t1: u16 = 7;\n\
                         p.a = 100;\n\
                         p.tag = t1;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let t2: u16 = 9;\n\
                         p.a = 200;\n\
                         p.tag = t2;\n\
                     }}\n\
                 }}\n\
                 let a = p.a;\n\
                 let next = a + 5;\n\
                 let tag = p.tag;\n\
                 let line = fmt_line(\"next={{}} tag={{}}\", next, tag);\n\
                 io_write_stdout(line)?;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(
        reference_projections(&module, vec![true]),
        ("next=105 tag=7\n".into(), String::new())
    );
    assert_eq!(
        reference_projections(&module, vec![false]),
        ("next=205 tag=9\n".into(), String::new())
    );
    #[cfg(target_os = "linux")]
    verify_both_arms_native(&module, "scalar_fields_written_differently_on_both_arms");
}

/// Nested scalar record field modified on one arm: both the nested field and a
/// whole copy of the nested sub-record reflect the arm-selected value after
/// the `match`.
#[test]
fn nested_scalar_record_field_modified_on_one_arm_merges_cleanly() {
    let source = format!(
        "{IO_HEAD}\
         type Inner {{ x: i32, y: u8 }}\n\
         type Outer {{ tag: i32, inner: Inner }}\n\
         fn worker(v: i32) -> i32 {{\n\
             return v;\n\
         }}\n\
         fn main() -> i32 effects {{ spawn, join, may_block, mut, io, throws<IoError> }} {{\n\
             let y0: u8 = 4;\n\
             let inn = Inner {{ x: 11, y: y0 }};\n\
             let o = Outer {{ tag: 1, inner: inn }};\n\
             thread scope s {{\n\
                 match spawn s worker(copy o.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         o.inner.x = 77;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let copied = o.inner;\n\
                 let x = copied.x;\n\
                 let y = copied.y;\n\
                 let line = fmt_line(\"x={{}} y={{}}\", x, y);\n\
                 io_write_stdout(line)?;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(
        reference_projections(&module, vec![true]),
        ("x=77 y=4\n".into(), String::new())
    );
    assert_eq!(
        reference_projections(&module, vec![false]),
        ("x=11 y=4\n".into(), String::new())
    );
    #[cfg(target_os = "linux")]
    verify_both_arms_native(&module, "nested_scalar_record_field_modified_on_one_arm");
}

/// Record with both scalar and owned leaves where a scalar leaf changes on one
/// arm while the owned leaf stays intact: usable after the `match` and dropped
/// cleanly with zero leaks under ASan/LSan on both arms.
#[test]
fn mixed_scalar_and_owned_record_merges_scalar_and_drops_owned_cleanly() {
    let source = format!(
        "{IO_HEAD}\
         type Pair {{ a: i32, buf: own<Buffer<u8>> }}\n\
         fn reader(v: i32) -> i32 {{\n\
             return v;\n\
         }}\n\
         fn main() -> i32 effects {{ alloc, throws<AllocError, IoError>, spawn, join, may_block, mut, io }} {{\n\
             let seed: u8 = 9;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let p = Pair {{ a: 12, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s reader(copy p.a) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         p.a = 88;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let a = p.a;\n\
                 let v = qcore_buffer_read(p.buf);\n\
                 drop p;\n\
                 let line = fmt_line(\"a={{}} v={{}}\", a, v);\n\
                 io_write_stdout(line)?;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(
        reference_projections(&module, vec![true]),
        ("a=88 v=9\n".into(), String::new())
    );
    assert_eq!(
        reference_projections(&module, vec![false]),
        ("a=12 v=9\n".into(), String::new())
    );
    #[cfg(target_os = "linux")]
    verify_both_arms_native(&module, "mixed_scalar_and_owned_record");
}

/// Non-IO direct return value check in reference evaluator for both arms.
#[test]
fn scalar_arm_merge_returns_selected_value_without_io() {
    let source = format!(
        "{HEAD}\
         type Counter {{ a: i32 }}\n\
         fn worker(x: i32) -> i32 {{\n\
             return x;\n\
         }}\n\
         fn main() -> i32 effects {{ spawn, join, may_block, mut }} {{\n\
             let c = Counter {{ a: 5 }};\n\
             thread scope s {{\n\
                 match spawn s worker(copy c.a) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         c.a = 19;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let out = c.a;\n\
                 return out;\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(reference_return_i32(&module, vec![true]), 19);
    assert_eq!(reference_return_i32(&module, vec![false]), 5);
}

/// Fail-closed negative controls:
/// 1. Owned leaf moved on only one continuing arm and then used after the
///    `match` still refuses (`Q600`).
/// 2. Owned leaf moved on only one continuing arm and not dropped after the
///    `match` (leaked on the other arm) still refuses (`Q600`).
/// 3. Record moved whole on only one continuing arm still refuses (`Q600`).
/// 4. Owned leaf refilled on only one continuing arm (disagreeing owned slot)
///    stays unsettled and refuses (`Q600`).
#[test]
fn fail_closed_negative_controls_for_owned_leaves_and_whole_moves() {
    let owned_moved_one_arm_then_used = format!(
        "{HEAD}\
         type Pair {{ a: i32, buf: own<Buffer<u8>> }}\n\
         fn take(b: own<Buffer<u8>> use one) -> i32 {{\n\
             drop b;\n\
             return 0;\n\
         }}\n\
         fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block, mut }} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let p = Pair {{ a: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s take(move p.buf) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         p.a = 2;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let v = qcore_buffer_read(p.buf);\n\
                 drop p.buf;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    refused_with(
        &owned_moved_one_arm_then_used,
        "Q600",
        &["is not an initialized owned buffer"],
    );

    let owned_moved_one_arm_then_leaked = format!(
        "{HEAD}\
         type Pair {{ a: i32, buf: own<Buffer<u8>> }}\n\
         fn take(b: own<Buffer<u8>> use one) -> i32 {{\n\
             drop b;\n\
             return 0;\n\
         }}\n\
         fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block, mut }} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let p = Pair {{ a: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s take(move p.buf) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         p.a = 2;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let out = p.a;\n\
                 return out;\n\
             }}\n\
         }}\n"
    );
    refused_with(&owned_moved_one_arm_then_leaked, "Q600", &["owned buffer"]);

    let moved_whole_one_arm = format!(
        "{HEAD}\
         type Pair {{ a: i32, buf: own<Buffer<u8>> }}\n\
         fn keep(p: Pair use one) -> i32 {{\n\
             drop p.buf;\n\
             return 0;\n\
         }}\n\
         fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block }} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let p = Pair {{ a: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s keep(move p) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let z = 0;\n\
                     }}\n\
                 }}\n\
                 let out = p.a;\n\
                 return out;\n\
             }}\n\
         }}\n"
    );
    refused_with(
        &moved_whole_one_arm,
        "Q600",
        &["W48-QR-TASK-RECORD-ARM-MERGE"],
    );

    let owned_refilled_one_arm = format!(
        "{HEAD}\
         type Pair {{ a: i32, buf: own<Buffer<u8>> }}\n\
         fn take(b: own<Buffer<u8>> use one) -> i32 {{\n\
             drop b;\n\
             return 0;\n\
         }}\n\
         fn main() -> i32 effects {{ alloc, throws<AllocError>, spawn, join, may_block, mut }} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let c = qcore_buffer_new(seed)?;\n\
             let p = Pair {{ a: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s take(move p.buf) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         p.buf = c;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop c;\n\
                     }}\n\
                 }}\n\
                 drop p;\n\
                 return 0;\n\
             }}\n\
         }}\n"
    );
    refused_with(
        &owned_refilled_one_arm,
        "Q600",
        &["W48-QR-TASK-RECORD-ARM-MERGE"],
    );
}

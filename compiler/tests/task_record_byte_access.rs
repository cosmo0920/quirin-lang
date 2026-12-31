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

//! Card `W48-QR-TASK-RECORD-BYTE-ACCESS`: byte access and error payloads
//! through a record field on the scoped-task route.
//!
//! * `qcore_buffer_read(RECORD.PATH, INDEX)` resolves a record field path
//!   (including nested `r.inner.buf`) to its owned leaf slot and emits the
//!   owner's byte read (`ReadBufferByte`), inheriting the ledger's authority
//!   and payload-extent checks.
//! * `raise E::V(RECORD.PATH);` resolves a record field path (including nested
//!   `r.inner.buf`) to its owned `own<Buffer>` leaf slot and moves custody
//!   into the raised error payload, inheriting custody, lease/share, and
//!   sibling-leak checks.

use qcore_compiler::{CompileOptions, CompiledModule, FileDiagnostic, SourceFile, compile_files};
use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    TaskExecutionScript, execute_task_module_with_worker_allocations,
};
use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(target_os = "linux")]
static NEXT: AtomicU64 = AtomicU64::new(0);

fn compile(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("task_record_byte_access.qr", source)],
        &CompileOptions::default(),
    )
}

fn admitted(source: &str) -> CompiledModule {
    compile(source).unwrap_or_else(|errors| panic!("expected admission, got {errors:#?}"))
}

fn codes(result: Result<CompiledModule, Vec<FileDiagnostic>>) -> Vec<(String, String)> {
    match result {
        Ok(module) => panic!(
            "expected a refusal, admitted with profile {:?}",
            module.execution_profile
        ),
        Err(errors) => errors
            .into_iter()
            .map(|error| (error.code, error.message))
            .collect(),
    }
}

fn refused_with(source: &str, code: &str, needles: &[&str]) {
    let found = codes(compile(source));
    assert!(
        found.iter().any(|(found, message)| found == code
            && needles.iter().all(|needle| message.contains(needle))),
        "expected {code} mentioning {needles:?}, got {found:#?}"
    );
}

#[cfg(target_os = "linux")]
fn compile_and_run_c(module: &CompiledModule) -> i32 {
    let c_source = module
        .c_source
        .as_deref()
        .expect("admitted task module must emit C11 source");
    let directory = std::env::temp_dir().join(format!(
        "qcore-w48-record-byte-access-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&directory).unwrap();
    let c_path = directory.join("module.c");
    let bin_path = directory.join("module");
    fs::write(&c_path, c_source).unwrap();
    let clang = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
    let build = Command::new(clang)
        .args(["-std=c11", "-pthread", "-Wall", "-Wextra", "-Werror", "-O0"])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "C11 compilation failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&bin_path).output().unwrap();
    let _ = fs::remove_dir_all(&directory);
    assert!(
        run.status.success(),
        "emitted C11 binary exited non-zero ({:?}):\n{}",
        run.status.code(),
        String::from_utf8_lossy(&run.stderr)
    );
    run.status.code().unwrap_or(-1)
}

const HEAD: &str = "#import std.concurrency;\nconcurrency checked;\n";
const WIDE: &str = "type Wide { tag: i32, buf: own<Buffer> }\n";
const NESTED: &str = "type Inner { buf: own<Buffer> }\ntype Outer { id: i32, inner: Inner }\n";
const TYPED: &str = "type Typed { tag: i32, buf: own<Buffer<u8>> }\n";
const OWNER_ROW: &str =
    "effects { alloc, throws<AllocError>, throws<ArithmeticError>, spawn, join, may_block }";

// ---------------------------------------------------------------------------
// Positive cases: byte read through record field paths (single and nested)
// ---------------------------------------------------------------------------

#[test]
fn byte_read_through_record_field_executes_and_emits_c() {
    // 0x04030201 = 67305985: on little-endian bytes are [1, 2, 3, 4].
    // A worker lends byte 0 of `w.buf` and writes 9; parent then reads byte 0
    // (9) and byte 1 (2) through `w.buf`.
    let source = format!(
        "{HEAD}{WIDE}\
         fn paint(l: lend<Buffer>) -> unit {{\n\
             let u = qcore_buffer_write(l, 0, 9);\n\
             return;\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(67305985)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s paint(lend w.buf 0..2) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         join move h;\n\
                         let b0 = qcore_buffer_read(w.buf, 0);\n\
                         let b1 = qcore_buffer_read(w.buf, 1);\n\
                         drop w.buf;\n\
                         let total = b0 + b1;\n\
                         return total;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    let checked = module.checked.as_scoped_tasks().expect("task module");
    let obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &BTreeMap::new(),
    )
    .expect("reference execution must succeed");
    assert_eq!(obs.root_outcome, TaskOutcome::I32(11));
    assert!(module.c_source.is_some());
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

#[test]
fn byte_read_through_nested_record_field_executes_and_emits_c() {
    let source = format!(
        "{HEAD}{NESTED}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let nb = qcore_buffer_new(67305985)?;\n\
             let inner = Inner {{ buf: nb }};\n\
             let o = Outer {{ id: 2, inner: inner }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy o.id) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let n0 = qcore_buffer_read(o.inner.buf, 0);\n\
                         let n1 = qcore_buffer_read(o.inner.buf, 1);\n\
                         drop o.inner.buf;\n\
                         let sum = n0 + n1;\n\
                         let total = sum + r;\n\
                         return total;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop o.inner.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    let checked = module.checked.as_scoped_tasks().expect("task module");
    let obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &BTreeMap::new(),
    )
    .expect("reference execution must succeed");
    assert_eq!(obs.root_outcome, TaskOutcome::I32(5));
    assert!(module.c_source.is_some());
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

#[test]
fn byte_read_through_typed_u8_buffer_field_is_admitted_and_executes() {
    let source = format!(
        "{HEAD}{TYPED}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let seed: u8 = 42;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let t = Typed {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy t.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let byte0 = qcore_buffer_read(t.buf, 0);\n\
                         drop t.buf;\n\
                         let total = byte0 + r;\n\
                         return total;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop t.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    let checked = module.checked.as_scoped_tasks().expect("task module");
    let obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &BTreeMap::new(),
    )
    .expect("reference execution must succeed");
    assert_eq!(obs.root_outcome, TaskOutcome::I32(43));
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

// ---------------------------------------------------------------------------
// Positive cases: raise error payload from record field paths (single & nested)
// ---------------------------------------------------------------------------

#[test]
fn raise_error_payload_from_record_field_executes_and_emits_c() {
    let source = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(w: Wide use one) -> i32 effects {{ alloc, throws<Recovery> }} {{\n\
             match qcore_buffer_new(7) {{\n\
                 Result::Ok {{ value: tmp }} => {{\n\
                     let v = qcore_buffer_read(w.buf);\n\
                     drop w.buf;\n\
                     drop tmp;\n\
                     return v;\n\
                 }}\n\
                 Result::Err {{ error: exhausted }} => {{\n\
                     raise Recovery::Failed(w.buf);\n\
                 }}\n\
             }}\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(55)?;\n\
             let w = Wide {{ tag: 3, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: err }} => {{\n\
                                 let recovered = qcore_error_payload(err);\n\
                                 let val = qcore_buffer_read(recovered);\n\
                                 drop recovered;\n\
                                 return val;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    assert_eq!(
        module.execution_profile,
        qcore_compiler::SourceExecutionProfile::ScopedErrorPayloadV1
    );
    let checked = module.checked.as_scoped_tasks().expect("task module");
    // Success path (worker allocation succeeds).
    let ok_obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &BTreeMap::new(),
    )
    .expect("reference execution must succeed");
    assert_eq!(ok_obs.root_outcome, TaskOutcome::I32(55));
    // Raise-payload path (worker 1's first allocation fails -> raises Recovery::Failed(w.buf)).
    let fail_allocs = BTreeMap::from([(1u64, vec![false])]);
    let err_obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &fail_allocs,
    )
    .expect("reference execution on raise path must succeed");
    assert_eq!(err_obs.root_outcome, TaskOutcome::I32(55));
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

#[test]
fn raise_error_payload_from_nested_record_field_executes_and_emits_c() {
    let source = format!(
        "{HEAD}{NESTED}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker_nested(o: Outer use one) -> i32 effects {{ alloc, throws<Recovery> }} {{\n\
             match qcore_buffer_new(1) {{\n\
                 Result::Ok {{ value: tmp }} => {{\n\
                     let v = qcore_buffer_read(o.inner.buf);\n\
                     drop o.inner.buf;\n\
                     drop tmp;\n\
                     return v;\n\
                 }}\n\
                 Result::Err {{ error: exhausted }} => {{\n\
                     raise Recovery::Failed(o.inner.buf);\n\
                 }}\n\
             }}\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b1 = qcore_buffer_new(19)?;\n\
             let inner = Inner {{ buf: b1 }};\n\
             let o = Outer {{ id: 1, inner: inner }};\n\
             thread scope s {{\n\
                 match spawn s worker_nested(move o) {{\n\
                     Result::Ok {{ value: h1 }} => {{\n\
                         match join move h1 {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: err1 }} => {{\n\
                                 let r1 = qcore_error_payload(err1);\n\
                                 let x1 = qcore_buffer_read(r1);\n\
                                 drop r1;\n\
                                 return x1;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f1 }} => {{\n\
                         drop o.inner.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    let checked = module.checked.as_scoped_tasks().expect("task module");
    let fail_allocs = BTreeMap::from([(1u64, vec![false])]);
    let obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &fail_allocs,
    )
    .expect("reference execution must succeed");
    assert_eq!(obs.root_outcome, TaskOutcome::I32(19));
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

#[test]
fn raise_error_payload_from_record_field_after_sibling_drop_executes_and_emits_c() {
    let source = format!(
        "{HEAD}\
         type Pair {{ first: own<Buffer>, second: own<Buffer> }}\n\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker_pair(p: Pair use one) -> i32 effects {{ alloc, throws<Recovery> }} {{\n\
             match qcore_buffer_new(1) {{\n\
                 Result::Ok {{ value: tmp }} => {{\n\
                     let v = qcore_buffer_read(p.first);\n\
                     drop p.first;\n\
                     drop p.second;\n\
                     drop tmp;\n\
                     return v;\n\
                 }}\n\
                 Result::Err {{ error: exhausted }} => {{\n\
                     drop p.second;\n\
                     raise Recovery::Failed(p.first);\n\
                 }}\n\
             }}\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b2 = qcore_buffer_new(23)?;\n\
             match qcore_buffer_new(99) {{\n\
                 Result::Ok {{ value: b3 }} => {{\n\
                     let p = Pair {{ first: b2, second: b3 }};\n\
                     thread scope s {{\n\
                         match spawn s worker_pair(move p) {{\n\
                             Result::Ok {{ value: h2 }} => {{\n\
                                 match join move h2 {{\n\
                                     Result::Ok {{ value: v }} => {{ return v; }}\n\
                                     Result::Err {{ error: err2 }} => {{\n\
                                         let r2 = qcore_error_payload(err2);\n\
                                         let x2 = qcore_buffer_read(r2);\n\
                                         drop r2;\n\
                                         return x2;\n\
                                     }}\n\
                                 }}\n\
                             }}\n\
                             Result::Err {{ error: f2 }} => {{\n\
                                 drop p.first;\n\
                                 drop p.second;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                 }}\n\
                 Result::Err {{ error: alloc_err }} => {{\n\
                     drop b2;\n\
                     return 0;\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    let module = admitted(&source);
    let checked = module.checked.as_scoped_tasks().expect("task module");
    let fail_allocs = BTreeMap::from([(1u64, vec![false])]);
    let obs = execute_task_module_with_worker_allocations(
        checked,
        &TaskExecutionScript::default(),
        &fail_allocs,
    )
    .expect("reference execution must succeed");
    assert_eq!(obs.root_outcome, TaskOutcome::I32(23));
    #[cfg(target_os = "linux")]
    assert_eq!(compile_and_run_c(&module), 0);
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls: byte read through record field
// ---------------------------------------------------------------------------

#[test]
fn byte_read_after_whole_record_move_is_refused() {
    let source = format!(
        "{HEAD}{WIDE}\
         fn keep(w: Wide use one) -> i32 {{ drop w.buf; return 0; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s keep(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(w.buf, 0);\n\
                         return r;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&source, "Q600", &["was moved whole"]);
}

#[test]
fn byte_read_after_field_drop_or_hole_is_refused() {
    let dropped = format!(
        "{HEAD}{WIDE}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy w.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         drop w.buf;\n\
                         let x = qcore_buffer_read(w.buf, 0);\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&dropped, "Q600", &[]);

    let hole = format!(
        "{HEAD}{WIDE}\
         fn take(b: own<Buffer> use one) -> i32 {{ drop b; return 0; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s take(move w.buf) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(w.buf, 0);\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&hole, "Q600", &[]);
}

#[test]
fn byte_read_on_non_buffer_field_or_sub_record_is_refused() {
    let scalar_field = format!(
        "{HEAD}{WIDE}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy w.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(w.tag, 0);\n\
                         drop w.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&scalar_field, "Q500", &["is a scalar field"]);

    let sub_record = format!(
        "{HEAD}{NESTED}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let inner = Inner {{ buf: b }};\n\
             let o = Outer {{ id: 1, inner: inner }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy o.id) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(o.inner, 0);\n\
                         drop o.inner.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop o.inner.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&sub_record, "Q500", &["is a sub-record"]);
}

#[test]
fn byte_read_while_field_is_lent_is_refused() {
    let source = format!(
        "{HEAD}{WIDE}\
         fn paint(l: lend<Buffer>) -> unit {{\n\
             let u = qcore_buffer_write(l, 0, 9);\n\
             return;\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s paint(lend w.buf 0..2) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let x = qcore_buffer_read(w.buf, 0);\n\
                         join move h;\n\
                         drop w.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&source, "Q600", &[]);
}

#[test]
fn byte_read_out_of_range_or_wrong_index_type_is_refused() {
    let oob_i32 = format!(
        "{HEAD}{WIDE}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy w.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(w.buf, 4);\n\
                         drop w.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&oob_i32, "Q600", &["outside the payload"]);

    let oob_u8 = format!(
        "{HEAD}{TYPED}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let t = Typed {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy t.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let x = qcore_buffer_read(t.buf, 1);\n\
                         drop t.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop t.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&oob_u8, "Q600", &["outside the payload"]);

    let bad_index_type = format!(
        "{HEAD}{WIDE}\
         fn noop(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s noop(copy w.tag) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         let r = join move h?;\n\
                         let pos: u8 = 0;\n\
                         let x = qcore_buffer_read(w.buf, pos);\n\
                         drop w.buf;\n\
                         return x;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         drop w.buf;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&bad_index_type, "Q500", &["a byte index must be an i32"]);
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls: raise error payload from record field
// ---------------------------------------------------------------------------

#[test]
fn raise_payload_after_whole_move_drop_or_hole_is_refused() {
    let after_move = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(w: Wide use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             let w2 = move w;\n\
             drop w2.buf;\n\
             raise Recovery::Failed(w.buf);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop w.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&after_move, "Q600", &["was moved whole"]);

    let after_drop = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(w: Wide use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             drop w.buf;\n\
             raise Recovery::Failed(w.buf);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop w.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&after_drop, "Q600", &[]);

    let from_hole = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(w: Wide use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             let b = w.buf;\n\
             drop b;\n\
             raise Recovery::Failed(w.buf);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop w.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&from_hole, "Q600", &[]);
}

#[test]
fn raise_payload_non_buffer_sub_record_or_typed_buffer_mismatch_is_refused() {
    let scalar_field = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(w: Wide use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             drop w.buf;\n\
             raise Recovery::Failed(w.tag);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop w.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(
        &scalar_field,
        "Q500",
        &["an error payload requires own<Buffer>"],
    );

    let sub_record = format!(
        "{HEAD}{NESTED}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(o: Outer use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             drop o.inner.buf;\n\
             raise Recovery::Failed(o.inner);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let inner = Inner {{ buf: b }};\n\
             let o = Outer {{ id: 1, inner: inner }};\n\
             thread scope s {{\n\
                 match spawn s worker(move o) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop o.inner.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&sub_record, "Q500", &["is a sub-record"]);

    let typed_u8 = format!(
        "{HEAD}{TYPED}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(t: Typed use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             raise Recovery::Failed(t.buf);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let seed: u8 = 7;\n\
             let b = qcore_buffer_new(seed)?;\n\
             let t = Typed {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s worker(move t) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop t.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(
        &typed_u8,
        "Q500",
        &["an error payload requires own<Buffer>"],
    );
}

#[test]
fn raise_payload_leaking_sibling_owned_field_is_refused() {
    let source = format!(
        "{HEAD}\
         type Pair {{ first: own<Buffer>, second: own<Buffer> }}\n\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn worker(p: Pair use one) -> i32 effects {{ throws<Recovery> }} {{\n\
             raise Recovery::Failed(p.first);\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b1 = qcore_buffer_new(1)?;\n\
             let b2 = qcore_buffer_new(2)?;\n\
             let p = Pair {{ first: b1, second: b2 }};\n\
             thread scope s {{\n\
                 match spawn s worker(move p) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{\n\
                         drop p.first;\n\
                         drop p.second;\n\
                         return 0;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&source, "Q600", &[]);
}

#[test]
fn raise_payload_while_field_is_lent_or_shared_is_refused() {
    let while_lent = format!(
        "{HEAD}{WIDE}\
         error Recovery {{ Failed(own<Buffer>); }}\n\
         fn paint(l: lend<Buffer>) -> unit {{\n\
             let u = qcore_buffer_write(l, 0, 9);\n\
             return;\n\
         }}\n\
         fn helper(w: Wide use one) -> i32 effects {{ spawn, join, may_block, throws<Recovery> }} {{\n\
             thread scope s {{\n\
                 match spawn s paint(lend w.buf 0..2) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         raise Recovery::Failed(w.buf);\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{\n\
                         raise Recovery::Failed(w.buf);\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n\
         fn main() -> i32 {OWNER_ROW} {{\n\
             let b = qcore_buffer_new(1)?;\n\
             let w = Wide {{ tag: 1, buf: b }};\n\
             thread scope s {{\n\
                 match spawn s helper(move w) {{\n\
                     Result::Ok {{ value: h }} => {{\n\
                         match join move h {{\n\
                             Result::Ok {{ value: v }} => {{ return v; }}\n\
                             Result::Err {{ error: e }} => {{\n\
                                 let r = qcore_error_payload(e);\n\
                                 drop r;\n\
                                 return 0;\n\
                             }}\n\
                         }}\n\
                     }}\n\
                     Result::Err {{ error: f }} => {{ drop w.buf; return 0; }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );
    refused_with(&while_lent, "Q600", &[]);
}

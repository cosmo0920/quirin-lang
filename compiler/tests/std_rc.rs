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

//! End-to-end tests for `source.rc.v1` (`#import std.rc;`):
//! local bidirectional type inference, linear handle custody, shared
//! immutability, `!Send` transferability, C11 lowering, and native Clang
//! compilation + execution.

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::scalar_types::ScalarType;
use qcore_core::std_rc::{RcRecordDef, RcRecordField, RcType};

fn compile_ok(source: &str) -> qcore_compiler::CompiledModule {
    compile_files(
        &[SourceFile::new("rc_test.qr", source)],
        &CompileOptions::default(),
    )
    .unwrap_or_else(|diags| panic!("expected Ok, got diagnostics: {diags:#?}"))
}

fn compile_err_codes(source: &str) -> Vec<String> {
    let diags = compile_files(
        &[SourceFile::new("rc_test.qr", source)],
        &CompileOptions::default(),
    )
    .expect_err("expected refusal diagnostics");
    diags.into_iter().map(|d| d.code).collect()
}

fn compile_and_run_c11(label: &str, c_source: &str) -> Option<Vec<String>> {
    let clang = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".to_owned());
    if Command::new(&clang).arg("--version").output().is_err() {
        return None;
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("qcore-std-rc-{label}-{}-{id}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let c_path = dir.join("main.c");
    let bin_path = dir.join("main_bin");
    fs::write(&c_path, c_source).unwrap();

    let status = Command::new(&clang)
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O1"])
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .status()
        .expect("spawn clang");
    assert!(
        status.success(),
        "clang failed on generated C11 for {label}:\n{c_source}"
    );

    let output = Command::new(&bin_path)
        .output()
        .expect("run compiled binary");
    assert!(
        output.status.success(),
        "generated binary failed for {label}: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    let _ = fs::remove_dir_all(&dir);
    Some(stdout)
}

#[test]
fn rc_type_inference_clone_drop_and_native_c11_execution() {
    let source = r#"
#import std.rc;
#import std.io;
#import std.fmt;

fn main() -> unit effects { alloc, io } {
    let r = rc_new(42);
    let r_u64: Rc<u64> = rc_new(100);
    let r2 = rc_clone(r);
    let r3: Rc<i32> = rc_clone(r2);
    drop r;
    let v = rc_get(r2);
    let v_u64 = rc_get(r_u64);
    print dec v;
    print dec v_u64;
    drop r2;
    drop r3;
    drop r_u64;
    return;
}
"#;
    let compiled = compile_ok(source);
    assert_eq!(
        compiled.execution_profile,
        SourceExecutionProfile::StandardRcV1
    );
    let c_src = compiled.c_source.as_deref().expect("C11 source emitted");
    assert!(c_src.contains("qcore_rc_i32_new"));
    assert!(c_src.contains("qcore_rc_i32_clone"));
    assert!(c_src.contains("qcore_rc_i32_drop"));
    assert!(c_src.contains("qcore_rc_u64_new"));
    assert!(c_src.contains("SIZE_MAX"));

    if let Some(stdout) = compile_and_run_c11("basic", c_src) {
        assert_eq!(stdout, ["42", "100"]);
    }
}

#[test]
fn rc_record_with_owned_bytes_leaf_and_nested_rc_runs_natively() {
    let source = r#"
#import std.rc;
#import std.buffer;
#import std.io;
#import std.fmt;

type Packet {
    tag: u32,
    payload: bytes,
}

type Wrapper {
    inner: Rc<Packet>,
    seq: i32,
}

fn main() -> unit effects { alloc, io } {
    let buf = bytes(16);
    let pkt = Packet { tag: 7, payload: buf };
    let r1 = rc_new(pkt);
    let r2 = rc_clone(r1);
    let w = Wrapper { inner: r2, seq: 99 };
    let rw = rc_new(w);
    let t = r1.tag;
    let s = rw.seq;
    print dec t;
    print dec s;
    drop r1;
    drop rw;
    return;
}
"#;
    let compiled = compile_ok(source);
    assert_eq!(
        compiled.execution_profile,
        SourceExecutionProfile::StandardRcV1
    );
    let c_src = compiled.c_source.as_deref().expect("C11 source emitted");
    assert!(c_src.contains("qcore_bytes_drop"));
    assert!(c_src.contains("qcore_rec_Packet_drop"));
    assert!(c_src.contains("qcore_rec_Wrapper_drop"));

    if let Some(stdout) = compile_and_run_c11("nested_record", c_src) {
        assert_eq!(stdout, ["7", "99"]);
    }
}

#[test]
fn rc_missing_import_refuses_q015() {
    let source = r#"
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(source), vec!["Q015"]);
}

#[test]
fn rc_scope_exit_releases_block_and_function_handles_automatically() {
    // Nested blocks, sibling blocks reusing a name, early return unwinding both
    // inner and outer scopes, and implicit function exit without manual `drop`.
    let block_and_func = r#"
#import std.rc;
#import std.io;
#import std.fmt;

fn main() -> unit effects { alloc, io } {
    let r = rc_new(42);
    {
        let c = rc_clone(r);
        let v1 = rc_get(c);
        print dec v1;
    }
    {
        let c = rc_clone(r);
        let v2 = rc_get(c);
        print dec v2;
    }
    let v3 = rc_get(r);
    print dec v3;
    return;
}
"#;
    let compiled = compile_ok(block_and_func);
    let c_src = compiled.c_source.as_deref().expect("C11 source emitted");
    assert_eq!(c_src.matches("qcore_rc_i32_drop(&qv_c);").count(), 2);
    assert_eq!(c_src.matches("qcore_rc_i32_drop(&qv_r);").count(), 1);
    if let Some(stdout) = compile_and_run_c11("scope_exit", c_src) {
        assert_eq!(stdout, ["42", "42", "42"]);
    }

    // Early `return;` inside a nested block unwinds inner then outer scopes in LIFO order.
    let early_return = r#"
#import std.rc;
#import std.io;
#import std.fmt;

fn main() -> unit effects { alloc, io } {
    let outer = rc_new(7);
    {
        let inner = rc_clone(outer);
        let v = rc_get(inner);
        print dec v;
        return;
    }
}
"#;
    let compiled_early = compile_ok(early_return);
    let c_early = compiled_early
        .c_source
        .as_deref()
        .expect("C11 source emitted");
    let drop_inner = c_early
        .find("qcore_rc_i32_drop(&qv_inner);")
        .expect("inner dropped");
    let drop_outer = c_early
        .find("qcore_rc_i32_drop(&qv_outer);")
        .expect("outer dropped");
    assert!(
        drop_inner < drop_outer,
        "inner scope must unwind before outer scope"
    );
    if let Some(stdout) = compile_and_run_c11("early_return", c_early) {
        assert_eq!(stdout, ["7"]);
    }
}

#[test]
fn rc_custody_violations_refuse_q054() {
    // Raw `bytes` buffer not wrapped in `Rc` still refuses on leak at Q054.
    let leak_raw_bytes = r#"
#import std.rc;
#import std.buffer;
fn main() -> unit effects { alloc } {
    let b = bytes(8);
    return;
}
"#;
    assert_eq!(compile_err_codes(leak_raw_bytes), vec!["Q054"]);

    // Double drop.
    let double_drop = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    drop r;
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(double_drop), vec!["Q054"]);

    // Use after drop (rc_get & rc_clone).
    let uaf_get = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    drop r;
    let v = rc_get(r);
    return;
}
"#;
    assert_eq!(compile_err_codes(uaf_get), vec!["Q054"]);

    // Bare copy of owned Rc handle (must use rc_clone).
    let bare_copy = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    let r2 = r;
    return;
}
"#;
    assert!(compile_err_codes(bare_copy).iter().any(|c| c == "Q054"));
}

#[test]
fn rc_immutability_type_mismatch_and_effect_refusals() {
    // Shared immutability: mutating field through Rc<Record> refuses at Q052.
    let mutate_rc = r#"
#import std.rc;
type Point { x: i32 }
fn main() -> unit effects { alloc, mut } {
    let p = Point { x: 1 };
    let r = rc_new(p);
    r.x = 2;
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(mutate_rc), vec!["Q052"]);

    // Moving non-copyable owned `bytes` field out of Rc<Record> refuses at Q052.
    let move_owned_out = r#"
#import std.rc;
#import std.buffer;
type Holder { b: bytes }
fn main() -> unit effects { alloc } {
    let h = Holder { b: bytes(8) };
    let r = rc_new(h);
    let stolen = r.b;
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(move_owned_out), vec!["Q052"]);

    // Explicit annotation mismatch on rc_clone refuses at Q052.
    let clone_type_mismatch = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    let r2: Rc<u64> = rc_clone(r);
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(clone_type_mismatch), vec!["Q052"]);

    // Out-of-range integer literal for annotated Rc<u8> refuses at Q052.
    let literal_overflow = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r: Rc<u8> = rc_new(300);
    return;
}
"#;
    assert_eq!(compile_err_codes(literal_overflow), vec!["Q052"]);

    // Undeclared `alloc` effect refuses at Q057.
    let missing_alloc = r#"
#import std.rc;
fn main() -> unit {
    let r = rc_new(1);
    drop r;
    return;
}
"#;
    assert_eq!(compile_err_codes(missing_alloc), vec!["Q057"]);
}

#[test]
fn rc_types_are_strictly_not_send() {
    let mut records = BTreeMap::new();
    records.insert(
        "Plain".to_owned(),
        RcRecordDef {
            name: "Plain".to_owned(),
            fields: vec![RcRecordField {
                name: "x".to_owned(),
                ty: RcType::Scalar(ScalarType::I32),
            }],
        },
    );
    records.insert(
        "Shared".to_owned(),
        RcRecordDef {
            name: "Shared".to_owned(),
            fields: vec![RcRecordField {
                name: "h".to_owned(),
                ty: RcType::Rc(Box::new(RcType::Scalar(ScalarType::I32))),
            }],
        },
    );
    assert!(RcType::Scalar(ScalarType::I32).is_send(&records));
    assert!(RcType::Bytes.is_send(&records));
    assert!(RcType::Record("Plain".to_owned()).is_send(&records));
    assert!(!RcType::Rc(Box::new(RcType::Scalar(ScalarType::I32))).is_send(&records));
    assert!(!RcType::Record("Shared".to_owned()).is_send(&records));
}

#[test]
fn rc_cross_function_return_handoff_and_branch_join_run_natively() {
    let source = r#"
#import std.rc;
#import std.io;
#import std.fmt;

fn make_rc(x: i32) -> Rc<i32> effects { alloc } {
    let h = rc_new(x);
    let extra = rc_clone(h);
    let _v = rc_get(extra);
    return h;
}

fn consume_rc(r: Rc<i32>) -> unit effects { alloc, io } {
    let v = rc_get(r);
    if (v == 42) {
        let c = rc_clone(r);
        let cv = rc_get(c);
        print dec cv;
        drop r;
        return;
    } else {
        let zero = 0;
        print dec zero;
    }
    return;
}

fn main() -> unit effects { alloc, io } {
    let a = make_rc(42);
    let b = rc_clone(a);
    consume_rc(b);
    let av = rc_get(a);
    print dec av;
    let c = make_rc(5);
    consume_rc(c);
    return;
}
"#;
    let compiled = compile_ok(source);
    let c_src = compiled.c_source.as_deref().expect("C11 source emitted");
    assert!(c_src.contains("qcore_fn_make_rc"));
    assert!(c_src.contains("qcore_fn_consume_rc"));
    if let Some(stdout) = compile_and_run_c11("calls_and_branches", c_src) {
        assert_eq!(stdout, ["42", "42", "0"]);
    }
}

#[test]
fn rc_branch_custody_mismatch_and_call_move_violations_refuse() {
    // One branch drops outer `r` and falls through while the other keeps `r` live -> Q054.
    let branch_mismatch = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    let flag = true;
    if (flag) {
        drop r;
    } else {
        let v = rc_get(r);
    }
    return;
}
"#;
    assert_eq!(compile_err_codes(branch_mismatch), vec!["Q054"]);

    // One-armed `if` dropping outer `r` without returning -> Q054.
    let one_arm_drop = r#"
#import std.rc;
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    let flag = true;
    if (flag) {
        drop r;
    }
    return;
}
"#;
    assert_eq!(compile_err_codes(one_arm_drop), vec!["Q054"]);

    // Use after move into helper function -> Q054.
    let use_after_call_move = r#"
#import std.rc;
fn take(r: Rc<i32>) -> unit effects { alloc } {
    return;
}
fn main() -> unit effects { alloc } {
    let r = rc_new(1);
    take(r);
    let v = rc_get(r);
    return;
}
"#;
    assert_eq!(compile_err_codes(use_after_call_move), vec!["Q054"]);

    // Discarding non-unit Rc return value as statement -> Q054.
    let discard_rc_return = r#"
#import std.rc;
fn make() -> Rc<i32> effects { alloc } {
    let r = rc_new(1);
    return r;
}
fn main() -> unit effects { alloc } {
    make();
    return;
}
"#;
    assert_eq!(compile_err_codes(discard_rc_return), vec!["Q054"]);

    // Non-unit function missing return -> Q051.
    let missing_return = r#"
#import std.rc;
fn make() -> Rc<i32> effects { alloc } {
    let r = rc_new(1);
}
fn main() -> unit effects { alloc } {
    let a = make();
    return;
}
"#;
    assert_eq!(compile_err_codes(missing_return), vec!["Q051"]);

    // Calling effectful helper without declaring its effect -> Q057.
    let missing_callee_effect = r#"
#import std.rc;
fn make() -> Rc<i32> effects { alloc } {
    let r = rc_new(1);
    return r;
}
fn main() -> unit {
    let a = make();
    return;
}
"#;
    assert_eq!(compile_err_codes(missing_callee_effect), vec!["Q057"]);
}

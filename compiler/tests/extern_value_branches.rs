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

//! Card `W48-QR-EXTERN-VALUE-BRANCHES`: branching on a bound `bool` scalar
//! value on `source.extern-call.v1`.
//!
//! * Admits `if (COND) { ... } else { ... }` and `if (COND) { ... }` (empty
//!   else) over a bound `bool` scalar (from an extern comparison or `bool`
//!   binding).
//! * Enforces custody join agreement across both arms (identical ending live
//!   custody sets — no leaking an allocation on one arm or double-releasing).
//! * Emits warning-clean C11 `if (v_cond) { ... } [else { ... }]` verified
//!   natively on BOTH true and false arms with dynamic runtime extern inputs
//!   under `-std=c11 -Wall -Wextra -Werror -pedantic` and sanitizers.
//! * Refuses non-`bool` conditions, unbound condition names, mismatched
//!   custody across arms, double-free on either arm, and arm-scoped variables
//!   used after `if` fail-closed.
use std::collections::{BTreeMap, BTreeSet};

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::extern_call::{
    AbiType, ContractParameterMode, ContractReturnMode, DeclaredContract, ExternAdapter,
    ExternArgument, ExternBranch, ExternCall, ExternDiagnostic, ExternEvent, ExternProgram,
    ScalarBinding, ScalarLiteral, bridge_contract, check_extern_program,
};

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

fn contracts() -> String {
    String::from(
        r#"module contract;

extern fn q_seq_i32() -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn q_seq_u8() -> u8
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn q_seq_bool() -> bool
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn q_expect_i32(value: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};

extern fn q_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn q_touch(buf: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_return_none();
};

extern fn q_free(buf: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(buf, nonnull);
    ensures normal resource_return_none();
};
"#,
    )
}

const DECLS: &str = "\
#import std.extern;\n\
error Failure { Failed; }\n\
extern fn q_seq_i32() -> i32;\n\
extern fn q_seq_u8() -> u8;\n\
extern fn q_seq_bool() -> bool;\n\
extern fn q_expect_i32(value: i32) -> unit;\n\
extern fn q_alloc(size: usize) -> ptr<mut, u8>;\n\
extern fn q_touch(buf: ptr<mut, u8>) -> unit;\n\
extern fn q_free(buf: ptr<mut, u8>) -> unit;\n";

#[cfg(unix)]
const CALLEES_C: &str = r#"#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static const char *q_next(void)
{
    static const char *cursor = NULL;
    static int started = 0;
    if (!started) {
        cursor = getenv("QSEQ");
        started = 1;
    }
    if (cursor == NULL || *cursor == '\0') {
        exit(98);
    }
    const char *token = cursor;
    const char *comma = strchr(cursor, ',');
    cursor = comma != NULL ? comma + 1 : cursor + strlen(cursor);
    return token;
}

int32_t q_seq_i32(void);
uint8_t q_seq_u8(void);
_Bool q_seq_bool(void);
void q_expect_i32(int32_t value);
uint8_t *q_alloc(uintptr_t size);
void q_touch(uint8_t *buf);
void q_free(uint8_t *buf);

int32_t q_seq_i32(void)
{
    return (int32_t) strtoll(q_next(), NULL, 10);
}

uint8_t q_seq_u8(void)
{
    return (uint8_t) strtoull(q_next(), NULL, 10);
}

_Bool q_seq_bool(void)
{
    return strtoll(q_next(), NULL, 10) != 0;
}

void q_expect_i32(int32_t value)
{
    int32_t expected = (int32_t) strtoll(q_next(), NULL, 10);
    if (value != expected) {
        exit(99);
    }
}

uint8_t *q_alloc(uintptr_t size)
{
    size_t n = size == 0 ? 1 : (size_t) size;
    uint8_t *p = (uint8_t *) calloc(n, 1);
    return p;
}

void q_touch(uint8_t *buf)
{
    if (buf != NULL) {
        buf[0] ^= 0x5Au;
    }
}

void q_free(uint8_t *buf)
{
    free(buf);
}
"#;

fn compile(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(
        &[SourceFile::new("extern_branches.qr", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: Some(BTreeMap::from([(
                "extern_branches_contracts.qcore".to_owned(),
                contracts(),
            )])),
            native_libraries: None,
            native_library_headers: None,
        },
        Some(&host_target()),
    )
}

fn admitted(source: &str) -> CompiledModule {
    let m = compile(source).unwrap_or_else(|e| panic!("refused: {e:?}\n{source}"));
    assert_eq!(
        m.execution_profile,
        SourceExecutionProfile::ExternCallsV1,
        "{source}"
    );
    m
}

fn refused_with(source: &str, code: &str, needle: &str) {
    let errs = compile(source).expect_err(&format!("expected refusal for:\n{source}"));
    assert!(
        errs.iter()
            .any(|d| d.code == code && d.message.contains(needle)),
        "expected {code} containing `{needle}` for:\n{source}\ngot: {errs:?}"
    );
}

#[cfg(unix)]
fn run_native_cases(source: &str, cases: &[(&str, i32)]) {
    let m = admitted(source);
    let c = m.c_source.as_ref().expect("emitted C11");
    assert!(c.contains("if (v"), "expected C `if (v...)` in:\n{c}");
    for (label, flags) in native::BUILDS {
        let built =
            native::build(c, CALLEES_C, flags).unwrap_or_else(|e| panic!("{label}: {e}\n{c}"));
        for &(qseq, expected_status) in cases {
            let out = std::process::Command::new(&built.binary)
                .env("QSEQ", qseq)
                .output()
                .expect("run native binary");
            assert_eq!(
                out.status.code(),
                Some(expected_status),
                "{label} QSEQ={qseq}: stderr={}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                out.stderr.is_empty(),
                "{label} QSEQ={qseq}: unexpected stderr: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

// --- Native execution: both arms, comparisons, bool bindings, empty else -----

#[test]
fn admitted_branch_emits_c11_if_and_else_cleanly() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let a = q_seq_i32();\n\
    let b = q_seq_i32();\n\
    let cond = a < b;\n\
    if (cond) {{\n\
        q_expect_i32(1);\n\
    }} else {{\n\
        q_expect_i32(2);\n\
    }}\n\
    return;\n\
}}\n"
    );
    let m = admitted(&source);
    let c = m.c_source.as_ref().expect("emitted C11");
    assert!(c.contains("if (v3) {"), "{c}");
    assert!(c.contains("} else {"), "{c}");
}

#[cfg(unix)]
#[test]
fn comparison_branch_executes_both_arms_natively() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let a = q_seq_i32();\n\
    let b = q_seq_i32();\n\
    let cond = a < b;\n\
    if (cond) {{\n\
        q_expect_i32(10);\n\
    }} else {{\n\
        q_expect_i32(20);\n\
    }}\n\
    q_expect_i32(99);\n\
    return;\n\
}}\n"
    );
    // True arm: 3 < 7 -> expects 10, then 99.
    // False arm: 7 < 3 (false) -> expects 20, then 99.
    // Equal arm: 5 < 5 (false) -> expects 20, then 99.
    run_native_cases(&source, &[("3,7,10,99", 0), ("7,3,20,99", 0), ("5,5,20,99", 0)]);
}

#[cfg(unix)]
#[test]
fn bool_binding_and_empty_else_execute_both_arms_natively() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let flag = q_seq_bool();\n\
    if (flag) {{\n\
        q_expect_i32(111);\n\
    }}\n\
    q_expect_i32(222);\n\
    return;\n\
}}\n"
    );
    // True arm runs q_expect_i32(111), then q_expect_i32(222).
    // False arm skips the body and directly runs q_expect_i32(222).
    run_native_cases(&source, &[("1,111,222", 0), ("0,222", 0)]);
}

// --- Custody-balanced branches -----------------------------------------------

#[cfg(unix)]
#[test]
fn custody_balanced_alloc_and_free_inside_both_arms() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let a = q_seq_i32();\n\
    let cond = a == 1;\n\
    if (cond) {{\n\
        let p = q_alloc(16) succeeds true else raise Failure;\n\
        q_touch(p);\n\
        q_free(move p);\n\
        q_expect_i32(1);\n\
    }} else {{\n\
        let q = q_alloc(32) succeeds true else raise Failure;\n\
        q_touch(q);\n\
        q_free(move q);\n\
        q_expect_i32(2);\n\
    }}\n\
    return;\n\
}}\n"
    );
    run_native_cases(&source, &[("1,1", 0), ("0,2", 0)]);
}

#[cfg(unix)]
#[test]
fn custody_balanced_alloc_before_if_and_free_on_both_arms() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(24) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_touch(p);\n\
        q_free(move p);\n\
        q_expect_i32(10);\n\
    }} else {{\n\
        q_free(move p);\n\
        q_expect_i32(20);\n\
    }}\n\
    return;\n\
}}\n"
    );
    run_native_cases(&source, &[("1,10", 0), ("0,20", 0)]);
}

#[cfg(unix)]
#[test]
fn custody_balanced_borrow_in_if_and_free_after_if() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(24) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_touch(p);\n\
        q_expect_i32(1);\n\
    }}\n\
    q_free(move p);\n\
    q_expect_i32(2);\n\
    return;\n\
}}\n"
    );
    run_native_cases(&source, &[("1,1,2", 0), ("0,2", 0)]);
}

#[cfg(unix)]
#[test]
fn else_if_chain_and_nested_value_computations_run_natively() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, throws<ArithmeticError> }} {{\n\
    let x = q_seq_i32();\n\
    let is_neg = x < 0;\n\
    let is_zero = x == 0;\n\
    if (is_neg) {{\n\
        let y = x + 100;\n\
        q_expect_i32(y);\n\
    }} else if (is_zero) {{\n\
        q_expect_i32(0);\n\
    }} else {{\n\
        let z = x * 2;\n\
        q_expect_i32(z);\n\
    }}\n\
    return;\n\
}}\n"
    );
    run_native_cases(&source, &[("-5,95", 0), ("0,0", 0), ("7,14", 0)]);
}

// --- Fail-closed negative controls -------------------------------------------

#[test]
fn non_bool_condition_is_refused() {
    let i32_cond = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let x = q_seq_i32();\n\
    if (x) {{\n\
        q_expect_i32(1);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&i32_cond, "Q024", "requires a `bool` condition");

    let u8_cond = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let x = q_seq_u8();\n\
    if (x) {{\n\
        q_expect_i32(1);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&u8_cond, "Q024", "requires a `bool` condition");

    let resource_cond = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let p = q_alloc(8) succeeds true else raise Failure;\n\
    if (p) {{\n\
        q_touch(p);\n\
    }}\n\
    q_free(move p);\n\
    return;\n\
}}\n"
    );
    refused_with(&resource_cond, "Q024", "is a resource binding");
}

#[test]
fn unbound_condition_name_is_refused() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    if (missing_flag) {{\n\
        q_expect_i32(1);\n\
    }}\n\
    return;\n\
}}\n"
    );
    let errs = compile(&source).expect_err("unbound condition must be refused");
    assert!(
        errs.iter().any(|d| d.code == "Q013" || d.code == "Q024"),
        "expected Q013 or Q024, got: {errs:?}"
    );
}

#[test]
fn custody_mismatch_leak_on_one_arm_is_refused() {
    // Arm-local allocation leaked on `then` arm.
    let leak_then = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    if (flag) {{\n\
        let p = q_alloc(16) succeeds true else raise Failure;\n\
        q_touch(p);\n\
    }} else {{\n\
        q_expect_i32(0);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&leak_then, "Q025", "disagree on ending custody state");

    // Pre-allocated resource freed on `then` arm only, leaked on `else` arm.
    let leak_else = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(16) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_free(move p);\n\
    }} else {{\n\
        q_touch(p);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&leak_else, "Q025", "disagree on ending custody state");

    // Pre-allocated resource freed on `then` arm with empty `else` arm.
    let leak_empty_else = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(16) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_free(move p);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&leak_empty_else, "Q025", "disagree on ending custody state");
}

#[test]
fn double_free_on_either_arm_is_refused() {
    let double_free_then = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(16) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_free(move p);\n\
        q_free(move p);\n\
    }} else {{\n\
        q_free(move p);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&double_free_then, "Q024", "is not a live resource binding");

    let double_free_else = format!(
        "{DECLS}\
fn main() -> unit effects {{ io, alloc, mut }} {{\n\
    let flag = q_seq_bool();\n\
    let p = q_alloc(16) succeeds true else raise Failure;\n\
    if (flag) {{\n\
        q_free(move p);\n\
    }} else {{\n\
        q_free(move p);\n\
        q_free(move p);\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&double_free_else, "Q024", "is not a live resource binding");
}

#[test]
fn arm_scoped_variable_used_after_if_is_refused() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let flag = q_seq_bool();\n\
    if (flag) {{\n\
        let x = q_seq_i32();\n\
        q_expect_i32(x);\n\
    }} else {{\n\
        let x = q_seq_i32();\n\
        q_expect_i32(x);\n\
    }}\n\
    q_expect_i32(x);\n\
    return;\n\
}}\n"
    );
    let errs = compile(&source).expect_err("arm-scoped variable used after if must be refused");
    assert!(
        errs.iter().any(|d| d.code == "Q013" || d.code == "Q024"),
        "expected Q013 or Q024, got: {errs:?}"
    );
}

#[test]
fn return_inside_if_arm_is_refused() {
    let source = format!(
        "{DECLS}\
fn main() -> unit effects {{ io }} {{\n\
    let flag = q_seq_bool();\n\
    if (flag) {{\n\
        return;\n\
    }}\n\
    return;\n\
}}\n"
    );
    refused_with(&source, "Q026", "not admitted inside an extern `if` arm");
}

#[test]
fn core_checker_refuses_branch_invariants_directly() {
    let alloc = bridge_contract(
        "q_alloc",
        &DeclaredContract {
            parameters: vec![(AbiType::Usize, ContractParameterMode::Borrowed)],
            result: AbiType::PtrMutU8,
            result_mode: ContractReturnMode::Owned { nullable: true },
        },
    )
    .unwrap();
    let free = bridge_contract(
        "q_free",
        &DeclaredContract {
            parameters: vec![(
                AbiType::PtrMutU8,
                ContractParameterMode::Released { nullable: false },
            )],
            result: AbiType::Unit,
            result_mode: ContractReturnMode::None,
        },
    )
    .unwrap();
    let get_bool = bridge_contract(
        "q_bool",
        &DeclaredContract {
            parameters: vec![],
            result: AbiType::Bool,
            result_mode: ContractReturnMode::None,
        },
    )
    .unwrap();
    let callees = BTreeMap::from([
        ("q_alloc".to_owned(), alloc),
        ("q_free".to_owned(), free),
        ("q_bool".to_owned(), get_bool),
    ]);
    let mk_program = |events| ExternProgram {
        entry: "main".to_owned(),
        callees: callees.clone(),
        events,
        errors: BTreeSet::from(["Failure".to_owned()]),
        libraries: Vec::new(),
        raises: false,
        target: Some(host_target()),
        float_effects: Default::default(),
    };

    // 1. Unbound condition ValueId.
    let unbound = mk_program(vec![
        ExternEvent::Branch(ExternBranch {
            condition: 99,
            then_events: vec![],
            else_events: vec![],
        }),
        ExternEvent::Return,
    ]);
    assert_eq!(
        check_extern_program(&unbound).unwrap_err(),
        vec![ExternDiagnostic::BranchConditionNotBound {
            event: 0,
            value: 99
        }]
    );

    // 2. Non-bool condition ValueId (`i32` literal).
    let non_bool = mk_program(vec![
        ExternEvent::Bind(ScalarLiteral {
            value: 1,
            literal: 1,
        }),
        ExternEvent::Branch(ExternBranch {
            condition: 1,
            then_events: vec![],
            else_events: vec![],
        }),
        ExternEvent::Return,
    ]);
    assert_eq!(
        check_extern_program(&non_bool).unwrap_err(),
        vec![ExternDiagnostic::BranchConditionNotBool {
            event: 1,
            value: 1,
            actual: ScalarType::I32
        }]
    );

    // 3. Custody mismatch + double-release inside branch arm.
    let bind_flag = ExternEvent::Call(ExternCall {
        callee: "q_bool".to_owned(),
        arguments: vec![],
        adapter: None,
        binding: Some(ScalarBinding {
            value: 1,
            outcome: None,
        }),
    });
    let acquire_r1 = ExternEvent::Call(ExternCall {
        callee: "q_alloc".to_owned(),
        arguments: vec![ExternArgument::Data(8)],
        adapter: Some(ExternAdapter {
            resource: 1,
            succeeds: true,
            releases: vec![],
            error: "Failure".to_owned(),
        }),
        binding: None,
    });
    let free_r1 = ExternEvent::Call(ExternCall {
        callee: "q_free".to_owned(),
        arguments: vec![ExternArgument::Release(1)],
        adapter: None,
        binding: None,
    });
    let double_release = mk_program(vec![
        bind_flag,
        acquire_r1,
        ExternEvent::Branch(ExternBranch {
            condition: 1,
            then_events: vec![free_r1.clone(), free_r1.clone()],
            else_events: vec![free_r1],
        }),
        ExternEvent::Return,
    ]);
    assert!(
        check_extern_program(&double_release)
            .unwrap_err()
            .contains(&ExternDiagnostic::BranchResourceNotLive {
                event: 2,
                resource: 1
            })
    );
}

#[cfg(unix)]
mod native {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    pub const BUILDS: [(&str, &[&str]); 3] = [
        (
            "O0-asan-ubsan",
            &[
                "-O0",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
            ],
        ),
        (
            "O2-asan-ubsan",
            &[
                "-O2",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
            ],
        ),
        ("O2", &["-O2"]),
    ];

    pub struct Built {
        dir: std::path::PathBuf,
        pub binary: std::path::PathBuf,
    }
    impl Drop for Built {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    pub fn build(source: &str, callees: &str, flags: &[&str]) -> Result<Built, String> {
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-extern-branches-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.c"), source).unwrap();
        std::fs::write(dir.join("callees.c"), callees).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or("clang".into());
        let out = Command::new(compiler)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
            .args(flags)
            .arg(dir.join("main.c"))
            .arg(dir.join("callees.c"))
            .arg("-o")
            .arg(dir.join("main"))
            .output()
            .expect("Clang is required for this native check");
        let binary = dir.join("main");
        let built = Built { dir, binary };
        if out.status.success() {
            Ok(built)
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }
}
